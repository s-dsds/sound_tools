//! Drives the plugin through the CLAP API the way a host does, in-process.

use clack_extensions::audio_ports::{AudioPortFlags, AudioPortInfoBuffer, AudioPortType, PluginAudioPorts};
use clack_extensions::note_name::{HostNoteName, HostNoteNameImpl, NoteNameBuffer, PluginNoteName};
use clack_extensions::note_ports::{NoteDialect, NoteDialects, NotePortInfoBuffer, PluginNotePorts};
use clack_extensions::params::{
    HostParams, HostParamsImplMainThread, HostParamsImplShared, ParamClearFlags, ParamInfoBuffer, ParamInfoFlags,
    ParamRescanFlags, PluginParams,
};
use clack_extensions::state::PluginState;
use clack_host::events::event_types::{MidiEvent, NoteChokeEvent, NoteOffEvent, NoteOnEvent, ParamValueEvent};
use clack_host::prelude::*;
use pads::doc::{save_state, Document, LayerDoc};
use pads::params::{self, DEFS};
use pads::PLUGIN_ID;
use plugin_kit::Params;
use std::ffi::CString;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

const SR: f64 = 48_000.0;
const BLOCK: usize = 256;
/// Largest block the test host ever passes.
const MAX_FRAMES: usize = 4096;
/// Key of pad 1.
const BASE: u8 = 36;

struct HostShared {
    callback_requests: AtomicUsize,
    flush_requests: AtomicUsize,
}

impl SharedHandler<'_> for HostShared {
    fn request_restart(&self) {}
    fn request_process(&self) {}
    fn request_callback(&self) {
        self.callback_requests.fetch_add(1, Ordering::SeqCst);
    }
}

impl HostParamsImplShared for HostShared {
    fn request_flush(&self) {
        self.flush_requests.fetch_add(1, Ordering::SeqCst);
    }
}

struct HostMain {
    note_name_changes: AtomicUsize,
}

impl MainThreadHandler<'_> for HostMain {}

impl HostNoteNameImpl for HostMain {
    fn changed(&self) {
        self.note_name_changes.fetch_add(1, Ordering::SeqCst);
    }
}

impl HostParamsImplMainThread for HostMain {
    fn rescan(&self, _flags: ParamRescanFlags) {}
    fn clear(&self, _param_id: ClapId, _flags: ParamClearFlags) {}
}

struct TestHost;

impl HostHandlers for TestHost {
    type Shared<'a> = HostShared;
    type MainThread<'a> = HostMain;
    type AudioProcessor<'a> = ();

    fn declare_extensions(builder: &mut HostExtensions<Self>, _shared: &Self::Shared<'_>) {
        builder.register::<HostNoteName>().register::<HostParams>();
    }
}

fn entry() -> PluginEntry {
    // Through the exported `clap_entry`, exactly what a host finds in the .clap file.
    // SAFETY: the descriptor is the plugin's own static entry point.
    unsafe { PluginEntry::load_from_raw(&pads::clap_entry, c"/test/pads.clap") }.unwrap()
}

fn new_instance() -> PluginInstance<TestHost> {
    let entry = entry();
    let info = HostInfo::new("test host", "dsds", "", "0").unwrap();
    let id = CString::new(PLUGIN_ID).unwrap();
    PluginInstance::<TestHost>::new(
        |_| HostShared { callback_requests: AtomicUsize::new(0), flush_requests: AtomicUsize::new(0) },
        |_| HostMain { note_name_changes: AtomicUsize::new(0) },
        &entry,
        &id,
        &info,
    )
    .unwrap()
}

fn callback_requests(instance: &PluginInstance<TestHost>) -> usize {
    instance.access_shared_handler(|h| h.callback_requests.load(Ordering::SeqCst))
}

fn note_name_changes(instance: &PluginInstance<TestHost>) -> usize {
    instance.access_handler(|h| h.note_name_changes.load(Ordering::SeqCst))
}

fn key(k: u8) -> Pckn {
    Pckn::new(0u16, 0u16, u16::from(k), 0u32)
}

/// Something the host sends at a frame.
#[derive(Clone, Copy)]
enum Ev {
    /// Key, velocity (0..=1).
    On(u8, f64),
    Off(u8),
    /// A CLAP note choke for one key.
    Choke(u8),
    Midi([u8; 3]),
    /// Parameter id, plain value.
    Param(u32, f64),
}

impl Ev {
    fn push(self, buffer: &mut EventBuffer, time: u32) {
        match self {
            Ev::On(k, v) => buffer.push(&NoteOnEvent::new(time, key(k), v)),
            Ev::Off(k) => buffer.push(&NoteOffEvent::new(time, key(k), 0.0)),
            Ev::Choke(k) => buffer.push(&NoteChokeEvent::new(time, key(k))),
            Ev::Midi(data) => buffer.push(&MidiEvent::new(time, 0, data)),
            Ev::Param(id, value) => buffer.push(&ParamValueEvent::new(time, ClapId::new(id), Pckn::match_all(), value)),
        }
    }
}

/// One output port as the host passes it: a number of channels, 32- or 64-bit.
#[derive(Clone, Copy, PartialEq)]
enum Port {
    F32(usize),
    F64(usize),
}

/// Every port the plugin declares, stereo.
const ALL: [Port; 16] = [Port::F32(2); 16];

/// Channel `c` of port `p`, every frame of a run.
type Out = Vec<Vec<Vec<f32>>>;

/// A plugin instance that is activated and processing.
struct Rig {
    instance: PluginInstance<TestHost>,
    processor: Option<StartedPluginAudioProcessor<TestHost>>,
    ports: AudioPorts,
}

impl Rig {
    fn new() -> Self {
        let mut instance = new_instance();
        let config = PluginAudioConfiguration { sample_rate: SR, min_frames_count: 1, max_frames_count: MAX_FRAMES as u32 };
        let processor = instance.activate(|_, _| (), config).unwrap().start_processing().unwrap();
        Self { instance, processor: Some(processor), ports: AudioPorts::with_capacity(64, 20) }
    }

    /// A rig whose state is `state`.
    fn with_state(state: &[u8]) -> Self {
        let mut rig = Self::new();
        assert!(rig.load(state));
        rig
    }

