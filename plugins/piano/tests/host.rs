//! Drives the plugin through the CLAP API the way a host does, in-process.

use clack_extensions::audio_ports::{AudioPortFlags, AudioPortInfoBuffer, AudioPortType, PluginAudioPorts};
use clack_extensions::note_ports::{NoteDialect, NoteDialects, NotePortInfoBuffer, PluginNotePorts};
use clack_extensions::params::{
    HostParams, HostParamsImplMainThread, HostParamsImplShared, ParamClearFlags, ParamInfoBuffer, ParamInfoFlags, ParamRescanFlags,
    PluginParams,
};
use clack_extensions::state::{HostState, HostStateImpl, PluginState};
use clack_host::events::event_types::{
    MidiEvent, NoteChokeEvent, NoteExpressionEvent, NoteExpressionType, NoteOffEvent, NoteOnEvent, ParamValueEvent,
};
use clack_host::prelude::*;
use piano::PLUGIN_ID;
use piano_engine::params::{self, COUNT, TABLE};
use piano_engine::{factory_patches, Patch};
use std::ffi::CString;
use std::sync::atomic::{AtomicUsize, Ordering};

const SR: f64 = 48_000.0;
const BLOCK: usize = 256;
/// Largest block the test host ever passes.
const MAX_FRAMES: usize = 4096;

struct HostShared {
    callback_requests: AtomicUsize,
}

impl SharedHandler<'_> for HostShared {
    fn request_restart(&self) {}
    fn request_process(&self) {}
    fn request_callback(&self) {
        self.callback_requests.fetch_add(1, Ordering::SeqCst);
    }
}

impl HostParamsImplShared for HostShared {
    fn request_flush(&self) {}
}

#[derive(Default)]
struct HostMain {
    value_rescans: AtomicUsize,
    dirty_marks: AtomicUsize,
}

impl MainThreadHandler<'_> for HostMain {}

impl HostParamsImplMainThread for HostMain {
    fn rescan(&self, flags: ParamRescanFlags) {
        assert_eq!(flags, ParamRescanFlags::VALUES, "only values ever change");
        self.value_rescans.fetch_add(1, Ordering::SeqCst);
    }
    fn clear(&self, _param_id: ClapId, _flags: ParamClearFlags) {}
}

impl HostStateImpl for HostMain {
    fn mark_dirty(&self) {
        self.dirty_marks.fetch_add(1, Ordering::SeqCst);
    }
}

struct TestHost;

impl HostHandlers for TestHost {
    type Shared<'a> = HostShared;
    type MainThread<'a> = HostMain;
    type AudioProcessor<'a> = ();

    fn declare_extensions(builder: &mut HostExtensions<Self>, _shared: &Self::Shared<'_>) {
        builder.register::<HostParams>().register::<HostState>();
    }
}

fn entry() -> PluginEntry {
    // Instances look for the user's presets as they start: send them to a folder that does not
    // exist, before the first one, so these tests never meet the real ones.
    static ELSEWHERE: std::sync::Once = std::sync::Once::new();
    ELSEWHERE.call_once(|| std::env::set_var("XDG_DATA_HOME", std::env::temp_dir().join("piano-host-tests-no-presets")));
    // Through the exported `clap_entry`, exactly what a host finds in the .clap file.
    // SAFETY: the descriptor is the plugin's own static entry point.
    unsafe { PluginEntry::load_from_raw(&piano::clap_entry, c"/test/piano.clap") }.unwrap()
}

fn new_instance() -> PluginInstance<TestHost> {
    let entry = entry();
    let info = HostInfo::new("test host", "dsds", "", "0").unwrap();
    let id = CString::new(PLUGIN_ID).unwrap();
    PluginInstance::<TestHost>::new(
        |_| HostShared { callback_requests: AtomicUsize::new(0) },
        |_| HostMain::default(),
        &entry,
        &id,
        &info,
    )
    .unwrap()
}

/// What a host counted: (value rescans, dirty marks).
fn heard(instance: &PluginInstance<TestHost>) -> (usize, usize) {
    instance.access_handler(|h| (h.value_rescans.load(Ordering::SeqCst), h.dirty_marks.load(Ordering::SeqCst)))
}

