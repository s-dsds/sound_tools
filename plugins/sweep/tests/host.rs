//! Drives the plugin through the CLAP API the way a host does, in-process.

use clack_extensions::audio_ports::{AudioPortFlags, AudioPortInfoBuffer, AudioPortType, PluginAudioPorts};
use clack_extensions::latency::PluginLatency;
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
use sweep::PLUGIN_ID;
use sweep_engine::params::{self, COUNT, TABLE};
use sweep_engine::{factory_patches, Patch};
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
    ELSEWHERE.call_once(|| std::env::set_var("XDG_DATA_HOME", std::env::temp_dir().join("sweep-host-tests-no-presets")));
    // Through the exported `clap_entry`, exactly what a host finds in the .clap file.
    // SAFETY: the descriptor is the plugin's own static entry point.
    unsafe { PluginEntry::load_from_raw(&sweep::clap_entry, c"/test/sweep.clap") }.unwrap()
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

/// A pure sine at one level, that stops with its key.
fn sine() -> Patch {
    let patch = Patch::init().pick("length", "32 beats").pick("tone_wave", "Sine").pick("key_up", "Stops");
    let set = [
        ("noise_level", 0.0), ("tone_level", 0.8), ("tone_voices", 1.0), ("tone_rise", 0.0), ("start_level", 0.0), ("push", 0.0),
        ("vel_level", 0.0), ("release", 5.0),
    ];
    set.iter().fold(patch, |patch, (key, value)| patch.with(key, *value))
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
    assert_eq!(d.id().unwrap().to_str().unwrap(), "com.dsds.sweep");
    assert_eq!(d.name().unwrap().to_str().unwrap(), "Sweep");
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
    let texts = [text(params::LENGTH, 9.0), text(params::VOLUME, -48.0), text(params::TAIL, 2.5)];
    assert_eq!(texts, ["16 beats", "-inf dB", "2.50 s"]);
    assert_eq!(params.text_to_value(&plugin, id(params::TUNE), c"-12 st"), Some(-12.0));
    assert_eq!(params.text_to_value(&plugin, id(params::DIRECTION), c"backwards"), Some(3.0));
    // Never the number of a place in the list.
    for text in [c"16 beats", c"16", c"4 bars"] {
        assert_eq!(params.text_to_value(&plugin, id(params::LENGTH), text), Some(9.0), "{text:?}");
    }
    assert_eq!(params.text_to_value(&plugin, id(params::LENGTH), c"5"), None);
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
fn midi_channels_keep_their_notes_apart() {
    let mut rig = Rig::with(&sine());
    let events = [(0, Ev::Midi([0x90, 60, 100])), (0, Ev::Midi([0x91, 60, 100])), (4000, Ev::Midi([0x81, 60, 0]))];
    let [l, _] = rig.run(12_000, &events);
    assert!(peak(&l[8000..]) > 0.05, "channel 1 goes on");
    let [l, _] = rig.run(12_000, &[(0, Ev::Midi([0x80, 60, 0]))]);
    assert!(peak(&l[8000..]) < 1e-3);
}

#[test]
fn the_end_of_an_earlier_note_does_not_end_a_later_one_on_the_same_key() {
    let mut rig = Rig::with(&sine());
    let [l, _] = rig.run(40_000, &[(0, Ev::OnId(60, 1)), (5000, Ev::OnId(60, 2)), (6000, Ev::OffId(60, 1)), (24_000, Ev::OffId(60, 2))]);
    assert!(peak(&l[18_000..24_000]) > 0.05, "the second note goes on");
    assert!(peak(&l[36_000..]) < 1e-3, "until its own end");
    let [l, _] = rig.run(24_000, &[(0, Ev::Midi([0x90, 60, 100])), (4000, Ev::OffId(60, 9))]);
    assert!(peak(&l[18_000..]) < 1e-3, "without ids any end will do");
}

#[test]
fn slides_vibrato_volume_and_pan_of_the_host_reach_the_note() {
    let mut rig = Rig::with(&sine());
    let [l, r] = rig.run(
        24_000,
        &[
            (0, Ev::On(60, 1.0)),
            (8000, Ev::Express(60, NoteExpressionType::Tuning, 7.0)),
            (16_000, Ev::Express(60, NoteExpressionType::Pan, 0.0)),
            (16_000, Ev::Express(60, NoteExpressionType::Volume, 0.5)),
        ],
    );
    assert!(semitones(C4, pitch(&l[1000..8000])).abs() < 0.02);
    assert!((semitones(C4, pitch(&l[8100..16_000])) - 7.0).abs() < 0.02, "{}", semitones(C4, pitch(&l[8100..16_000])));
    let half = peak(&l[17_000..]) / peak(&l[9000..15_000]);
    assert!((0.45..0.55).contains(&half), "half as loud: {half}");
    assert!(peak(&r[17_000..]) < 1e-3);
}

#[test]
fn a_choke_cuts_and_the_wheel_bends() {
    let mut rig = Rig::with(&sine().with("release", 400.0));
    let [l, _] = rig.run(24_000, &[(0, Ev::On(60, 1.0)), (0, Ev::Midi([0xe0, 127, 127])), (12_000, Ev::Choke(60))]);
    assert!((semitones(C4, pitch(&l[1000..11_000])) - 2.0).abs() < 0.02);
    assert!(peak(&l[14_000..]) < 1e-3);
}

#[test]
fn automation_is_heard_at_its_frame() {
    let mut rig = Rig::with(&sine());
    let [l, _] = rig.run(24_000, &[(0, Ev::On(60, 1.0)), (12_100, Ev::Param(params::VOLUME, -48.0))]);
    assert!(peak(&l[11_800..12_100]) > 0.05 && peak(&l[13_500..]) < 1e-3);
    assert_eq!(rig.param(params::VOLUME), -48.0);
}

#[test]
fn the_sound_does_not_depend_on_the_hosts_block_size() {
    let patch = factory_patches().into_iter().find(|p| p.name == "Rush Riser").unwrap().pick("length", "1 beat");
    let events = [
        (100, Ev::On(50, 0.9)),
        (3000, Ev::Midi([0xe0, 0, 100])),
        (4100, Ev::Param(params::NOISE_HIGH_TO, 2900.0)),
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
        let far = (0..2).flat_map(|c| whole[c].iter().zip(&other[c])).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max);
        assert!(far < 1e-6, "blocks of {block}: {far}");
    }
}