    /// The main output for `frames` frames, with `events` at their frames, every port given.
    fn main(&mut self, frames: usize, events: &[(usize, Ev)]) -> [Vec<f32>; 2] {
        let mut out = self.run(frames, events, BLOCK, &ALL);
        let right = out[0].pop().unwrap();
        [out[0].pop().unwrap(), right]
    }

    /// Plays `frames` frames in host blocks of `block`, into the ports of `layout`.
    fn run(&mut self, frames: usize, events: &[(usize, Ev)], block: usize, layout: &[Port]) -> Out {
        let mut out: Out = layout.iter().map(|p| vec![Vec::with_capacity(frames); channels(*p)]).collect();
        let mut start = 0;
        while start < frames {
            let end = (start + block).min(frames);
            let mut buffer = EventBuffer::new();
            for &(at, ev) in events.iter().filter(|(at, _)| (start..end).contains(at)) {
                ev.push(&mut buffer, (at - start) as u32);
            }
            for (port, got) in out.iter_mut().zip(self.block(end - start, &buffer, layout)) {
                for (channel, frames) in port.iter_mut().zip(got) {
                    channel.extend(frames);
                }
            }
            start = end;
        }
        out
    }

    fn block(&mut self, n: usize, events: &EventBuffer, layout: &[Port]) -> Out {
        // Garbage, so anything the plugin leaves unwritten shows.
        let mut f32s: Vec<Vec<Vec<f32>>> = layout.iter().map(|p| vec![vec![9.0f32; n]; channels(*p)]).collect();
        let mut f64s: Vec<Vec<Vec<f64>>> = layout.iter().map(|p| vec![vec![9.0f64; n]; channels(*p)]).collect();
        let processor = self.processor.as_mut().unwrap();
        let mut out_events = EventBuffer::new();
        let buffers = layout.iter().zip(f32s.iter_mut().zip(f64s.iter_mut())).map(|(port, (a, b))| AudioPortBuffer {
            latency: 0,
            channels: match port {
                Port::F32(_) => AudioPortBufferType::F32(a.iter_mut().map(|c| c.as_mut_slice()).collect::<Vec<_>>()),
                Port::F64(_) => AudioPortBufferType::F64(b.iter_mut().map(|c| c.as_mut_slice()).collect::<Vec<_>>()),
            },
        });
        let mut outputs = self.ports.with_output_buffers(buffers.collect::<Vec<_>>());
        processor
            .process(
                &InputAudioBuffers::empty(),
                &mut outputs,
                &InputEvents::from_buffer(events),
                &mut OutputEvents::from_buffer(&mut out_events),
                None,
                None,
            )
            .unwrap();
        let out: Out = layout
            .iter()
            .zip(f32s.into_iter().zip(f64s))
            .map(|(port, (a, b))| match port {
                Port::F32(_) => a,
                Port::F64(_) => b.into_iter().map(|c| c.into_iter().map(|v| v as f32).collect()).collect(),
            })
            .collect();
        assert!(out.iter().flatten().flatten().all(|v| v.is_finite() && v.abs() <= 4.0), "bad output");
        out
    }

    fn reset(&mut self) {
        self.processor.as_mut().unwrap().reset();
    }

    fn save(&mut self) -> Vec<u8> {
        let mut plugin = self.instance.plugin_handle();
        let state = plugin.get_extension::<PluginState>().unwrap();
        let mut bytes = Vec::new();
        state.save(&mut plugin, &mut bytes).unwrap();
        bytes
    }

    fn load(&mut self, mut bytes: &[u8]) -> bool {
        let mut plugin = self.instance.plugin_handle();
        let state = plugin.get_extension::<PluginState>().unwrap();
        state.load(&mut plugin, &mut bytes).is_ok()
    }

    fn param(&mut self, id: u32) -> f64 {
        let plugin = self.instance.plugin_handle();
        let params = plugin.get_extension::<PluginParams>().unwrap();
        params.get_value(&plugin, ClapId::new(id)).unwrap()
    }

    /// Hits `pad_key` until it sounds (its samples are decoded in the background), then silences
    /// everything.
    fn wait_until_audible(&mut self, pad_key: u8) {
        let end = Instant::now() + Duration::from_secs(20);
        while peak(&self.main(1024, &[(0, Ev::On(pad_key, 1.0))])) == 0.0 {
            assert!(Instant::now() < end, "the sample never loaded");
            std::thread::sleep(Duration::from_millis(5));
        }
        self.reset();
    }
}

impl Drop for Rig {
    fn drop(&mut self) {
        if let Some(processor) = self.processor.take() {
            self.instance.deactivate(processor.stop_processing());
        }
    }
}

fn channels(port: Port) -> usize {
    match port {
        Port::F32(c) | Port::F64(c) => c,
    }
}

fn peak<T: AsRef<[f32]>>(channels: &[T]) -> f32 {
    channels.iter().flat_map(|c| c.as_ref().iter()).fold(0.0, |m, v| m.max(v.abs()))
}

fn max_diff(a: &[f32], b: &[f32]) -> f32 {
    assert_eq!(a.len(), b.len());
    a.iter().zip(b).fold(0.0, |m, (x, y)| m.max((x - y).abs()))
}

/// A folder of test files, removed afterwards.
struct TempDir(PathBuf);