fn callback_requests(instance: &PluginInstance<TestHost>) -> usize {
    instance.access_shared_handler(|h| h.callback_requests.load(Ordering::SeqCst))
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
    /// The same with a note id of their own.
    OnId(u8, u32),
    OffId(u8, u32),
    OffAll,
    Choke(u8),
    Midi([u8; 3]),
    /// Table index, plain value.
    Param(usize, f64),
    Express(u8, NoteExpressionType, f64),
}

impl Ev {
    fn push(self, buffer: &mut EventBuffer, time: u32) {
        match self {
            Ev::On(k, v) => buffer.push(&NoteOnEvent::new(time, key(k), v)),
            Ev::Off(k) => buffer.push(&NoteOffEvent::new(time, key(k), 0.0)),
            Ev::OnId(k, n) => buffer.push(&NoteOnEvent::new(time, Pckn::new(0u16, 0u16, u16::from(k), n), 1.0)),
            Ev::OffId(k, n) => buffer.push(&NoteOffEvent::new(time, Pckn::new(0u16, 0u16, u16::from(k), n), 0.0)),
            Ev::OffAll => buffer.push(&NoteOffEvent::new(time, Pckn::match_all(), 0.0)),
            Ev::Choke(k) => buffer.push(&NoteChokeEvent::new(time, key(k))),
            Ev::Midi(data) => buffer.push(&MidiEvent::new(time, 0, data)),
            Ev::Param(i, value) => buffer.push(&ParamValueEvent::new(time, id(i), Pckn::match_all(), value)),
            Ev::Express(k, kind, value) => buffer.push(&NoteExpressionEvent::new(time, key(k), kind, value)),
        }
    }
}

fn id(index: usize) -> ClapId {
    ClapId::new(TABLE[index].id)
}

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
        Self { instance, processor: Some(processor), ports: AudioPorts::with_capacity(2, 1) }
    }

    fn with(patch: &Patch) -> Self {
        let mut rig = Self::new();
        assert!(rig.load(patch.to_json().as_bytes()));
        rig
    }

    /// Plays `frames` frames, stereo.
    fn run(&mut self, frames: usize, events: &[(usize, Ev)]) -> [Vec<f32>; 2] {
        self.run_in(frames, events, BLOCK)
    }

    /// The same in host blocks of `block`.
    fn run_in(&mut self, frames: usize, events: &[(usize, Ev)], block: usize) -> [Vec<f32>; 2] {
        let mut out = [Vec::with_capacity(frames), Vec::with_capacity(frames)];
        let mut start = 0;
        while start < frames {
            let end = (start + block).min(frames);
            let mut buffer = EventBuffer::new();
            for &(at, ev) in events.iter().filter(|(at, _)| (start..end).contains(at)) {
                ev.push(&mut buffer, (at - start) as u32);
            }
            let got = self.block(end - start, 2, &buffer);
            for (channel, frames) in out.iter_mut().zip(got) {
                channel.extend(frames);
            }
            start = end;
        }
        out
    }

    fn block(&mut self, n: usize, channels: usize, events: &EventBuffer) -> Vec<Vec<f32>> {
        // Garbage, so anything the plugin leaves unwritten shows.
        let mut buffers = vec![vec![9.0f32; n]; channels];
        let mut out_events = EventBuffer::new();
        let mut outputs = self.ports.with_output_buffers([AudioPortBuffer {
            latency: 0,
            channels: AudioPortBufferType::f32_output_only(buffers.iter_mut().map(|c| c.as_mut_slice()).collect::<Vec<_>>()),
        }]);
        let processor = self.processor.as_mut().unwrap();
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
        assert!(buffers.iter().flatten().all(|v| v.is_finite() && v.abs() <= 1.0), "bad output");
        buffers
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

    fn param(&mut self, index: usize) -> f64 {
        let plugin = self.instance.plugin_handle();
        let params = plugin.get_extension::<PluginParams>().unwrap();
        params.get_value(&plugin, id(index)).unwrap()
    }
}

impl Drop for Rig {
    fn drop(&mut self) {
        if let Some(processor) = self.processor.take() {
            self.instance.deactivate(processor.stop_processing());
        }
    }
}