#[test]
fn a_mono_output_gets_both_sides_and_more_channels_are_silent() {
    let mut rig = Rig::with(&sine());
    let mut events = EventBuffer::new();
    Ev::On(60, 1.0).push(&mut events, 0);
    let out = rig.block(2048, 1, &events);
    assert!(peak(&out[0]) > 0.05);
    let out = rig.block(2048, 4, &EventBuffer::new());
    assert!(peak(&out[0]) > 0.05 && peak(&out[1]) > 0.05 && peak(&out[2]) == 0.0 && peak(&out[3]) == 0.0);
}

/// The first frame not before `beat` of a song that goes from one tempo to another over 16 beats, told in blocks as
/// a host tells it, and the sound of `patch` with a note at its beginning.
fn ramp(patch: &Patch, from: f64, to: f64, beat: f64, block: usize) -> (usize, Vec<f32>) {
    let mut rig = Rig::with(patch);
    let (mut now, mut bar, mut out) = (0.0, None, Vec::new());
    while now < beat + 2.0 {
        let tempo = from + (to - from) * (now / 16.0f64).min(1.0);
        rig.song = Some((tempo, now));
        let mut events = EventBuffer::new();
        if now == 0.0 {
            Ev::On(60, 1.0).push(&mut events, 0);
        }
        let step = tempo / 60.0 / SR;
        if bar.is_none() && now + block as f64 * step >= beat {
            bar = Some(out.len() + ((beat - now) / step).ceil() as usize);
        }
        out.extend(rig.block(block, 2, &events).swap_remove(0));
        now += block as f64 * step;
    }
    (bar.unwrap(), out)
}

