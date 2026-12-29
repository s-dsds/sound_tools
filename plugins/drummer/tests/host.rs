//! Drives the plugin through the CLAP API the way a host does, in-process.

use clack_extensions::audio_ports::{AudioPortFlags, AudioPortInfoBuffer, AudioPortType, PluginAudioPorts};
use clack_extensions::note_name::{NoteNameBuffer, PluginNoteName};
use clack_extensions::note_ports::{NoteDialect, NoteDialects, NotePortInfoBuffer, PluginNotePorts};
use clack_extensions::params::{
    HostParams, HostParamsImplMainThread, HostParamsImplShared, ParamClearFlags, ParamInfoBuffer, ParamInfoFlags, ParamRescanFlags,
    PluginParams,
};
use clack_extensions::state::{HostState, HostStateImpl, PluginState};
use clack_host::events::event_types::{
    MidiEvent, NoteChokeEvent, NoteOffEvent, NoteOnEvent, ParamValueEvent,
};
use clack_host::prelude::*;
use drummer::PLUGIN_ID;
use drummer_engine::params::{self, COUNT, TABLE};
use drummer_engine::{factory_patches, Patch, OUTPUTS, OUTPUT_NAMES};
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
    ELSEWHERE.call_once(|| std::env::set_var("XDG_DATA_HOME", std::env::temp_dir().join("drummer-host-tests-no-presets")));
    // Through the exported `clap_entry`, exactly what a host finds in the .clap file.
    // SAFETY: the descriptor is the plugin's own static entry point.
    unsafe { PluginEntry::load_from_raw(&drummer::clap_entry, c"/test/drummer.clap") }.unwrap()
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
    Choke(u8),
    Midi([u8; 3]),
    /// Table index, plain value.
    Param(usize, f64),
    ChokeAll,
}

