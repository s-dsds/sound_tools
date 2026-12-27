//! Drives the plugin through the CLAP API the way a host does, in-process.

use horns_engine::measure::{db, rms};
use horns_engine::params::{index_of, table, PARAMS};
use horns_engine::Patch;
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
use horns::PLUGIN_ID;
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
    ELSEWHERE.call_once(|| std::env::set_var("XDG_DATA_HOME", std::env::temp_dir().join("horns-host-tests-no-presets")));
    // Through the exported `clap_entry`, exactly what a host finds in the .clap file.
    // SAFETY: the descriptor is the plugin's own static entry point.
    unsafe { PluginEntry::load_from_raw(&horns::clap_entry, c"/test/horns.clap") }.unwrap()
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
    ClapId::new(table()[index].id)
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


fn index(key: &str) -> usize {
    index_of(key).unwrap()
}

/// How many semitones `samples` sound away from `key`, looking near `key + near`.
fn off(samples: &[f32], key: u8, near: f64) -> f64 {
    let hz = |k: f64| 440.0 * 2f64.powf((k - 69.0) / 12.0);
    let found = horns_engine::measure::pitch(samples, hz(f64::from(key) + near), SR);
    found.map_or(f64::NAN, |f| 12.0 * (f / hz(f64::from(key))).log2())
}

/// A trumpet on its own, in the middle, without anything that wavers.
fn trumpet() -> Patch {
    ["sax_on", "trombone_on", "trumpet_pan", "trumpet_vib_depth", "looseness", "air"].into_iter().fold(Patch::named("Trumpet", "Test"), |p, key| p.with(key, 0.0))
}

// ---- what it says it is -------------------------------------------------------------------

#[test]
fn describes_itself_as_a_stereo_instrument() {
    let entry = entry();
    let factory = entry.get_plugin_factory().unwrap();
    let descriptors: Vec<_> = factory.plugin_descriptors().collect();
    assert_eq!(descriptors.len(), 1);
    let d = &descriptors[0];
    assert_eq!(d.id().unwrap().to_str().unwrap(), "com.dsds.horns");
    assert_eq!(d.name().unwrap().to_str().unwrap(), "Horns");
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
    assert_eq!(params.count(&plugin) as usize, PARAMS);
    for (i, p) in table().iter().enumerate() {
        let mut buffer = ParamInfoBuffer::new();
        let info = params.get_info(&plugin, i as u32, &mut buffer).unwrap();
        assert_eq!(info.id.get(), p.id);
        assert!(!info.name.is_empty() && !info.module.is_empty(), "{}", p.key);
        assert!(info.flags.contains(ParamInfoFlags::IS_AUTOMATABLE));
        assert_eq!(info.flags.contains(ParamInfoFlags::IS_STEPPED), p.spec.is_stepped(), "{}", p.key);
    }
    let text = |index: usize, value: f64| {
        let mut buffer = [0u8; 64];
        String::from_utf8_lossy(params.value_to_text(&plugin, id(index), value, &mut buffer).unwrap()).into_owned()
    };
    assert_eq!((text(index("volume"), -60.0), text(index("volume"), -6.0)), ("-inf dB".into(), "-6.0 dB".into()));
    assert_eq!(text(index("articulation"), 3.0), "Fall");
    assert_eq!(params.text_to_value(&plugin, id(index("volume")), c"-12 dB"), Some(-12.0));
}

// ---- playing ------------------------------------------------------------------------------

#[test]
fn a_note_sounds_at_its_pitch_until_it_is_let_go() {
    for (on, off_) in [(Ev::On(65, 0.7), Ev::Off(65)), (Ev::Midi([0x93, 65, 90]), Ev::Midi([0x83, 65, 0])), (Ev::On(65, 0.7), Ev::OffAll)] {
        let mut rig = Rig::with(&trumpet());
        let [l, r] = rig.run(48_000, &[(1000, on), (24_000, off_)]);
        assert_eq!(peak(&l[..1000]), 0.0, "nothing before the note");
        assert!(peak(&l[1000..6000]) > 0.05, "it starts: {}", peak(&l[1000..6000]));
        assert!(off(&l[12_000..24_000], 65, 0.0).abs() < 0.08, "{}", off(&l[12_000..24_000], 65, 0.0));
        assert!(peak(&l[44_000..]) < 1e-3 && peak(&r[44_000..]) < 1e-3, "it ends: {}", peak(&l[44_000..]));
    }
}