fn peak(samples: &[f32]) -> f32 {
    samples.iter().fold(0.0, |m, v| m.max(v.abs()))
}

/// Pitch of the first partial near `near`, by how its phase turns between two halves of `x`.
fn pitch(x: &[f32], near: f64) -> f64 {
    let n = x.len() / 2;
    let vector = |from: usize, hz: f64| {
        (0..n).fold((0.0, 0.0), |(re, im), i| {
            let w = 1.0 - (std::f64::consts::TAU * i as f64 / n as f64).cos();
            let (s, c) = (std::f64::consts::TAU * hz * (from + i) as f64 / SR).sin_cos();
            (re + w * f64::from(x[from + i]) * c, im - w * f64::from(x[from + i]) * s)
        })
    };
    [16, 4, 1].iter().fold(near, |hz, part| {
        let hop = n / part;
        let (a, b) = (vector(0, hz), vector(hop, hz));
        hz + (b.1 * a.0 - b.0 * a.1).atan2(b.0 * a.0 + b.1 * a.1) * SR / (std::f64::consts::TAU * hop as f64)
    })
}

fn semitones(from: f64, to: f64) -> f64 {
    12.0 * (to / from).log2()
}

/// The strings alone, in tune.
fn strings() -> Patch {
    ["ringing", "knock", "board", "detune"].iter().fold(Patch::init(), |p, key| p.with(key, 0.0))
}

const C4: f64 = 261.625565;

// ---- what it says it is -------------------------------------------------------------------

#[test]
fn describes_itself_as_a_stereo_instrument() {
    let entry = entry();
    let factory = entry.get_plugin_factory().unwrap();
    let descriptors: Vec<_> = factory.plugin_descriptors().collect();
    assert_eq!(descriptors.len(), 1);
    let d = &descriptors[0];
    assert_eq!(d.id().unwrap().to_str().unwrap(), "com.dsds.piano");
    assert_eq!(d.name().unwrap().to_str().unwrap(), "Piano");
    let features: Vec<&str> = d.features().map(|f| f.to_str().unwrap()).collect();
    assert_eq!(features, ["instrument", "synthesizer", "stereo"]);

    let mut instance = new_instance();
    let plugin = instance.plugin_handle();
    let ports = plugin.get_extension::<PluginAudioPorts>().unwrap();
    assert_eq!((ports.count(&plugin, true), ports.count(&plugin, false)), (0, 1));
    let mut buffer = AudioPortInfoBuffer::new();
    let info = ports.get(&plugin, 0, false, &mut buffer).unwrap();
    assert_eq!((info.channel_count, info.port_type, info.flags), (2, Some(AudioPortType::STEREO), AudioPortFlags::IS_MAIN));
    let notes = plugin.get_extension::<PluginNotePorts>().unwrap();
    assert_eq!((notes.count(&plugin, true), notes.count(&plugin, false)), (1, 0));
    let mut buffer = NotePortInfoBuffer::new();
    let info = notes.get(&plugin, 0, true, &mut buffer).unwrap();
    assert!(info.supported_dialects.contains(NoteDialects::CLAP | NoteDialects::MIDI));
    assert_eq!(info.preferred_dialect, Some(NoteDialect::Clap));
}

#[test]
fn exposes_every_parameter_with_its_group_and_text() {
    let mut instance = new_instance();
    let plugin = instance.plugin_handle();
    let params = plugin.get_extension::<PluginParams>().unwrap();
    assert_eq!(params.count(&plugin) as usize, COUNT);
    for (i, p) in TABLE.iter().enumerate() {
        let mut buffer = ParamInfoBuffer::new();
        let info = params.get_info(&plugin, i as u32, &mut buffer).unwrap();
        assert_eq!((info.id.get(), info.name, info.module), (p.id, p.spec.name.as_bytes(), p.module.as_bytes()));
        assert!(info.flags.contains(ParamInfoFlags::IS_AUTOMATABLE));
        assert_eq!(info.flags.contains(ParamInfoFlags::IS_STEPPED), p.spec.is_stepped(), "{}", p.spec.key);
    }
    let text = |index: usize, value: f64| {
        let mut buffer = [0u8; 64];
        String::from_utf8_lossy(params.value_to_text(&plugin, id(index), value, &mut buffer).unwrap()).into_owned()
    };
    assert_eq!((text(params::DETUNE, 4.0), text(params::VOLUME, -48.0), text(params::HAMMER, 0.3)), ("4.00 ct".into(), "-inf dB".into(), "30 %".into()));
    assert_eq!(params.text_to_value(&plugin, id(params::TUNE), c"-12 st"), Some(-12.0));
}

