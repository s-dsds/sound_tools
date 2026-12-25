//! Drives the plugin through the CLAP API the way a host does, in-process.

use bass_engine::params::{table, FILTER, MASTER, PARAMS, SUB, VOICE};
use bass_engine::{Patch, Source};
use clack_extensions::audio_ports::{AudioPortFlags, AudioPortInfoBuffer, AudioPortType, PluginAudioPorts};
use clack_extensions::note_name::{HostNoteName, HostNoteNameImpl, NoteNameBuffer, PluginNoteName};
use clack_extensions::note_ports::{NoteDialect, NoteDialects, NotePortInfoBuffer, PluginNotePorts};
use clack_extensions::params::{
    HostParams, HostParamsImplMainThread, HostParamsImplShared, ParamClearFlags, ParamInfoBuffer, ParamInfoFlags, ParamRescanFlags,
    PluginParams,
};
use clack_extensions::state::{HostState, HostStateImpl, PluginState};
use clack_host::events::event_types::{
    MidiEvent, NoteChokeEvent, NoteExpressionEvent, NoteExpressionType, NoteOffEvent, NoteOnEvent, ParamValueEvent, TransportEvent,
};
use clack_host::prelude::*;
use growl::PLUGIN_ID;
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
    note_name_changes: AtomicUsize,
    value_rescans: AtomicUsize,
    dirty_marks: AtomicUsize,
}

impl MainThreadHandler<'_> for HostMain {}

impl HostNoteNameImpl for HostMain {
    fn changed(&self) {
        self.note_name_changes.fetch_add(1, Ordering::SeqCst);
    }
}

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
        builder.register::<HostNoteName>().register::<HostParams>().register::<HostState>();
    }
}