#[test]
fn a_midi_note_without_velocity_ends_the_note() {
    let mut rig = Rig::with(&trumpet());
    let [l, _] = rig.run(36_000, &[(0, Ev::On(65, 0.8)), (12_000, Ev::Midi([0x90, 65, 0]))]);
    assert!(peak(&l[30_000..]) < 1e-3);
}

#[test]
fn the_end_of_an_earlier_note_does_not_end_a_later_one_on_the_same_key() {
    let mut rig = Rig::with(&trumpet());
    let [l, _] = rig.run(50_000, &[(0, Ev::OnId(65, 1)), (5000, Ev::OnId(65, 2)), (6000, Ev::OffId(65, 1)), (28_000, Ev::OffId(65, 2))]);
    assert!(peak(&l[20_000..28_000]) > 0.05, "the second note goes on");
    assert!(peak(&l[46_000..]) < 1e-3, "until its own end");
}

#[test]
fn the_factory_sound_plays_in_stereo_and_stays_under_full_scale() {
    let mut rig = Rig::new();
    let [l, r] = rig.run(24_000, &[(0, Ev::On(60, 1.0))]);
    assert!(peak(&l) > 0.05 && peak(&r) > 0.05 && l != r);
}

#[test]
fn the_sound_does_not_depend_on_the_hosts_block_size() {
    let events = [
        (100, Ev::On(62, 0.9)),
        (3000, Ev::Midi([0xe0, 0, 100])),
        (5001, Ev::Param(index("volume"), -14.0)),
        (6100, Ev::Express(62, NoteExpressionType::Volume, 0.5)),
        (7777, Ev::On(67, 0.7)),
        (9000, Ev::Off(67)),
    ];
    let play = |block| Rig::new().run_in(16_000, &events, block);
    let reference = play(BLOCK);
    assert!(peak(&reference[0]) > 0.02);
    for block in [64, 333, MAX_FRAMES] {
        let out = play(block);
        let worst = reference.iter().flatten().zip(out.iter().flatten()).fold(0.0f32, |m, (a, b)| m.max((a - b).abs()));
        assert!(worst < 1e-6, "blocks of {block}: {worst}");
    }
}

#[test]
fn the_articulation_can_be_automated_note_by_note() {
    let how = index("articulation");
    let mut rig = Rig::with(&trumpet());
    // The first note is a stab however long it is held, the second is plain.
    let events = [(0, Ev::Param(how, 1.0)), (0, Ev::On(65, 0.8)), (24_000, Ev::Off(65)), (30_000, Ev::Param(how, 0.0)), (30_000, Ev::On(67, 0.8))];
    assert_eq!(horns_engine::Articulation::ALL[1], horns_engine::Articulation::Stab);
    let [l, _] = rig.run(60_000, &events);
    assert!(peak(&l[..6000]) > 0.05 && peak(&l[20_000..24_000]) < 1e-3, "{}", peak(&l[20_000..24_000]));
    assert!(peak(&l[50_000..]) > 0.05);
}

#[test]
fn a_mono_output_gets_the_middle() {
    let mut events = EventBuffer::new();
    Ev::On(60, 0.6).push(&mut events, 0);
    let stereo = Rig::new().block(MAX_FRAMES, 2, &events);
    let mono = Rig::new().block(MAX_FRAMES, 1, &events);
    assert!(peak(&mono[0]) > 0.01);
    for ((m, l), r) in mono[0].iter().zip(&stereo[0]).zip(&stereo[1]) {
        assert!((m - 0.5 * (l + r)).abs() < 1e-6);
    }
}

// ---- controllers --------------------------------------------------------------------------