#[test]
fn a_riser_ends_on_the_bar_of_the_host_also_through_a_change_of_tempo() {
    let riser = factory_patches().into_iter().find(|p| p.name == "Noise Riser").unwrap().pick("length", "16 beats");
    for (from, to) in [(145.0, 145.0), (174.0, 174.0), (145.0, 200.0), (160.0, 200.0), (200.0, 90.0)] {
        for block in [64, 441, 1024] {
            let (bar, sound) = ramp(&riser, from, to, 16.0, block);
            let last = sound.iter().rposition(|x| x.abs() > 1e-3).unwrap() + 1;
            let late = last as f64 - (bar + sweep_engine::Engine::LATENCY) as f64;
            println!("{from} to {to}, blocks of {block}: silent {:.2} ms after the bar", late * 1000.0 / SR);
            assert!((-48.0..=20.0).contains(&late), "{from} to {to}, blocks of {block}: {late} frames");
            assert!(peak(&sound[bar - 2400..bar]) > 0.2);
        }
    }
}

#[test]
fn it_says_how_late_it_is() {
    let mut instance = new_instance();
    let plugin = instance.plugin_handle();
    let late = plugin.get_extension::<PluginLatency>().unwrap().get(&plugin) as usize;
    assert_eq!(late, sweep_engine::Engine::LATENCY);
    let crack = Patch::init().pick("direction", "Hit").with("noise_level", 0.0).with("crack_level", 1.0);
    let mut rig = Rig::with(&crack);
    let [l, _] = rig.run(2000, &[(500, Ev::On(31, 1.0))]);
    let first = l.iter().position(|x| x.abs() > 0.02).unwrap();
    assert!((500 + late - 4..500 + late + 24).contains(&first), "{first}");
}

#[test]
fn a_reset_silences_everything() {
    let mut rig = Rig::with(&sine());
    rig.run(4800, &[(0, Ev::On(60, 1.0))]);
    rig.reset();
    assert_eq!(peak(&rig.run(4800, &[])[0]), 0.0);
}

// ---- state --------------------------------------------------------------------------------

#[test]
fn the_state_makes_the_round_trip() {
    let mut rig = Rig::new();
    rig.run(BLOCK, &[(0, Ev::Param(params::NOISE_HIGH_TO, 5555.5)), (1, Ev::Param(params::PULSE_RATE, 4.0))]);
    let saved = rig.save();
    let json: serde_json::Value = serde_json::from_slice(&saved).unwrap();
    assert_eq!((json["format"].as_str(), json["values"]["noise_high_to"].as_f64()), (Some("dsds.sweep"), Some(5555.5)));
    let mut other = Rig::with(&sine());
    let (asked, before) = (callback_requests(&other.instance), heard(&other.instance));
    assert!(other.load(&saved));
    assert_eq!((other.param(params::NOISE_HIGH_TO), other.param(params::PULSE_RATE)), (5555.5, 4.0));
    assert_eq!(other.save(), saved);
    assert!(callback_requests(&other.instance) > asked);
    other.instance.call_on_main_thread_callback();
    assert_eq!(heard(&other.instance).0, before.0 + 1, "the host reads the values again");
    for bad in [&b"not json"[..], br#"{"format":"dsds.growl","version":1}"#, br#"{"format":"dsds.sweep","version":77}"#] {
        assert!(!other.load(bad));
    }
    assert_eq!(other.save(), saved, "a refused state changes nothing");
}

#[test]
fn every_factory_sound_plays_through_the_host_in_stereo_and_under_full_scale() {
    let mut rig = Rig::new();
    for patch in factory_patches() {
        // A short way: every one is heard at its fullest.
        assert!(rig.load(patch.clone().pick("length", "1/4 beat").to_json().as_bytes()));
        rig.reset();
        // `run` itself checks for full scale.
        let [l, r] = rig.run(9600, &[(0, Ev::On(31, 1.0)), (7000, Ev::Off(31))]);
        assert!(peak(&l) > 0.01 && peak(&r) > 0.01, "{}", patch.name);
    }
}