impl Ev {
    fn push(self, buffer: &mut EventBuffer, time: u32) {
        match self {
            Ev::On(k, v) => buffer.push(&NoteOnEvent::new(time, key(k), v)),
            Ev::Off(k) => buffer.push(&NoteOffEvent::new(time, key(k), 0.0)),
            Ev::Choke(k) => buffer.push(&NoteChokeEvent::new(time, key(k))),
            Ev::Midi(data) => buffer.push(&MidiEvent::new(time, 0, data)),
            Ev::Param(i, value) => buffer.push(&ParamValueEvent::new(time, id(i), Pckn::match_all(), value)),
            Ev::ChokeAll => buffer.push(&NoteChokeEvent::new(time, Pckn::match_all())),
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
        Self { instance, processor: Some(processor), ports: AudioPorts::with_capacity(4 * OUTPUTS, OUTPUTS) }
    }

    fn with(patch: &Patch) -> Self {
        let mut rig = Self::new();
        assert!(rig.load(patch.to_json().as_bytes()));
        rig
    }

    /// Plays `frames` frames; left and right of every output in turn.
    fn run(&mut self, frames: usize, events: &[(usize, Ev)]) -> Vec<Vec<f32>> {
        self.run_in(frames, events, BLOCK)
    }

    /// The same in host blocks of `block`.
    fn run_in(&mut self, frames: usize, events: &[(usize, Ev)], block: usize) -> Vec<Vec<f32>> {
        let mut out = vec![Vec::with_capacity(frames); 2 * OUTPUTS];
        let mut start = 0;
        while start < frames {
            let end = (start + block).min(frames);
            let mut buffer = EventBuffer::new();
            for &(at, ev) in events.iter().filter(|(at, _)| (start..end).contains(at)) {
                ev.push(&mut buffer, (at - start) as u32);
            }
            let got = self.block(end - start, &[2; OUTPUTS], &buffer);
            for (channel, frames) in out.iter_mut().zip(got) {
                channel.extend(frames);
            }
            start = end;
        }
        out
    }

    /// `ports` has the number of channels of each output.
    fn block(&mut self, n: usize, ports: &[usize], events: &EventBuffer) -> Vec<Vec<f32>> {
        // Garbage, so anything the plugin leaves unwritten shows.
        let mut buffers = vec![vec![9.0f32; n]; ports.iter().sum()];
        let mut rest = buffers.iter_mut();
        let given: Vec<_> = ports
            .iter()
            .map(|channels| AudioPortBuffer {
                latency: 0,
                channels: AudioPortBufferType::f32_output_only(rest.by_ref().take(*channels).map(|c| c.as_mut_slice()).collect::<Vec<_>>()),
            })
            .collect();
        let mut out_events = EventBuffer::new();
        let mut outputs = self.ports.with_output_buffers(given);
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
        assert!(buffers.iter().flatten().all(|v| v.is_finite() && v.abs() <= 4.0), "bad output");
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

// ---- what it says it is -------------------------------------------------------------------

#[test]
fn describes_itself_as_a_drum_kit_with_an_output_for_every_microphone() {
    let entry = entry();
    let factory = entry.get_plugin_factory().unwrap();
    let descriptors: Vec<_> = factory.plugin_descriptors().collect();
    assert_eq!(descriptors.len(), 1);
    let d = &descriptors[0];
    assert_eq!(d.id().unwrap().to_str().unwrap(), "com.dsds.drummer");
    assert_eq!(d.name().unwrap().to_str().unwrap(), "Drummer");
    let features: Vec<&str> = d.features().map(|f| f.to_str().unwrap()).collect();
    assert_eq!(features, ["instrument", "drum", "stereo"]);

    let mut instance = new_instance();
    let plugin = instance.plugin_handle();
    let ports = plugin.get_extension::<PluginAudioPorts>().unwrap();
    assert_eq!((ports.count(&plugin, true), ports.count(&plugin, false)), (0, OUTPUTS as u32));
    for (i, name) in OUTPUT_NAMES.iter().enumerate() {
        let mut buffer = AudioPortInfoBuffer::new();
        let info = ports.get(&plugin, i as u32, false, &mut buffer).unwrap();
        assert_eq!((info.name, info.channel_count, info.port_type), (name.as_bytes(), 2, Some(AudioPortType::STEREO)));
        assert_eq!(info.flags.contains(AudioPortFlags::IS_MAIN), i == 0);
    }
    let notes = plugin.get_extension::<PluginNotePorts>().unwrap();
    assert_eq!((notes.count(&plugin, true), notes.count(&plugin, false)), (1, 0));
    let mut buffer = NotePortInfoBuffer::new();
    let info = notes.get(&plugin, 0, true, &mut buffer).unwrap();
    assert!(info.supported_dialects.contains(NoteDialects::CLAP | NoteDialects::MIDI));
    assert_eq!(info.preferred_dialect, Some(NoteDialect::Clap));
    let names = plugin.get_extension::<PluginNoteName>().unwrap();
    assert_eq!(names.count(&plugin), 24);
    let mut buffer = NoteNameBuffer::new();
    let name = names.get(&plugin, 2, &mut buffer).unwrap();
    assert_eq!((name.name, name.key.into_specific()), (&b"Snare"[..], Some(38)));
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
    assert_eq!((text(params::HAT_FOOT, 0.45), text(params::MIC_ROOM, -60.0)), ("45 %".into(), "-inf dB".into()));
    assert_eq!(params.text_to_value(&plugin, id(params::SNARE_TUNE), c"-2 st"), Some(-2.0));
}

// ---- playing ------------------------------------------------------------------------------

#[test]
fn a_stroke_sounds_from_its_frame_on() {
    for on in [Ev::On(38, 0.8), Ev::Midi([0x99, 38, 100])] {
        let mut rig = Rig::new();
        let out = rig.run(6000, &[(1000, on)]);
        assert_eq!(peak(&out[0][..1000]), 0.0, "nothing before the stroke");
        assert!(peak(&out[0][1000..1240]) > 0.02 && peak(&out[1][1000..1240]) > 0.02, "it starts at its frame");
        assert!(out[2..].iter().flatten().all(|x| *x == 0.0), "Direct outs is off");
    }
}

#[test]
fn the_microphones_have_outputs_of_their_own_and_a_host_may_leave_them_out() {
    let mut rig = Rig::new();
    let out = rig.run(9600, &[(0, Ev::Param(params::DIRECT, 1.0)), (1, Ev::On(36, 0.9)), (2, Ev::On(38, 0.9)), (3, Ev::On(41, 0.9)), (4, Ev::On(46, 0.9))]);
    for (name, sides) in OUTPUT_NAMES.iter().zip(out.chunks(2)) {
        assert!(peak(&sides[0]) > 0.02 && peak(&sides[1]) > 0.02, "{name}");
    }
    // Only the main one; then a mono main one, a mono microphone, one that is as it should be, and one too many channels.
    for ports in [&[2][..], &[1, 1, 2, 4], &[2, 0, 2]] {
        let mut events = EventBuffer::new();
        Ev::On(38, 0.9).push(&mut events, 0);
        let out = rig.block(2048, ports, &events);
        assert!(peak(&out[0]) > 0.02);
        if ports.len() == 4 {
            assert!(peak(&out[1]) == 0.0 && peak(&out[2]) > 0.02 && peak(&out[4]) > 0.001 && peak(&out[6]) == 0.0);
        }
    }
}

#[test]
fn drums_ring_on_after_their_note_and_a_choke_of_everything_stops_them() {
    let mut rig = Rig::new();
    let run = |rig: &mut Rig, ev: Ev| {
        rig.reset();
        peak(&rig.run(24_000, &[(0, Ev::On(49, 0.9)), (4000, ev)])[0][16_000..])
    };
    let on = run(&mut rig, Ev::On(0, 0.5));
    assert!(on > 0.003, "{on}");
    assert_eq!(run(&mut rig, Ev::Off(49)), on);
    assert_eq!(run(&mut rig, Ev::Midi([0xb0, 123, 0])), on);
    assert_eq!(run(&mut rig, Ev::Choke(49)), on);
    for all in [Ev::ChokeAll, Ev::Midi([0xb0, 120, 0])] {
        assert!(run(&mut rig, all) < 0.03 * on);
    }
}

#[test]
fn automation_is_heard_at_its_frame() {
    let mut rig = Rig::new();
    let out = rig.run(24_000, &[(0, Ev::On(49, 1.0)), (12_100, Ev::Param(params::VOLUME, -60.0))]);
    assert!(peak(&out[0][11_800..12_100]) > 0.005 && peak(&out[0][16_000..]) < 1e-4);
    assert_eq!(rig.param(params::VOLUME), -60.0);
}

#[test]
fn the_sound_does_not_depend_on_the_hosts_block_size() {
    let patch = factory_patches().into_iter().find(|p| p.name == "Tight Ska").unwrap();
    let events = [
        (100, Ev::On(36, 0.9)),
        (3000, Ev::On(39, 0.9)),
        (4100, Ev::Param(params::HAT_FOOT, 0.6)),
        (5003, Ev::On(42, 0.9)),
        (7001, Ev::On(52, 0.7)),
        (9000, Ev::Off(52)),
        (12_345, Ev::On(58, 0.8)),
    ];
    let play = |block: usize| Rig::with(&patch).run_in(20_000, &events, block);
    let whole = play(4096);
    assert!(peak(&whole[0]) > 0.05);
    for block in [1, 48, 333, 1024] {
        assert!(play(block) == whole, "blocks of {block}");
    }
}

#[test]
fn a_reset_silences_everything() {
    let mut rig = Rig::new();
    rig.run(4800, &[(0, Ev::On(49, 1.0))]);
    rig.reset();
    assert_eq!(peak(&rig.run(4800, &[])[0]), 0.0);
}

// ---- state --------------------------------------------------------------------------------

#[test]
fn the_state_makes_the_round_trip() {
    let mut rig = Rig::new();
    rig.run(BLOCK, &[(0, Ev::Param(params::KICK_TUNE, 1.5)), (1, Ev::Param(params::SEED, 4.0))]);
    let saved = rig.save();
    let json: serde_json::Value = serde_json::from_slice(&saved).unwrap();
    assert_eq!((json["format"].as_str(), json["values"]["kick_tune"].as_f64()), (Some("dsds.drummer"), Some(1.5)));
    let mut other = Rig::with(&factory_patches()[3]);
    let (asked, before) = (callback_requests(&other.instance), heard(&other.instance));
    assert!(other.load(&saved));
    assert_eq!((other.param(params::KICK_TUNE), other.param(params::SEED)), (1.5, 4.0));
    assert_eq!(other.save(), saved);
    assert!(callback_requests(&other.instance) > asked);
    other.instance.call_on_main_thread_callback();
    assert_eq!(heard(&other.instance).0, before.0 + 1, "the host reads the values again");
    for bad in [&b"not json"[..], br#"{"format":"dsds.growl","version":1}"#, br#"{"format":"dsds.drummer","version":77}"#] {
        assert!(!other.load(bad));
    }
    assert_eq!(other.save(), saved, "a refused state changes nothing");
}

#[test]
fn every_kit_plays_through_the_host_in_stereo() {
    let mut rig = Rig::new();
    for patch in factory_patches() {
        assert!(rig.load(patch.to_json().as_bytes()));
        rig.reset();
        let out = rig.run(9600, &[(0, Ev::On(38, 1.0)), (3000, Ev::On(46, 0.8))]);
        assert!(peak(&out[0]) > 0.05 && peak(&out[1]) > 0.05, "{}", patch.name);
    }
}