#[test]
fn the_pitch_wheel_and_note_tuning_bend_the_note() {
    let mut rig = Rig::with(&trumpet());
    rig.run(1000, &[(0, Ev::On(65, 0.6))]);
    let mut bent = |ev, near| {
        let [l, _] = rig.run(16_000, &[(0, ev)]);
        off(&l[8000..], 65, near)
    };
    let (up, middle) = (bent(Ev::Midi([0xe0, 127, 127]), 2.0), bent(Ev::Midi([0xe0, 0, 64]), 0.0));
    assert!((up - 2.0).abs() < 0.12 && middle.abs() < 0.08, "{up} {middle}");
    let tuned = bent(Ev::Express(65, NoteExpressionType::Tuning, 3.0), 3.0);
    assert!((tuned - 3.0).abs() < 0.12, "{tuned}");
    let other = bent(Ev::Express(50, NoteExpressionType::Tuning, -5.0), 3.0);
    assert!((other - 3.0).abs() < 0.12, "another key's tuning is not its business: {other}");
}

#[test]
fn volume_pressure_and_pan_act_on_the_breath_and_the_place() {
    let play = |ev: Option<Ev>| {
        let events: Vec<(usize, Ev)> = [Some(Ev::On(65, 0.4)), ev].into_iter().flatten().map(|ev| (0, ev)).collect();
        let [l, r] = Rig::with(&trumpet()).run(24_000, &events);
        (db(rms(&l[12_000..])), db(rms(&r[12_000..])))
    };
    let plain = play(None);
    let volume = play(Some(Ev::Express(65, NoteExpressionType::Volume, 0.4)));
    assert!(volume.0 < plain.0 - 4.0, "{volume:?} {plain:?}");
    for harder in [Ev::Express(65, NoteExpressionType::Pressure, 1.0), Ev::Midi([0xa0, 65, 127]), Ev::Midi([0xd0, 127, 0])] {
        let loud = play(Some(harder));
        assert!(loud.0 > plain.0 + 3.0, "{loud:?} {plain:?}");
    }
    let right = play(Some(Ev::Express(65, NoteExpressionType::Pan, 1.0)));
    assert!(right.1 > right.0 + 20.0, "{right:?}");
}

#[test]
fn the_pedal_holds_notes() {
    let pedal = |down: bool| Ev::Midi([0xb0, 64, if down { 127 } else { 0 }]);
    let mut rig = Rig::with(&trumpet());
    let [l, _] = rig.run(48_000, &[(0, Ev::On(65, 0.8)), (4000, pedal(true)), (5000, Ev::Off(65)), (26_000, pedal(false))]);
    assert!(peak(&l[20_000..26_000]) > 0.05, "held by the pedal");
    assert!(peak(&l[44_000..]) < 1e-3, "and let go with it");
}

#[test]
fn choke_all_notes_off_and_all_sound_off_silence_it() {
    for stop in [Ev::Choke(65), Ev::Midi([0xb0, 123, 0]), Ev::Midi([0xb0, 120, 0])] {
        let mut rig = Rig::with(&trumpet());
        // Even against the pedal.
        let [l, _] = rig.run(36_000, &[(0, Ev::Midi([0xb0, 64, 127])), (0, Ev::On(65, 0.8)), (12_000, stop)]);
        assert!(peak(&l[6000..12_000]) > 0.05 && peak(&l[32_000..]) < 1e-3, "{}", peak(&l[32_000..]));
    }
}

// ---- parameters and state -----------------------------------------------------------------

#[test]
fn parameters_change_by_events_and_by_flush() {
    let (hand, volume) = (index("hand"), index("volume"));
    let mut rig = Rig::new();
    rig.run(BLOCK, &[(10, Ev::Param(hand, 0.5)), (20, Ev::Param(volume, -20.0))]);
    assert_eq!((rig.param(hand), rig.param(volume)), (0.5, -20.0));

    let mut instance = new_instance();
    let params = instance.plugin_handle().get_extension::<PluginParams>().unwrap();
    let mut events = EventBuffer::new();
    Ev::Param(hand, 0.25).push(&mut events, 0);
    let mut out = EventBuffer::new();
    let mut handle = instance.inactive_plugin_handle().unwrap();
    params.flush(&mut handle, &InputEvents::from_buffer(&events), &mut OutputEvents::from_buffer(&mut out));
    let plugin = instance.plugin_handle();
    assert_eq!(params.get_value(&plugin, id(hand)), Some(0.25));
    assert_eq!(out.len(), 0, "the plugin has nothing to say back");
}