fn entry() -> PluginEntry {
    // Instances look for the user's presets as they start: send them to a folder that does not
    // exist, before the first one, so these tests never meet the real ones.
    static ELSEWHERE: std::sync::Once = std::sync::Once::new();
    ELSEWHERE.call_once(|| std::env::set_var("XDG_DATA_HOME", std::env::temp_dir().join("growl-host-tests-no-presets")));
    // Through the exported `clap_entry`, exactly what a host finds in the .clap file.
    // SAFETY: the descriptor is the plugin's own static entry point.
    unsafe { PluginEntry::load_from_raw(&growl::clap_entry, c"/test/growl.clap") }.unwrap()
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

/// What a host counted: (value rescans, note name changes, dirty marks).
fn heard(instance: &PluginInstance<TestHost>) -> (usize, usize, usize) {
    instance.access_handler(|h| {
        let n = |a: &AtomicUsize| a.load(Ordering::SeqCst);
        (n(&h.value_rescans), n(&h.note_name_changes), n(&h.dirty_marks))
    })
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

/// A transport block as a host fills it in: at `tempo`, and playing from `beat` if given.
fn transport_at(tempo: f64, beat: Option<f64>) -> TransportEvent {
    use clap_sys::events::{
        clap_event_header, clap_event_transport, CLAP_EVENT_TRANSPORT, CLAP_TRANSPORT_HAS_BEATS_TIMELINE, CLAP_TRANSPORT_HAS_TEMPO,
        CLAP_TRANSPORT_IS_PLAYING,
    };
    use clap_sys::fixedpoint::CLAP_BEATTIME_FACTOR;
    // SAFETY: the struct is plain numbers; all-zero is a valid value.
    let mut raw: clap_event_transport = unsafe { std::mem::zeroed() };
    raw.header = clap_event_header {
        size: std::mem::size_of::<clap_event_transport>() as u32,
        time: 0,
        space_id: 0,
        type_: CLAP_EVENT_TRANSPORT,
        flags: 0,
    };
    raw.flags = CLAP_TRANSPORT_HAS_TEMPO;
    raw.tempo = tempo;
    if let Some(beat) = beat {
        raw.flags |= CLAP_TRANSPORT_IS_PLAYING | CLAP_TRANSPORT_HAS_BEATS_TIMELINE;
        raw.song_pos_beats = (beat * CLAP_BEATTIME_FACTOR as f64).round() as i64;
    }
    TransportEvent::from_raw(&raw)
}

/// A plugin instance that is activated and processing.
struct Rig {
    instance: PluginInstance<TestHost>,
    processor: Option<StartedPluginAudioProcessor<TestHost>>,
    ports: AudioPorts,
    /// Tempo and song position of the next block, if the host plays; it moves on by itself.
    song: Option<(f64, f64)>,
}

impl Rig {
    fn new() -> Self {
        let mut instance = new_instance();
        let config = PluginAudioConfiguration { sample_rate: SR, min_frames_count: 1, max_frames_count: MAX_FRAMES as u32 };
        let processor = instance.activate(|_, _| (), config).unwrap().start_processing().unwrap();
        Self { instance, processor: Some(processor), ports: AudioPorts::with_capacity(2, 1), song: None }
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
        let transport = self.song.map(|(bpm, beat)| transport_at(bpm, Some(beat)));
        if let Some((bpm, beat)) = &mut self.song {
            *beat += n as f64 / SR * *bpm / 60.0;
        }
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
                transport.as_ref(),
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

/// Pitch of a sine by its rising zero crossings.
fn pitch(samples: &[f32]) -> f64 {
    let rising: Vec<f64> = samples
        .windows(2)
        .enumerate()
        .filter(|(_, w)| w[0] < 0.0 && w[1] >= 0.0)
        .map(|(i, w)| i as f64 + f64::from(w[0] / (w[0] - w[1])))
        .collect();
    assert!(rising.len() > 3, "no pitch: peak {}", peak(samples));
    SR * (rising.len() - 1) as f64 / (rising[rising.len() - 1] - rising[0])
}

fn semitones(from: f64, to: f64) -> f64 {
    12.0 * (to / from).log2()
}

/// A pure sine that starts and stops at once: just the sub, an octave up so the notes are as
/// written.
fn sine() -> Patch {
    Patch::named("Sine", "Test")
        .with("osc1_on", 0.0)
        .with("sub_octave", 0.0)
        .with("voice_velocity", 0.0)
        .with("master_clip", 0.0)
        .with("env1_release", 5.0)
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
    assert_eq!(d.id().unwrap().to_str().unwrap(), "com.dsds.growl");
    assert_eq!(d.name().unwrap().to_str().unwrap(), "Growl");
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
    assert_eq!(info.preferred_dialect, Some(NoteDialect::Midi));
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
        assert_eq!((info.id.get(), info.name), (p.id, p.name.as_bytes()));
        assert!(info.flags.contains(ParamInfoFlags::IS_AUTOMATABLE));
        assert_eq!(info.flags.contains(ParamInfoFlags::IS_STEPPED), p.spec.is_stepped(), "{}", p.key);
        assert!(!info.module.is_empty(), "{}", p.key);
        if p.key == "filter2_cutoff" {
            assert_eq!(info.module, b"Filter 2");
        }
        if p.key == "reverb_mix" {
            assert_eq!(info.module, b"Effects/Reverb");
        }
    }
    let text = |index: usize, value: f64| {
        let mut buffer = [0u8; 64];
        String::from_utf8_lossy(params.value_to_text(&plugin, id(index), value, &mut buffer).unwrap()).into_owned()
    };
    let (cutoff, volume, tune) = (FILTER.at(0, 2), MASTER.at(0, 0), VOICE.at(0, 3));
    assert_eq!((text(cutoff, 800.0), text(volume, -60.0), text(volume, -6.0)), ("800 Hz".into(), "-inf dB".into(), "-6.0 dB".into()));
    assert_eq!(text(tune, 7.0), "+7.0 st");
    assert_eq!(params.text_to_value(&plugin, id(tune), c"-12 st"), Some(-12.0));
}

fn note_names(instance: &mut PluginInstance<TestHost>) -> Vec<(u16, String)> {
    let plugin = instance.plugin_handle();
    let ext = plugin.get_extension::<PluginNoteName>().unwrap();
    (0..ext.count(&plugin) as u32)
        .map(|i| {
            let mut buffer = NoteNameBuffer::new();
            let name = ext.get(&plugin, i, &mut buffer).unwrap();
            (name.key.into_specific().unwrap(), String::from_utf8_lossy(name.name).into_owned())
        })
        .collect()
}

#[test]
fn the_rate_keys_have_names_while_they_are_on() {
    let keys = bass_engine::params::index_of("wobble_keys").unwrap();
    let mut rig = Rig::new();
    let names = note_names(&mut rig.instance);
    assert_eq!(names.len(), 12);
    assert_eq!((&names[0], &names[11]), (&(84, "Wobble 1/1".to_owned()), &(95, "Wobble 1/64".to_owned())));
    let (asked, before) = (callback_requests(&rig.instance), heard(&rig.instance));
    rig.run(BLOCK, &[(100, Ev::Param(keys, 0.0))]);
    assert!(callback_requests(&rig.instance) > asked, "automation asks for the main thread");
    rig.instance.call_on_main_thread_callback();
    assert_eq!(heard(&rig.instance).1, before.1 + 1);
    assert!(note_names(&mut rig.instance).is_empty());
    rig.instance.call_on_main_thread_callback();
    assert_eq!(heard(&rig.instance).1, before.1 + 1, "told once");
}

#[test]
fn rate_keys_make_no_sound_unless_they_are_off() {
    let mut rig = Rig::with(&sine());
    assert_eq!(peak(&rig.run(9600, &[(0, Ev::On(90, 1.0))])[0]), 0.0);
    let mut rig = Rig::with(&sine().with("wobble_keys", 0.0));
    assert!(peak(&rig.run(9600, &[(0, Ev::On(90, 1.0))])[0]) > 0.05);
}

// ---- playing ------------------------------------------------------------------------------

#[test]
fn a_note_sounds_at_its_pitch_until_it_is_let_go() {
    for (on, off) in [(Ev::On(60, 0.8), Ev::Off(60)), (Ev::Midi([0x93, 60, 100]), Ev::Midi([0x83, 60, 0])), (Ev::On(60, 0.8), Ev::OffAll)] {
        let mut rig = Rig::with(&sine());
        let [l, r] = rig.run(30_000, &[(1000, on), (20_000, off)]);
        assert_eq!(peak(&l[..1000]), 0.0, "nothing before the note");
        assert!(peak(&l[1000..1480]) > 0.05, "it starts at its frame");
        assert!(semitones(C4, pitch(&l[5000..20_000])).abs() < 0.02, "{}", pitch(&l[5000..20_000]));
        assert!(peak(&l[28_000..]) < 1e-3 && peak(&r[28_000..]) < 1e-3, "it ends: {}", peak(&l[28_000..]));
    }
}

#[test]
fn a_clap_note_without_velocity_is_a_note_and_a_midi_one_is_not() {
    // `sine` ignores velocity, so the quietest note is as loud as any.
    assert!(peak(&Rig::with(&sine()).run(9600, &[(0, Ev::On(60, 0.0))])[0]) > 0.05);
    let mut rig = Rig::with(&sine());
    let [l, _] = rig.run(24_000, &[(0, Ev::On(60, 1.0)), (4000, Ev::Midi([0x90, 60, 0]))]);
    assert!(peak(&l[18_000..]) < 1e-3);
}

#[test]
fn the_end_of_an_earlier_note_does_not_end_a_later_one_on_the_same_key() {
    let mut rig = Rig::with(&sine());
    let [l, _] = rig.run(40_000, &[(0, Ev::OnId(60, 1)), (5000, Ev::OnId(60, 2)), (6000, Ev::OffId(60, 1)), (24_000, Ev::OffId(60, 2))]);
    assert!(peak(&l[18_000..24_000]) > 0.05, "the second note goes on");
    assert!(peak(&l[36_000..]) < 1e-3, "until its own end");
    // Without ids any end will do.
    let [l, _] = rig.run(24_000, &[(0, Ev::OnId(60, 3)), (4000, Ev::Midi([0x80, 60, 0]))]);
    assert!(peak(&l[18_000..]) < 1e-3);
    let [l, _] = rig.run(24_000, &[(0, Ev::Midi([0x90, 60, 100])), (4000, Ev::OffId(60, 9))]);
    assert!(peak(&l[18_000..]) < 1e-3);
}

#[test]
fn the_factory_sound_plays_in_stereo_and_stays_under_full_scale() {
    let mut rig = Rig::new();
    let [l, r] = rig.run(24_000, &[(0, Ev::On(36, 1.0))]);
    assert!(peak(&l) > 0.05 && peak(&r) > 0.05);
}

#[test]
fn the_sound_does_not_depend_on_the_hosts_block_size() {
    let patch = sine().on(&["osc1", "filter1"]).route(Source::Lfo1, "filter1_cutoff", 0.5);
    let volume = MASTER.at(0, 0);
    let events = [
        (100, Ev::On(40, 0.9)),
        (3000, Ev::Midi([0xe0, 0, 100])),
        (5001, Ev::Param(volume, -12.0)),
        (7777, Ev::On(47, 0.7)),
        (9000, Ev::Off(47)),
    ];
    let play = |block| {
        let mut rig = Rig::with(&patch);
        rig.run_in(16_000, &events, block)
    };
    let reference = play(BLOCK);
    for block in [64, 333, MAX_FRAMES] {
        let out = play(block);
        let worst = reference.iter().flatten().zip(out.iter().flatten()).fold(0.0f32, |m, (a, b)| m.max((a - b).abs()));
        assert!(worst < 1e-5, "blocks of {block}: {worst}");
    }
}

#[test]
fn automation_is_heard_from_its_frame() {
    let mut rig = Rig::with(&sine());
    let events = [(0, Ev::On(60, 1.0)), (12_000, Ev::Param(MASTER.at(0, 0), -30.0))];
    let [l, _] = rig.run(24_000, &events);
    let (before, after) = (peak(&l[8000..12_000]), peak(&l[18_000..]));
    let db = 20.0 * (after / before).log10();
    assert!((db + 24.0).abs() < 0.5, "{db} dB");
    assert_eq!(rig.param(MASTER.at(0, 0)), -30.0);
    let jump = l[11_900..12_600].windows(2).fold(0.0f32, |m, w| m.max((w[1] - w[0]).abs()));
    assert!(jump < 0.06 * before, "without a click: {jump} of {before}");
}

#[test]
fn a_mono_output_gets_the_middle() {
    let patch = sine().on(&["osc1"]).with("osc1_pan", 0.8);
    let mut events = EventBuffer::new();
    Ev::On(45, 1.0).push(&mut events, 0);
    let stereo = Rig::with(&patch).block(MAX_FRAMES, 2, &events);
    let mono = Rig::with(&patch).block(MAX_FRAMES, 1, &events);
    assert!(peak(&mono[0]) > 0.01);
    for ((m, l), r) in mono[0].iter().zip(&stereo[0]).zip(&stereo[1]) {
        assert!((m - 0.5 * (l + r)).abs() < 1e-6);
    }
}

// ---- controllers --------------------------------------------------------------------------

#[test]
fn the_pitch_wheel_bends_by_the_bend_range() {
    let mut rig = Rig::with(&sine());
    rig.run(1000, &[(0, Ev::On(60, 1.0))]);
    let mut heard = |data| {
        let [l, _] = rig.run(16_000, &[(0, Ev::Midi(data))]);
        semitones(C4, pitch(&l[6000..]))
    };
    let (up, down, middle) = (heard([0xe0, 127, 127]), heard([0xe0, 0, 0]), heard([0xe0, 0, 64]));
    assert!((up - 2.0).abs() < 0.03 && (down + 2.0).abs() < 0.03 && middle.abs() < 0.03, "{up} {down} {middle}");
}

#[test]
fn wheel_and_pressure_move_what_the_matrix_says() {
    for (source, press, release) in [
        (Source::ModWheel, Ev::Midi([0xb0, 1, 127]), Ev::Midi([0xb0, 1, 0])),
        (Source::ModWheel, Ev::Midi([0xb0, 1, 127]), Ev::Midi([0xb0, 121, 0])),
        (Source::Pressure, Ev::Midi([0xd0, 127, 0]), Ev::Midi([0xd0, 0, 0])),
        (Source::Pressure, Ev::Midi([0xa0, 60, 127]), Ev::Midi([0xa0, 60, 0])),
        (Source::Pressure, Ev::Express(60, NoteExpressionType::Pressure, 1.0), Ev::Express(60, NoteExpressionType::Pressure, 0.0)),
    ] {
        let mut rig = Rig::with(&sine().route(source, "sub_level", -1.0));
        let [l, _] = rig.run(48_000, &[(0, Ev::On(60, 1.0)), (16_000, press), (32_000, release)]);
        let level = |at: usize| peak(&l[at..at + 4000]);
        assert!(level(10_000) > 0.05 && level(26_000) < 0.05 * level(10_000) && level(42_000) > 0.9 * level(10_000), "{source:?}");
    }
}

#[test]
fn the_pedal_holds_notes_but_not_rate_keys() {
    let pedal = |down: bool| Ev::Midi([0xb0, 64, if down { 127 } else { 0 }]);
    let mut rig = Rig::with(&sine());
    let events = [(0, Ev::On(60, 1.0)), (4000, pedal(true)), (5000, Ev::Off(60)), (24_000, pedal(false))];
    let [l, _] = rig.run(40_000, &events);
    assert!(peak(&l[18_000..22_000]) > 0.05, "held by the pedal");
    assert!(peak(&l[36_000..]) < 1e-3, "and let go with it");
    // A key still down stays when the pedal comes up.
    let [l, _] = rig.run(24_000, &[(0, pedal(true)), (0, Ev::On(60, 1.0)), (1000, pedal(false))]);
    assert!(peak(&l[20_000..]) > 0.05);
}

#[test]
fn choke_all_notes_off_and_all_sound_off_silence_it() {
    for stop in [Ev::Choke(60), Ev::Midi([0xb0, 123, 0]), Ev::Midi([0xb0, 120, 0])] {
        let mut rig = Rig::with(&sine());
        // Even against the pedal.
        let [l, _] = rig.run(30_000, &[(0, Ev::Midi([0xb0, 64, 127])), (0, Ev::On(60, 1.0)), (8000, stop)]);
        assert!(peak(&l[4000..8000]) > 0.05 && peak(&l[24_000..]) < 1e-3, "{}", peak(&l[24_000..]));
    }
}

#[test]
fn note_tuning_moves_the_newest_note_until_the_next_one() {
    let mut rig = Rig::with(&sine());
    let tune = |v| Ev::Express(60, NoteExpressionType::Tuning, v);
    let [l, _] = rig.run(16_000, &[(0, Ev::On(60, 1.0)), (0, tune(7.0))]);
    assert!((semitones(C4, pitch(&l[6000..])) - 7.0).abs() < 0.03);
    let [l, _] = rig.run(16_000, &[(0, Ev::Express(50, NoteExpressionType::Tuning, 3.0))]);
    assert!((semitones(C4, pitch(&l[6000..])) - 7.0).abs() < 0.03, "another key's tuning is not its business");
    let [l, _] = rig.run(16_000, &[(0, Ev::On(60, 1.0))]);
    assert!(semitones(C4, pitch(&l[6000..])).abs() < 0.03);
    assert_eq!(rig.param(VOICE.at(0, 3)), 0.0, "the knob stays");
}

#[test]
fn a_song_locked_wobble_follows_the_hosts_song() {
    let patch = sine().route(Source::Wobble, "sub_level", -1.0);
    let play = |bpm, beat| {
        let mut rig = Rig::with(&patch);
        rig.song = Some((bpm, beat));
        rig.run(24_000, &[(0, Ev::On(60, 1.0))])
    };
    let here = play(140.0, 1.0);
    assert!(here == play(140.0, 1.0), "the same place sounds the same");
    assert!(here != play(140.0, 1.3) && here != play(100.0, 1.0), "another place or tempo does not");
}

#[test]
fn tolerates_a_host_that_leaves_the_transport_header_blank() {
    let mut rig = Rig::with(&sine());
    let mut blank = transport_at(140.0, Some(0.0));
    // SAFETY: only the header is changed; the plugin must not rely on it.
    unsafe { blank.as_raw_mut() }.header.type_ = 0;
    unsafe { blank.as_raw_mut() }.header.size = 0;
    let mut events = EventBuffer::new();
    Ev::On(60, 1.0).push(&mut events, 0);
    let (mut l, mut r) = (vec![0.0f32; 2048], vec![0.0f32; 2048]);
    let mut outputs = rig.ports.with_output_buffers([AudioPortBuffer { latency: 0, channels: AudioPortBufferType::f32_output_only([&mut l[..], &mut r[..]]) }]);
    let processor = rig.processor.as_mut().unwrap();
    let mut out = EventBuffer::new();
    processor
        .process(&InputAudioBuffers::empty(), &mut outputs, &InputEvents::from_buffer(&events), &mut OutputEvents::from_buffer(&mut out), None, Some(&blank))
        .unwrap();
    assert!(peak(&l) > 0.05);
}

// ---- parameters and state -----------------------------------------------------------------

#[test]
fn parameters_change_by_events_and_by_flush() {
    let (level, cutoff) = (SUB.at(0, 3), FILTER.at(1, 2));
    let mut rig = Rig::new();
    rig.run(BLOCK, &[(10, Ev::Param(level, 0.5)), (20, Ev::Param(cutoff, 5000.0))]);
    assert_eq!((rig.param(level), rig.param(cutoff)), (0.5, 5000.0));

    let mut instance = new_instance();
    let params = instance.plugin_handle().get_extension::<PluginParams>().unwrap();
    let mut events = EventBuffer::new();
    Ev::Param(level, 0.25).push(&mut events, 0);
    let mut out = EventBuffer::new();
    let mut handle = instance.inactive_plugin_handle().unwrap();
    params.flush(&mut handle, &InputEvents::from_buffer(&events), &mut OutputEvents::from_buffer(&mut out));
    let plugin = instance.plugin_handle();
    assert_eq!(params.get_value(&plugin, id(level)), Some(0.25));
    assert_eq!(out.len(), 0, "the plugin has nothing to say back");
}

#[test]
fn state_round_trips_between_instances_and_sounds_the_same() {
    let mut a = Rig::with(&sine().on(&["osc1", "osc2"]).with("osc2_pos", 0.7).route(Source::Env2, "osc1_pos", 0.4));
    a.run(BLOCK, &[(0, Ev::Param(SUB.at(0, 3), 0.33)), (0, Ev::Param(FILTER.at(0, 2), 432.1))]);
    let saved = a.save();
    let mut b = Rig::new();
    assert!(b.load(&saved));
    assert_eq!(b.param(SUB.at(0, 3)), f64::from(0.33f32));
    assert_eq!(b.save(), saved);
    a.reset();
    b.reset();
    let notes = [(0, Ev::On(36, 1.0)), (5000, Ev::On(43, 0.8))];
    let (x, y) = (a.run(9600, &notes), b.run(9600, &notes));
    assert!(peak(&x[0]) > 0.05);
    let worst = x.iter().flatten().zip(y.iter().flatten()).fold(0.0f32, |m, (a, b)| m.max((a - b).abs()));
    assert!(worst < 1e-5, "the same sound: {worst}");
    assert!(Rig::new().run(9600, &notes) != x, "unlike a fresh instance");
}

#[test]
fn damaged_and_foreign_states_are_refused_and_change_nothing() {
    let mut rig = Rig::with(&sine());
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
    assert!(rig.load(sine().with("wobble_keys", 0.0).to_json().as_bytes()));
    assert!(callback_requests(&rig.instance) > asked);
    assert_eq!(heard(&rig.instance), before, "nothing is said before the host gives its main thread");
    rig.instance.call_on_main_thread_callback();
    assert_eq!(heard(&rig.instance), (before.0 + 1, before.1 + 1, before.2), "and opening a project does not change it");
    assert_eq!(rig.param(SUB.at(0, 2)), 0.0);
    rig.instance.call_on_main_thread_callback();
    assert_eq!(heard(&rig.instance), (before.0 + 1, before.1 + 1, before.2), "said once");
}

#[test]
fn a_new_sound_is_heard_by_a_note_already_held() {
    let mut rig = Rig::with(&sine());
    rig.run(8000, &[(0, Ev::On(60, 1.0))]);
    assert!(rig.load(sine().with("voice_tune", 12.0).to_json().as_bytes()));
    let [l, _] = rig.run(16_000, &[]);
    assert!((semitones(C4, pitch(&l[6000..])) - 12.0).abs() < 0.05);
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
        assert_eq!(gui.get_size(&plugin), Some(GuiSize { width: 1280, height: 800 }));
        gui.show(&plugin).unwrap();
        for _ in 0..50 {
            instance.call_on_main_thread_callback();
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        gui.hide(&instance.plugin_handle()).unwrap();
        gui.destroy(&instance.plugin_handle());
    }
}