// ---- playing ------------------------------------------------------------------------------

#[test]
fn a_note_sounds_at_its_pitch_until_it_is_let_go() {
    for (on, off) in [(Ev::On(60, 0.8), Ev::Off(60)), (Ev::Midi([0x93, 60, 100]), Ev::Midi([0x83, 60, 0])), (Ev::On(60, 0.8), Ev::OffAll)] {
        let mut rig = Rig::with(&strings());
        let [l, r] = rig.run(36_000, &[(1000, on), (20_000, off)]);
        assert_eq!(peak(&l[..1000]), 0.0, "nothing before the note");
        assert!(peak(&l[1000..1480]) > 0.02, "it starts where it was asked to");
        // Tuned as a piano is, which is a few hundredths off equal steps.
        let off_by = semitones(C4, pitch(&l[4000..20_000], C4));
        assert!(off_by.abs() < 0.06, "{off_by}");
        assert!(peak(&l[34_000..]) < 1e-3 && peak(&r[34_000..]) < 1e-3, "it ends: {}", peak(&l[34_000..]));
    }
}

#[test]
fn the_end_of_an_earlier_note_does_not_end_a_later_one_on_the_same_key() {
    let mut rig = Rig::with(&strings());
    let [l, _] = rig.run(44_000, &[(0, Ev::OnId(60, 1)), (5000, Ev::OnId(60, 2)), (6000, Ev::OffId(60, 1)), (24_000, Ev::OffId(60, 2))]);
    assert!(peak(&l[18_000..24_000]) > 0.01, "the second note goes on");
    assert!(peak(&l[40_000..]) < 1e-3, "until its own end");
}

#[test]
fn the_pedal_holds_what_is_let_go() {
    let mut rig = Rig::with(&strings());
    let events = [(0, Ev::Midi([0xb0, 64, 127])), (100, Ev::On(60, 0.9)), (8000, Ev::Off(60)), (30_000, Ev::Midi([0xb0, 64, 0]))];
    let [l, _] = rig.run(48_000, &events);
    assert!(peak(&l[24_000..30_000]) > 0.01 && peak(&l[44_000..]) < 1e-3);
}

#[test]
fn slides_volume_and_pan_of_the_host_reach_the_note() {
    let play = |more: &[(usize, Ev)]| {
        let mut events = vec![(0, Ev::On(60, 1.0))];
        events.extend_from_slice(more);
        Rig::with(&strings()).run(24_000, &events)
    };
    let plain = play(&[]);
    let slid = play(&[(4000, Ev::Express(60, NoteExpressionType::Tuning, 7.0))]);
    let high = C4 * (7f64 / 12.0).exp2();
    assert!((semitones(C4, pitch(&slid[0][8000..], high)) - 7.0).abs() < 0.06);
    let left = play(&[(4000, Ev::Express(60, NoteExpressionType::Pan, 0.0)), (4000, Ev::Express(60, NoteExpressionType::Volume, 0.5))]);
    let part = peak(&left[0][8000..]) / peak(&plain[0][8000..]);
    assert!((0.4..0.75).contains(&part), "half as loud: {part}");
    let side = |x: &[Vec<f32>; 2]| peak(&x[1][8000..]) / peak(&x[0][8000..]);
    assert!(side(&left) < 0.8 * side(&plain), "{} {}", side(&left), side(&plain));
}

#[test]
fn a_choke_cuts_and_the_wheel_bends() {
    let mut rig = Rig::with(&strings());
    let [l, _] = rig.run(24_000, &[(0, Ev::Midi([0xe0, 127, 127])), (0, Ev::On(60, 1.0)), (16_000, Ev::Choke(60))]);
    let bent = semitones(C4, pitch(&l[4000..16_000], C4 * (2f64 / 12.0).exp2()));
    assert!((bent - 2.0).abs() < 0.06, "{bent}");
    assert!(peak(&l[18_000..]) < 1e-3);
}