#[test]
fn state_round_trips_between_instances_and_sounds_the_same() {
    let mut a = Rig::with(&trumpet().with("sax_on", 1.0).with("trumpet_fall", 7.0));
    a.run(BLOCK, &[(0, Ev::Param(index("hand"), 0.33)), (0, Ev::Param(index("articulation"), 3.0))]);
    let saved = a.save();
    let mut b = Rig::new();
    assert!(b.load(&saved));
    assert_eq!(b.param(index("hand")), f64::from(0.33f32));
    assert_eq!(b.save(), saved);
    a.reset();
    b.reset();
    let notes = [(0, Ev::On(60, 1.0)), (5000, Ev::On(67, 0.8)), (12_000, Ev::OffAll)];
    let (x, y) = (a.run(24_000, &notes), b.run(24_000, &notes));
    assert!(peak(&x[0]) > 0.05);
    let worst = x.iter().flatten().zip(y.iter().flatten()).fold(0.0f32, |m, (a, b)| m.max((a - b).abs()));
    assert!(worst < 1e-5, "the same sound: {worst}");
    assert!(Rig::new().run(24_000, &notes) != x, "unlike a fresh instance");
}

#[test]
fn damaged_and_foreign_states_are_refused_and_change_nothing() {
    let mut rig = Rig::with(&trumpet());
    let saved = rig.save();
    for bad in [&b"garbage"[..], b"", b"{\"format\":\"dsds.pads\"}", &saved[..saved.len() / 2]] {
        assert!(!rig.load(bad));
    }
    assert_eq!(rig.save(), saved);
}

#[test]
fn a_new_sound_has_the_host_read_the_values_again() {
    let mut rig = Rig::new();
    rig.instance.call_on_main_thread_callback();
    let (asked, before) = (callback_requests(&rig.instance), heard(&rig.instance));
    assert!(rig.load(trumpet().to_json().as_bytes()));
    assert!(callback_requests(&rig.instance) > asked);
    assert_eq!(heard(&rig.instance), before, "nothing is said before the host gives its main thread");
    rig.instance.call_on_main_thread_callback();
    assert_eq!(heard(&rig.instance), (before.0 + 1, before.1), "and opening a project does not change it");
    assert_eq!(rig.param(index("sax_on")), 0.0);
    rig.instance.call_on_main_thread_callback();
    assert_eq!(heard(&rig.instance), (before.0 + 1, before.1), "said once");
}

// ---- editor window ------------------------------------------------------------------------

#[test]
fn opens_and_closes_as_a_floating_window() {
    use clack_extensions::gui::{GuiApiType, GuiConfiguration, GuiSize, PluginGui};
    // Windows need a display; skip quietly on headless machines (CI).
    if !cfg!(target_os = "linux") || std::env::var_os("DISPLAY").is_none_or(|d| d.is_empty()) {
        return;
    }
    let floating = GuiConfiguration { api_type: GuiApiType::X11, is_floating: true };
    let mut instance = new_instance();
    let gui = instance.plugin_handle().get_extension::<PluginGui>().unwrap();
    for _ in 0..2 {
        let plugin = instance.plugin_handle();
        gui.create(&plugin, floating).unwrap();
        gui.set_scale(&plugin, 1.0).unwrap();
        assert_eq!(gui.get_size(&plugin), Some(GuiSize { width: horns::editor::WIDTH as u32, height: horns::editor::HEIGHT as u32 }));
        gui.show(&plugin).unwrap();
        for _ in 0..50 {
            instance.call_on_main_thread_callback();
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        gui.hide(&instance.plugin_handle()).unwrap();
        gui.destroy(&instance.plugin_handle());
    }
}