impl TempDir {
    fn new(name: &str) -> Self {
        static COUNT: AtomicUsize = AtomicUsize::new(0);
        let n = COUNT.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!("pads-host-{}-{name}-{n}", std::process::id()));
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    /// A mono 32-bit float WAV at 48 kHz, so it decodes to exactly these values.
    fn wav(&self, name: &str, samples: &[f32]) -> PathBuf {
        let path = self.0.join(format!("{name}.wav"));
        let data = samples.len() * 4;
        let mut b = Vec::with_capacity(44 + data);
        b.extend(b"RIFF");
        b.extend(((36 + data) as u32).to_le_bytes());
        b.extend(b"WAVEfmt ");
        b.extend(16u32.to_le_bytes());
        b.extend(3u16.to_le_bytes());
        b.extend(1u16.to_le_bytes());
        b.extend((SR as u32).to_le_bytes());
        b.extend((SR as u32 * 4).to_le_bytes());
        b.extend(4u16.to_le_bytes());
        b.extend(32u16.to_le_bytes());
        b.extend(b"data");
        b.extend((data as u32).to_le_bytes());
        for v in samples {
            b.extend(v.to_le_bytes());
        }
        std::fs::write(&path, b).unwrap();
        path
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A recognisable sound, different at every frame.
fn tone(frames: usize) -> Vec<f32> {
    (0..frames).map(|i| (0.6 * (i as f64 * 0.05).sin() * (-(i as f64) / 3000.0).exp() + 1e-4 * (i % 7) as f64) as f32).collect()
}

/// A plugin state with the kit `doc` built from an empty one, and the master at unity with no
/// room, so samples play exactly as they are.
fn plain_state(build: impl FnOnce(&mut Document)) -> Vec<u8> {
    let mut doc = Document::empty();
    build(&mut doc);
    let p = Params::new(&DEFS);
    p.set(params::VOLUME, 0.0);
    p.set(params::ROOM, 0.0);
    save_state(&p, &doc)
}

/// The factory kit with a change, and the parameters at their defaults.
fn factory_state(change: impl FnOnce(&mut Document)) -> Vec<u8> {
    let mut doc = Document::factory();
    change(&mut doc);
    save_state(&Params::new(&DEFS), &doc)
}

// ---- what it says it is -------------------------------------------------------------------

#[test]
fn describes_itself_as_a_drum_instrument_with_sixteen_outputs() {
    let entry = entry();
    let factory = entry.get_plugin_factory().unwrap();
    let descriptors: Vec<_> = factory.plugin_descriptors().collect();
    assert_eq!(descriptors.len(), 1);
    let d = &descriptors[0];
    assert_eq!(d.id().unwrap().to_str().unwrap(), "com.dsds.pads");
    assert_eq!(d.name().unwrap().to_str().unwrap(), "Pads");
    assert_eq!(d.vendor().unwrap().to_str().unwrap(), "dsds");
    let features: Vec<&str> = d.features().map(|f| f.to_str().unwrap()).collect();
    assert_eq!(features, ["instrument", "drum-machine", "sampler", "synthesizer", "stereo"]);

    let mut instance = new_instance();
    let plugin = instance.plugin_handle();
    let ports = plugin.get_extension::<PluginAudioPorts>().unwrap();
    assert_eq!(ports.count(&plugin, true), 0, "no audio input");
    assert_eq!(ports.count(&plugin, false), 16);
    for i in 0..16 {
        let mut buffer = AudioPortInfoBuffer::new();
        let info = ports.get(&plugin, i, false, &mut buffer).unwrap();
        let name = String::from_utf8_lossy(info.name).into_owned();
        assert_eq!(name, if i == 0 { "Main".to_owned() } else { format!("Out {}", i + 1) });
        assert_eq!((info.id.get(), info.channel_count, info.port_type), (i + 1, 2, Some(AudioPortType::STEREO)));
        assert_eq!(info.flags.contains(AudioPortFlags::IS_MAIN), i == 0);
        assert_eq!(info.in_place_pair, None);
    }
    let notes = plugin.get_extension::<PluginNotePorts>().unwrap();
    assert_eq!((notes.count(&plugin, true), notes.count(&plugin, false)), (1, 0));
    let mut buffer = NotePortInfoBuffer::new();
    let info = notes.get(&plugin, 0, true, &mut buffer).unwrap();
    assert_eq!(info.name, b"Pads");
    assert!(info.supported_dialects.contains(NoteDialects::CLAP | NoteDialects::MIDI));
    assert_eq!(info.preferred_dialect, Some(NoteDialect::Midi));
}

#[test]
fn exposes_the_master_controls_and_four_trims_for_each_pad_of_bank_a() {
    let mut instance = new_instance();
    let plugin = instance.plugin_handle();
    let params = plugin.get_extension::<PluginParams>().unwrap();
    assert_eq!(params.count(&plugin), 73 + 16 + 10);
    // A new instance has the bus of the kit it starts with; "reset" on a knob goes to its default.
    let kit = pads::params::bus_values(&pads_engine::kits::kits()[0].bus);
    let starts_at = |i: u32, default: f64| pads::params::BUS.iter().position(|b| *b == i as usize).map_or(default, |n| kit[n]);
    let mut infos = Vec::new();
    for i in 0..params.count(&plugin) {
        let mut buffer = ParamInfoBuffer::new();
        let info = params.get_info(&plugin, i, &mut buffer).unwrap();
        assert!(info.flags.contains(ParamInfoFlags::IS_AUTOMATABLE));
        assert_eq!(info.flags.contains(ParamInfoFlags::IS_STEPPED), (73..89).contains(&i), "only the outputs");
        assert_eq!(params.get_value(&plugin, info.id), Some(starts_at(i, info.default_value)));
        infos.push((info.id.get(), String::from_utf8_lossy(info.name).into_owned(), info.min_value, info.max_value, info.default_value));
    }
    let master: Vec<(u32, &str)> = infos[..8].iter().map(|i| (i.0, i.1.as_str())).collect();
    assert_eq!(
        master,
        [(1, "Volume"), (2, "Room"), (3, "Room Size"), (4, "Room Decay"), (5, "Room Damp"), (6, "Glue"), (7, "Clip"), (8, "Humanize")]
    );
    assert_eq!((infos[0].2, infos[0].3, infos[0].4), (-60.0, 12.0, -3.0));
    assert_eq!(infos[8], (100, "Pad 1 Level".to_owned(), -60.0, 12.0, 0.0));
    assert_eq!(infos[9], (101, "Pad 1 Pan".to_owned(), -1.0, 1.0, 0.0));
    assert_eq!(infos[10], (102, "Pad 1 Tune".to_owned(), -24.0, 24.0, 0.0));
    assert_eq!(infos[11], (103, "Pad 1 Decay".to_owned(), 0.1, 4.0, 1.0));
    assert_eq!((infos[71].0, infos[71].1.as_str()), (253, "Pad 16 Decay"));
    assert_eq!(infos[72], (9, "Grit".to_owned(), 0.0, 1.0, 0.0));

    let text = |id: u32, value: f64| {
        let mut buffer = [0u8; 64];
        let shown = params.value_to_text(&plugin, ClapId::new(id), value, &mut buffer).unwrap();
        String::from_utf8_lossy(shown).into_owned()
    };
    assert_eq!(text(1, -3.0), "-3.0 dB");
    assert_eq!(text(1, -60.0), "-inf dB");
    assert_eq!(text(2, 0.2), "20 %");
    assert_eq!(text(4, 0.8), "0.80 s");
    assert_eq!(text(102, 7.0), "7.0 st");
    assert_eq!(text(103, 2.0), "200 %");
    assert_eq!(params.text_to_value(&plugin, ClapId::new(102), c"-12 st"), Some(-12.0));
}

fn note_names(instance: &mut PluginInstance<TestHost>) -> Vec<(u16, String)> {
    let plugin = instance.plugin_handle();
    let ext = plugin.get_extension::<PluginNoteName>().unwrap();
    (0..ext.count(&plugin) as u32)
        .map(|i| {
            let mut buffer = NoteNameBuffer::new();
            let name = ext.get(&plugin, i, &mut buffer).unwrap();
            assert!(name.port.is_all() && name.channel.is_all());
            (name.key.into_specific().unwrap(), String::from_utf8_lossy(name.name).into_owned())
        })
        .collect()
}

#[test]
fn names_the_keys_of_the_pads_that_play_and_tells_the_host_when_they_change() {
    let mut rig = Rig::new();
    let names = note_names(&mut rig.instance);
    let factory = pads_engine::factory_pad_names();
    assert_eq!(names.len(), 16, "bank A plays, the other banks are empty");
    for (i, (key, name)) in names.iter().enumerate() {
        assert_eq!((*key, name.as_str()), (u16::from(BASE) + i as u16, factory[i]));
    }

    let renamed = factory_state(|doc| {
        doc.rename_pad(2, "Crack");
        doc.init_pad_with_sound(20, "Extra", drum_synth::Sound::new(drum_synth::Model::Kick));
    });
    let (changes, callbacks) = (note_name_changes(&rig.instance), callback_requests(&rig.instance));
    assert!(rig.load(&renamed));
    assert!(callback_requests(&rig.instance) > callbacks, "asks for the main thread");
    assert_eq!(note_name_changes(&rig.instance), changes, "and says nothing before it gets it");
    rig.instance.call_on_main_thread_callback();
    assert_eq!(note_name_changes(&rig.instance), changes + 1);
    let names = note_names(&mut rig.instance);
    assert_eq!(names[2], (38, "Crack".to_owned()));
    assert_eq!(names[16], (56, "Extra".to_owned()));

    // Nothing changed: nothing is announced.
    assert!(rig.load(&renamed));
    rig.instance.call_on_main_thread_callback();
    assert_eq!(note_name_changes(&rig.instance), changes + 1);
}

// ---- playing ------------------------------------------------------------------------------

#[test]
fn a_note_plays_the_factory_kick_on_the_main_output_and_it_dies_away() {
    let mut rig = Rig::new();
    let out = rig.run(3 * SR as usize, &[(0, Ev::On(BASE, 1.0))], BLOCK, &ALL);
    let main = &out[0];
    assert!(peak(main) > 0.1, "{}", peak(main));
    let tail: Vec<&[f32]> = main.iter().map(|c| &c[main[0].len() - 4800..]).collect();
    assert!(peak(&tail) < 1e-3, "the kick and its room have died away after three seconds: {}", peak(&tail));
    for (i, port) in out.iter().enumerate().skip(1) {
        assert!(port.iter().flatten().all(|v| *v == 0.0), "port {} is silence", i + 1);
    }
}

#[test]
fn harder_hits_are_louder() {
    let level = |velocity: f64| peak(&Rig::new().main(9600, &[(0, Ev::On(BASE + 2, velocity))]));
    let (soft, hard) = (level(0.25), level(1.0));
    assert!(soft > 0.0 && hard > 1.5 * soft, "soft {soft}, hard {hard}");
}

#[test]
fn every_pad_of_the_factory_kit_sounds_and_the_others_do_not() {
    let mut rig = Rig::new();
    for pad in 0..16u8 {
        let out = rig.main(9600, &[(0, Ev::On(BASE + pad, 1.0))]);
        assert!(peak(&out) > 0.02, "pad {} plays: {}", pad + 1, peak(&out));
        rig.reset();
    }
    for key in [BASE - 1, BASE + 16, BASE + 40, BASE + 63, 127] {
        assert_eq!(peak(&rig.main(4800, &[(0, Ev::On(key, 1.0))])), 0.0, "key {key}");
    }
}

#[test]
fn a_pad_routed_to_output_three_is_heard_there_or_on_main_when_the_host_gives_one_port() {
    let state = factory_state(|doc| {
        doc.pads[0].set("output", 3.0);
    });
    let hit = [(0, Ev::On(BASE, 1.0))];
    let all = Rig::with_state(&state).run(9600, &hit, BLOCK, &ALL);
    assert!(peak(&all[2]) > 0.1, "on port 3");
    for (i, port) in all.iter().enumerate().filter(|(i, _)| *i != 2) {
        assert!(peak(port) < 1e-6, "port {} is silent: {}", i + 1, peak(port));
    }

    let one = Rig::with_state(&state).run(9600, &hit, BLOCK, &[Port::F32(2)]);
    assert!(max_diff(&one[0][0], &all[2][0]) < 1e-6 && max_diff(&one[0][1], &all[2][1]) < 1e-6, "on Main instead");

    let three = Rig::with_state(&state).run(9600, &hit, BLOCK, &[Port::F32(2), Port::F32(2), Port::F64(2)]);
    assert!(peak(&three[2]) == 0.0, "a 64-bit port is filled with silence");
    assert!(max_diff(&three[0][0], &all[2][0]) < 1e-6, "and its pads are heard on Main");

    let mono = Rig::with_state(&state).run(9600, &hit, BLOCK, &[Port::F32(2), Port::F32(2), Port::F32(1)]);
    let middle: Vec<f32> = all[2][0].iter().zip(&all[2][1]).map(|(l, r)| 0.5 * (l + r)).collect();
    assert!(max_diff(&mono[2][0], &middle) < 1e-6, "a mono port gets the middle");
    assert!(peak(&mono[0]) < 1e-6 && peak(&mono[1]) == 0.0);

    let wide = Rig::with_state(&state).run(9600, &hit, BLOCK, &[Port::F32(3)]);
    assert!(max_diff(&wide[0][1], &all[2][1]) < 1e-6, "three channels: the pair is stereo");
    assert!(wide[0][2].iter().all(|v| *v == 0.0), "and the third is silence");

    let none = Rig::with_state(&state).run(BLOCK, &hit, BLOCK, &[]);
    assert!(none.is_empty(), "no ports at all is fine too");
}

#[test]
fn the_host_can_send_the_kick_to_an_output_of_its_own() {
    let hits = [(0, Ev::Param(104, 2.0)), (0, Ev::On(BASE, 1.0)), (0, Ev::On(BASE + 2, 1.0))];
    let mut rig = Rig::with_state(&factory_state(|_| ()));
    let split = rig.run(9600, &hits, BLOCK, &ALL);
    let kick = Rig::with_state(&factory_state(|doc| {
        doc.pads[0].set("output", 2.0);
    }))
    .run(9600, &hits[1..], BLOCK, &ALL);
    assert!(peak(&split[1]) > 0.1 && peak(&split[0]) > 0.1);
    assert!(max_diff(&split[1][0], &kick[1][0]) == 0.0 && max_diff(&split[0][0], &kick[0][0]) == 0.0, "as if the kit said so");
    // A project remembers it.
    let mut other = Rig::with_state(&rig.save());
    assert!(peak(&other.run(9600, &hits[1..2], BLOCK, &ALL)[1]) > 0.1);
}

#[test]
fn a_note_inside_a_block_starts_at_its_frame() {
    let dir = TempDir::new("frame");
    let audio = tone(3000);
    let file = dir.wav("tone", &audio);
    let mut rig = Rig::with_state(&plain_state(|doc| {
        doc.add_layer(0, LayerDoc::file(&file));
    }));
    rig.wait_until_audible(BASE);
    let out = rig.main(BLOCK * 16, &[(37, Ev::On(BASE, 1.0))]);
    assert!(out[0][..37].iter().all(|v| *v == 0.0));
    assert_eq!(out[0][37..37 + 3000], audio[..], "bit for bit, from frame 37");
    assert_eq!(out[1][37..37 + 3000], audio[..]);
    assert!(out[0][37 + 3000..].iter().all(|v| *v == 0.0));
}

#[test]
fn a_sample_loads_in_the_background_and_a_missing_one_is_silent() {
    let dir = TempDir::new("load");
    let audio = tone(6000);
    let file = dir.wav("hit", &audio);
    let missing = dir.0.join("not-there.wav");
    // Files load one at a time, in path order: once this one sounds, the missing one has been
    // looked for and given up on.
    let after = dir.wav("z-after", &tone(100));
    let state = plain_state(|doc| {
        doc.add_layer(0, LayerDoc::file(&file));
        doc.add_layer(1, LayerDoc::file(&missing));
        doc.add_layer(2, LayerDoc::file(&after));
    });
    let mut rig = Rig::with_state(&state);
    rig.wait_until_audible(BASE);
    let out = rig.main(8000, &[(0, Ev::On(BASE, 1.0))]);
    assert_eq!(out[0][..6000], audio[..]);
    rig.reset();
    rig.wait_until_audible(BASE + 2);
    assert_eq!(peak(&rig.main(BLOCK, &[(0, Ev::On(BASE + 1, 1.0))])), 0.0, "a missing file plays nothing");
    let saved: serde_json::Value = serde_json::from_slice(&rig.save()).unwrap();
    let path = saved["doc"]["pads"][1]["layers"][0]["sample"]["path"].as_str().unwrap();
    assert_eq!(Path::new(path), missing, "but it stays in the kit");
}

#[test]
fn releasing_a_key_or_all_notes_off_stops_a_sample() {
    let dir = TempDir::new("release");
    let file = dir.wav("drone", &vec![0.5; 2 * SR as usize]);
    let state = plain_state(|doc| {
        doc.add_layer(0, LayerDoc::file(&file).with("gate", 1.0).with("release", 5.0));
        doc.add_layer(1, LayerDoc::file(&file));
    });
    let mut rig = Rig::with_state(&state);
    rig.wait_until_audible(BASE);
    let stop = 4800;
    let quiet = stop + 2400;
    // Pad 1 is gated, pad 2 is not.
    let cases: [(&str, Ev, Ev); 7] = [
        ("note off", Ev::On(BASE, 1.0), Ev::Off(BASE)),
        ("MIDI note off", Ev::Midi([0x90, BASE, 127]), Ev::Midi([0x80, BASE, 0])),
        ("MIDI note on at velocity 0", Ev::Midi([0x92, BASE, 127]), Ev::Midi([0x92, BASE, 0])),
        ("all notes off", Ev::Midi([0x90, BASE + 1, 127]), Ev::Midi([0xB0, 123, 0])),
        ("all sound off", Ev::On(BASE + 1, 1.0), Ev::Midi([0xB5, 120, 0])),
        ("a choke of the key", Ev::On(BASE + 1, 1.0), Ev::Choke(BASE + 1)),
        ("nothing", Ev::On(BASE + 1, 1.0), Ev::Off(BASE + 1)),
    ];
    for (what, on, off) in cases {
        rig.reset();
        let out = rig.main(quiet + 4800, &[(0, on), (stop, off)]);
        assert!(out[0][..stop].iter().all(|v| *v == 0.5), "{what}: plays until then");
        let after = peak(&[&out[0][quiet..]]);
        if what == "nothing" {
            assert_eq!(after, 0.5, "a sample without Gate plays through its note off");
        } else {
            assert_eq!(after, 0.0, "{what}: silent soon after");
        }
    }
}

#[test]
fn the_sound_does_not_depend_on_the_hosts_block_size() {
    let events = [
        (0, Ev::On(BASE, 1.0)),
        (37, Ev::On(BASE + 6, 0.7)),
        (1000, Ev::Param(1, -12.0)),
        (2500, Ev::On(BASE + 2, 0.9)),
        (4000, Ev::Param(100 + 10 * 2, -9.0)),
        (5001, Ev::Midi([0x90, BASE + 13, 90])),
        (7777, Ev::Param(2, 0.6)),
        (9000, Ev::On(BASE + 10, 1.0)),
        (9100, Ev::On(BASE + 6, 1.0)),
        (9200, Ev::Param(7, 1.0)),
        (15_000, Ev::Param(1, 6.0)),
    ];
    let render = |block: usize| Rig::new().run(20_000, &events, block, &ALL).swap_remove(0);
    let reference = render(BLOCK);
    assert!(peak(&reference) > 0.1);
    for block in [1, 7, 100, 1024, 1500, MAX_FRAMES] {
        let other = render(block);
        for c in 0..2 {
            let diff = max_diff(&reference[c], &other[c]);
            assert!(diff == 0.0, "blocks of {block}: off by {diff}");
        }
    }
}

#[test]
fn volume_and_pad_level_automation_is_heard_and_smooth() {
    let dir = TempDir::new("automation");
    let file = dir.wav("dc", &vec![0.5; 2 * SR as usize]);
    let mut rig = Rig::with_state(&plain_state(|doc| {
        doc.add_layer(0, LayerDoc::file(&file));
    }));
    rig.wait_until_audible(BASE);
    let (down, trim) = (9600, 24_000);
    let out = rig.main(36_000, &[(0, Ev::On(BASE, 1.0)), (down, Ev::Param(1, -12.0)), (trim, Ev::Param(100, -60.0))]);
    let l = &out[0];
    assert!(l[..down].iter().all(|v| *v == 0.5));
    let steps = l.windows(2).fold(0.0f32, |m, w| m.max((w[1] - w[0]).abs()));
    assert!(steps < 2e-3, "no step: the largest is {steps}");
    let twelve_down = 0.5 * 10f32.powf(-12.0 / 20.0);
    assert!((l[trim - 1] - twelve_down).abs() < 1e-4, "{} after Volume went to -12 dB", l[trim - 1]);
    assert!(l[down + 48] > twelve_down + 0.1, "it glides");
    assert!(peak(&[&l[trim + 4800..]]) < 1e-5, "Pad 1 Level at its bottom is silence");
    assert_eq!((rig.param(1), rig.param(100)), (-12.0, -60.0));
}

#[test]
fn slices_play_their_own_frames_and_exclusive_slices_cut_each_other() {
    let dir = TempDir::new("slices");
    let audio: Vec<f32> = (0..9600).map(|i| 0.1 + i as f32 / 20_000.0).collect();
    let file = dir.wav("ramp", &audio);
    let sliced = |exclusive: bool| {
        plain_state(|doc| {
            doc.add_layer(0, LayerDoc::file(&file));
            assert_eq!(doc.slice_to_pads(0, 0, &[0, 2400, 4800, 7200], 16, exclusive), 16..20);
        })
    };
    let slice_key = |k: u8| BASE + 16 + k;
    let mut rig = Rig::with_state(&sliced(true));
    rig.wait_until_audible(slice_key(0));
    // A slice starting inside the file fades in over 1 ms, and one ending inside it fades out
    // over 2 ms; in between it is the file bit for bit.
    let (fade_in, fade_out) = (48, 96);
    let out = rig.main(4800, &[(0, Ev::On(slice_key(1), 1.0))]);
    assert_eq!(out[0][fade_in..2400 - fade_out], audio[2400 + fade_in..4800 - fade_out], "the second slice");
    assert!(out[0][2400..].iter().all(|v| *v == 0.0), "and only that");

    rig.reset();
    let (first, second) = (0, 1000);
    let out = rig.main(4800, &[(first, Ev::On(slice_key(0), 1.0)), (second, Ev::On(slice_key(1), 1.0))]);
    assert_eq!(out[0][..second], audio[..second]);
    let settled = second + 960;
    assert_eq!(out[0][settled..second + 2400 - fade_out], audio[2400 + settled - second..4800 - fade_out], "the first slice was cut");

    let mut rig = Rig::with_state(&sliced(false));
    rig.wait_until_audible(slice_key(0));
    let out = rig.main(4800, &[(first, Ev::On(slice_key(0), 1.0)), (second, Ev::On(slice_key(1), 1.0))]);
    let both: Vec<f32> = (settled..2400 - fade_out).map(|i| audio[i] + audio[2400 + i - second]).collect();
    assert!(max_diff(&out[0][settled..2400 - fade_out], &both) < 1e-6, "without Exclusive both play");
}

// ---- parameters and state -----------------------------------------------------------------

#[test]
fn parameters_change_by_events_and_by_flush() {
    let mut rig = Rig::new();
    rig.main(BLOCK, &[(10, Ev::Param(6, 0.5)), (20, Ev::Param(102, 7.0))]);
    assert_eq!((rig.param(6), rig.param(102)), (0.5, 7.0));

    let mut instance = new_instance();
    let params = instance.plugin_handle().get_extension::<PluginParams>().unwrap();
    let mut events = EventBuffer::new();
    Ev::Param(2, 0.75).push(&mut events, 0);
    let mut out = EventBuffer::new();
    let mut handle = instance.inactive_plugin_handle().unwrap();
    params.flush(&mut handle, &InputEvents::from_buffer(&events), &mut OutputEvents::from_buffer(&mut out));
    let plugin = instance.plugin_handle();
    assert_eq!(params.get_value(&plugin, ClapId::new(2)), Some(0.75));
    assert_eq!(out.len(), 0, "the plugin has nothing to say back");
}

#[test]
fn state_round_trips_between_instances_and_sounds_the_same() {
    let mut a = Rig::new();
    a.main(BLOCK, &[(0, Ev::Param(1, -8.0)), (0, Ev::Param(6, 0.5)), (0, Ev::Param(112, 3.0))]);
    let state = factory_state(|doc| {
        doc.rename_pad(1, "Rim");
        doc.pads[2].set("tune", -5.0);
        doc.base_key = 48;
        doc.view.selected_pad = 18;
    });
    // The parameters as set by the events, the kit as edited.
    let mut edited: serde_json::Value = serde_json::from_slice(&a.save()).unwrap();
    edited["doc"] = serde_json::from_slice::<serde_json::Value>(&state).unwrap()["doc"].clone();
    assert!(a.load(&serde_json::to_vec(&edited).unwrap()));
    let saved = a.save();
    let json: serde_json::Value = serde_json::from_slice(&saved).unwrap();
    assert_eq!((json["format"].as_str(), json["version"].as_u64()), (Some("dsds.pads"), Some(1)));
    assert_eq!(json["params"]["glue"], 0.5);
    assert_eq!(json["doc"]["base_key"], 48);

    let mut b = Rig::new();
    assert_ne!(b.param(6), 0.5);
    assert!(b.load(&saved));
    assert_eq!((b.param(1), b.param(6), b.param(112)), (-8.0, 0.5, 3.0));
    assert_eq!(b.save(), saved);
    assert_eq!(note_names(&mut b.instance)[1], (49, "Rim".to_owned()));

    let hits = [(0, Ev::On(48, 1.0)), (300, Ev::On(50, 0.8)), (900, Ev::On(49, 1.0))];
    a.reset();
    b.reset();
    let (x, y) = (a.main(9600, &hits), b.main(9600, &hits));
    assert!(peak(&x) > 0.05);
    assert!(x == y, "the same sound");
    assert!(Rig::new().main(9600, &hits) != x, "unlike a fresh instance");
}

#[test]
fn damaged_foreign_and_newer_states_are_refused_and_change_nothing() {
    let mut rig = Rig::with_state(&factory_state(|doc| {
        doc.rename_pad(0, "Mine");
    }));
    let saved = rig.save();
    let mut state: serde_json::Value = serde_json::from_slice(&saved).unwrap();
    assert!(!rig.load(b"garbage"), "damaged");
    assert!(!rig.load(&saved[..saved.len() / 2]), "cut short");
    state["format"] = "dsds.glitch".into();
    assert!(!rig.load(&serde_json::to_vec(&state).unwrap()), "another plugin's");
    state["format"] = "dsds.pads-kit".into();
    assert!(!rig.load(&serde_json::to_vec(&state).unwrap()), "a kit file is not a project");
    state["format"] = "dsds.pads".into();
    state["version"] = 2.into();
    assert!(!rig.load(&serde_json::to_vec(&state).unwrap()), "from a newer version");
    assert_eq!(rig.save(), saved, "and the instance is untouched");

    // Unknown parameters are ignored and missing ones take their defaults.
    state["version"] = 1.into();
    state["params"] = serde_json::json!({ "glue": 0.5, "from_the_future": 3.0 });
    assert!(rig.load(&serde_json::to_vec(&state).unwrap()));
    assert_eq!((rig.param(6), rig.param(1)), (0.5, -3.0));
}

// ---- editor window ------------------------------------------------------------------------

mod gui {
    use super::*;
    use clack_extensions::gui::{GuiApiType, GuiConfiguration, GuiSize, PluginGui};
    use std::sync::Mutex;
    use x11rb::connection::Connection;
    use x11rb::protocol::xproto::{
        AtomEnum, ButtonPressEvent, ConnectionExt, EventMask, ImageFormat, KeyButMask, Motion, MotionNotifyEvent, Window,
        BUTTON_PRESS_EVENT, BUTTON_RELEASE_EVENT, MOTION_NOTIFY_EVENT,
    };
    use x11rb::rust_connection::RustConnection;

    /// One window at a time, so each test finds its own.
    static WINDOWS: Mutex<()> = Mutex::new(());

    /// Windows need a display; skip quietly on headless machines (CI).
    fn display_available() -> bool {
        cfg!(target_os = "linux") && std::env::var_os("DISPLAY").is_some_and(|d| !d.is_empty())
    }

    /// Runs the main-thread callbacks the plugin asks for, like a host's event loop.
    fn pump(instance: &mut PluginInstance<TestHost>, duration: Duration) {
        let end = Instant::now() + duration;
        while Instant::now() < end {
            instance.call_on_main_thread_callback();
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    const FLOATING: GuiConfiguration = GuiConfiguration { api_type: GuiApiType::X11, is_floating: true };

    /// Finds the deepest window titled `title`: the window manager's frame carries the title too.
    fn find_window(conn: &RustConnection, parent: Window, title: &[u8], depth: u32) -> Option<(u32, Window)> {
        let children = conn.query_tree(parent).ok()?.reply().ok()?.children;
        let deeper = children.into_iter().filter_map(|c| find_window(conn, c, title, depth + 1)).max_by_key(|m| m.0);
        deeper.or_else(|| {
            let name = conn.get_property(false, parent, AtomEnum::WM_NAME, AtomEnum::ANY, 0, 256).ok()?.reply().ok()?;
            (name.value == title).then_some((depth, parent))
        })
    }

    /// Waits up to three seconds for the window to show anything but one flat colour.
    fn wait_until_drawn(instance: &mut PluginInstance<TestHost>, conn: &RustConnection, id: Window, w: u16, h: u16) -> bool {
        for _ in 0..30 {
            let image = conn.get_image(ImageFormat::Z_PIXMAP, id, 0, 0, w, h, !0).unwrap().reply();
            if image.is_ok_and(|image| image.data.chunks(4).any(|pixel| pixel != &image.data[..4])) {
                return true;
            }
            pump(instance, Duration::from_millis(100));
        }
        false
    }

    #[test]
    fn opens_draws_and_closes_and_a_click_on_a_pad_plays_and_selects_it_and_a_drag_swaps_pads() {
        if !display_available() {
            return;
        }
        let _one = WINDOWS.lock().unwrap_or_else(|e| e.into_inner());
        let title = "Pads host test: click";
        let mut rig = Rig::new();
        let plugin = rig.instance.plugin_handle();
        let gui = plugin.get_extension::<PluginGui>().unwrap();
        assert!(gui.is_api_supported(&plugin, FLOATING));
        gui.create(&plugin, FLOATING).unwrap();
        gui.set_scale(&plugin, 1.0).unwrap();
        assert_eq!(gui.get_size(&plugin), Some(GuiSize { width: pads::editor::WIDTH as u32, height: pads::editor::HEIGHT as u32 }));
        gui.suggest_title(&plugin, &CString::new(title).unwrap());
        gui.show(&plugin).unwrap();

        let (conn, screen) = x11rb::connect(None).unwrap();
        let root = conn.setup().roots[screen].root;
        let (mut id, mut stable) = (None, 0);
        for _ in 0..300 {
            let found = find_window(&conn, root, title.as_bytes(), 0);
            stable = if found.is_some() && found == id { stable + 1 } else { 0 };
            id = found;
            if stable >= 10 {
                break;
            }
            pump(&mut rig.instance, Duration::from_millis(10));
        }
        let id = id.expect("the editor window should appear").1;
        let geometry = conn.get_geometry(id).unwrap().reply().unwrap();
        if !wait_until_drawn(&mut rig.instance, &conn, id, geometry.width, geometry.height) {
            // Seen with a screen that never presents (a closed laptop lid): the window exists
            // but never draws, so it never looks at the pointer either.
            eprintln!("skipped: the editor window never drew on this display");
            gui.destroy(&rig.instance.plugin_handle());
            return;
        }
        let scale = f32::from(geometry.width) / pads::editor::WIDTH;

        // Click pad 1 (bottom left); the audio thread plays it in the next block. A real pointer
        // passing over the window can spoil a synthetic click; try a few times.
        let at = |k: usize| {
            let c = pads::editor::default_pad_rect(k).center();
            ((c.x * scale) as i16, (c.y * scale) as i16)
        };
        let button = |response_type: u8, held: bool, (x, y): (i16, i16)| ButtonPressEvent {
            response_type,
            detail: 1,
            sequence: 0,
            time: x11rb::CURRENT_TIME,
            root,
            event: id,
            child: x11rb::NONE,
            root_x: 0,
            root_y: 0,
            event_x: x,
            event_y: y,
            state: if held { KeyButMask::BUTTON1 } else { KeyButMask::default() },
            same_screen: true,
        };
        let move_to = |held: bool, (x, y): (i16, i16)| MotionNotifyEvent {
            response_type: MOTION_NOTIFY_EVENT,
            detail: Motion::NORMAL,
            sequence: 0,
            time: x11rb::CURRENT_TIME,
            root,
            event: id,
            child: x11rb::NONE,
            root_x: 0,
            root_y: 0,
            event_x: x,
            event_y: y,
            state: if held { KeyButMask::BUTTON1 } else { KeyButMask::default() },
            same_screen: true,
        };
        let mut heard = 0.0;
        for _ in 0..3 {
            conn.send_event(false, id, EventMask::NO_EVENT, move_to(false, at(0))).unwrap();
            conn.flush().unwrap();
            pump(&mut rig.instance, Duration::from_millis(40));
            conn.send_event(false, id, EventMask::NO_EVENT, button(BUTTON_PRESS_EVENT, false, at(0))).unwrap();
            conn.flush().unwrap();
            pump(&mut rig.instance, Duration::from_millis(80));
            heard = peak(&rig.main(4800, &[]));
            conn.send_event(false, id, EventMask::NO_EVENT, button(BUTTON_RELEASE_EVENT, true, at(0))).unwrap();
            conn.flush().unwrap();
            pump(&mut rig.instance, Duration::from_millis(80));
            if heard > 0.0 {
                break;
            }
        }
        assert!(heard > 0.05, "the click played the kick: {heard}");

        let saved_doc = |rig: &mut Rig| pads::doc::load_state(&rig.save()).expect("the saved state loads").1;
        let mut selected = None;
        for _ in 0..3 {
            conn.send_event(false, id, EventMask::NO_EVENT, move_to(false, at(1))).unwrap();
            conn.send_event(false, id, EventMask::NO_EVENT, button(BUTTON_PRESS_EVENT, false, at(1))).unwrap();
            conn.flush().unwrap();
            pump(&mut rig.instance, Duration::from_millis(80));
            conn.send_event(false, id, EventMask::NO_EVENT, button(BUTTON_RELEASE_EVENT, true, at(1))).unwrap();
            conn.flush().unwrap();
            pump(&mut rig.instance, Duration::from_millis(80));
            selected = Some(saved_doc(&mut rig).view.selected_pad);
            if selected == Some(1) {
                break;
            }
        }
        assert_eq!(selected, Some(1), "a click on pad 2 selects it");

        // Drag pad 1 onto pad 2: they change places.
        let names = |doc: &Document| (doc.pads[0].name.clone(), doc.pads[1].name.clone());
        let before = names(&saved_doc(&mut rig));
        let mut swapped = false;
        for _ in 0..3 {
            conn.send_event(false, id, EventMask::NO_EVENT, move_to(false, at(0))).unwrap();
            conn.send_event(false, id, EventMask::NO_EVENT, button(BUTTON_PRESS_EVENT, false, at(0))).unwrap();
            conn.flush().unwrap();
            pump(&mut rig.instance, Duration::from_millis(60));
            let ((x0, y0), (x1, y1)) = (at(0), at(1));
            for step in 1..=6 {
                let x = x0 + (x1 - x0) * step / 6;
                let y = y0 + (y1 - y0) * step / 6;
                conn.send_event(false, id, EventMask::NO_EVENT, move_to(true, (x, y))).unwrap();
                conn.flush().unwrap();
                pump(&mut rig.instance, Duration::from_millis(30));
            }
            conn.send_event(false, id, EventMask::NO_EVENT, button(BUTTON_RELEASE_EVENT, true, at(1))).unwrap();
            conn.flush().unwrap();
            pump(&mut rig.instance, Duration::from_millis(80));
            let after = names(&saved_doc(&mut rig));
            swapped = after == (before.1.clone(), before.0.clone());
            if swapped {
                break;
            }
            assert_eq!(after, before, "a spoilt drag changes nothing");
        }
        assert!(swapped, "dragging pad 1 onto pad 2 swaps them: {before:?}");

        let plugin = rig.instance.plugin_handle();
        gui.hide(&plugin).unwrap();
        gui.destroy(&plugin);
        // And again: a host may open and close the editor many times.
        gui.create(&plugin, FLOATING).unwrap();
        gui.show(&plugin).unwrap();
        pump(&mut rig.instance, Duration::from_millis(200));
        gui.destroy(&rig.instance.plugin_handle());
    }
}