#[test]
fn automation_is_heard() {
    let mut rig = Rig::with(&strings());
    let [l, _] = rig.run(24_000, &[(0, Ev::On(60, 1.0)), (12_100, Ev::Param(params::VOLUME, -48.0))]);
    assert!(peak(&l[11_800..12_100]) > 0.01 && peak(&l[17_000..]) < 2e-3);
    assert_eq!(rig.param(params::VOLUME), -48.0);
}

#[test]
fn the_sound_does_not_depend_on_the_hosts_block_size() {
    let patch = factory_patches().into_iter().find(|p| p.name == "Bright Evening Grand").unwrap();
    let events = [
        (100, Ev::On(50, 0.9)),
        (3000, Ev::Midi([0xe0, 0, 100])),
        (4100, Ev::Param(params::PEDAL, 0.6)),
        (5003, Ev::Express(50, NoteExpressionType::Tuning, 0.4)),
        (7001, Ev::On(57, 0.7)),
        (9000, Ev::Off(50)),
        (12_345, Ev::Off(57)),
    ];
    let play = |block: usize| Rig::with(&patch).run_in(20_000, &events, block);
    let whole = play(4096);
    assert!(peak(&whole[0]) > 0.05);
    for block in [1, 48, 333, 1024] {
        let other = play(block);
        assert!(whole == other, "blocks of {block}");
    }
}

#[test]
fn a_mono_output_gets_both_sides_and_more_channels_are_silent() {
    let mut rig = Rig::with(&strings());
    let mut events = EventBuffer::new();
    Ev::On(60, 1.0).push(&mut events, 0);
    let out = rig.block(2048, 1, &events);
    assert!(peak(&out[0]) > 0.05);
    let out = rig.block(2048, 4, &EventBuffer::new());
    assert!(peak(&out[0]) > 0.05 && peak(&out[1]) > 0.05 && peak(&out[2]) == 0.0 && peak(&out[3]) == 0.0);
}

#[test]
fn a_reset_silences_everything() {
    let mut rig = Rig::with(&strings());
    rig.run(4800, &[(0, Ev::On(60, 1.0))]);
    rig.reset();
    assert_eq!(peak(&rig.run(4800, &[])[0]), 0.0);
}

// ---- state --------------------------------------------------------------------------------

#[test]
fn the_state_makes_the_round_trip() {
    let mut rig = Rig::new();
    rig.run(BLOCK, &[(0, Ev::Param(params::DETUNE, 5.5)), (1, Ev::Param(params::BEND, 4.0))]);
    let saved = rig.save();
    let json: serde_json::Value = serde_json::from_slice(&saved).unwrap();
    assert_eq!((json["format"].as_str(), json["values"]["detune"].as_f64()), (Some("dsds.piano"), Some(5.5)));
    let mut other = Rig::with(&strings());
    let (asked, before) = (callback_requests(&other.instance), heard(&other.instance));
    assert!(other.load(&saved));
    assert_eq!((other.param(params::DETUNE), other.param(params::BEND)), (5.5, 4.0));
    assert_eq!(other.save(), saved);
    assert!(callback_requests(&other.instance) > asked);
    other.instance.call_on_main_thread_callback();
    assert_eq!(heard(&other.instance).0, before.0 + 1, "the host reads the values again");
    for bad in [&b"not json"[..], br#"{"format":"dsds.growl","version":1}"#, br#"{"format":"dsds.piano","version":77}"#] {
        assert!(!other.load(bad));
    }
    assert_eq!(other.save(), saved, "a refused state changes nothing");
}

#[test]
fn every_factory_sound_plays_through_the_host_in_stereo_and_under_full_scale() {
    let mut rig = Rig::new();
    for patch in factory_patches() {
        assert!(rig.load(patch.to_json().as_bytes()));
        rig.reset();
        // `run` itself checks for full scale.
        let [l, r] = rig.run(9600, &[(0, Ev::On(45, 1.0)), (7000, Ev::Off(45))]);
        assert!(peak(&l) > 0.01 && peak(&r) > 0.01, "{}", patch.name);
    }
}
