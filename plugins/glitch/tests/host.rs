//! Drives the plugin through the CLAP API the way a host does, in-process.

use clack_extensions::audio_ports::{AudioPortFlags, AudioPortInfoBuffer, AudioPortType, PluginAudioPorts};
use clack_extensions::note_name::{HostNoteName, HostNoteNameImpl, NoteNameBuffer, PluginNoteName};
use clack_extensions::note_ports::{NoteDialect, NoteDialects, NotePortInfoBuffer, PluginNotePorts};
use clack_extensions::params::{
    HostParams, HostParamsImplMainThread, HostParamsImplShared, ParamClearFlags, ParamInfoBuffer, ParamInfoFlags,
    ParamRescanFlags, PluginParams,
};
use clack_extensions::state::PluginState;
use clack_host::events::event_types::{MidiEvent, NoteOffEvent, NoteOnEvent, ParamValueEvent, TransportEvent};
use clack_host::prelude::*;
use clap_sys::audio_buffer::clap_audio_buffer;
use glitch::PLUGIN_ID;
use std::ffi::CString;
use std::sync::atomic::{AtomicUsize, Ordering};

const SR: f64 = 48_000.0;
const BLOCK: usize = 256;
/// Frames left out around each repeat boundary when comparing audio: the crossfades.
const EDGE: usize = 400;
/// The factory pads used here, by index, and the keys that play them by default (pads from C2).
const ROLL_16: usize = 1;
const CRUSH: usize = 14;
const PAD_KEYS: u8 = 36;

fn pad_key(pad: usize) -> u8 {
    PAD_KEYS + pad as u8
}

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
    unsafe { PluginEntry::load_from_raw(&glitch::clap_entry, c"/test/glitch.clap") }.unwrap()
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

/// Two channels of audio.
type Stereo = [Vec<f32>; 2];

/// Something that does not repeat by itself: two detuned, wobbling tones per channel.
fn music(frames: usize) -> Stereo {
    use std::f64::consts::TAU;
    let channel = |a: f64, b: f64| {
        (0..frames)
            .map(|n| {
                let t = n as f64 / SR;
                (0.3 * (TAU * a * t).sin() + 0.2 * (TAU * b * t + 0.7 * (TAU * 3.3 * t).sin()).sin()) as f32
            })
            .collect()
    };
    [channel(220.7, 1337.1), channel(331.9, 911.3)]
}

fn max_diff(a: &[f32], b: &[f32]) -> f32 {
    assert_eq!(a.len(), b.len());
    a.iter().zip(b).fold(0.0, |m, (x, y)| m.max((x - y).abs()))
}

fn key(k: u8) -> Pckn {
    Pckn::new(0u16, 0u16, u16::from(k), 0u32)
}

/// Frames in `beats` at `bpm`.
fn frames(beats: f64, bpm: f64) -> usize {
    (beats * 60.0 / bpm * SR).round() as usize
}

/// Something the host sends at a frame.
#[derive(Clone, Copy)]
enum Ev {
    On(u8),
    Off(u8),
    Midi([u8; 3]),
    /// Parameter id, plain value.
    Param(u32, f64),
}

impl Ev {
    fn push(self, buffer: &mut EventBuffer, time: u32) {
        match self {
            Ev::On(k) => buffer.push(&NoteOnEvent::new(time, key(k), 1.0)),
            Ev::Off(k) => buffer.push(&NoteOffEvent::new(time, key(k), 0.0)),
            Ev::Midi(data) => buffer.push(&MidiEvent::new(time, 0, data)),
            Ev::Param(id, value) => buffer.push(&ParamValueEvent::new(time, ClapId::new(id), Pckn::match_all(), value)),
        }
    }
}

/// A transport block as a host fills it in: at `tempo`, and playing from `beat` if given.
fn transport_at(tempo: f64, beat: Option<f64>) -> TransportEvent {
    use clap_sys::events::{
        clap_event_header, clap_event_transport, CLAP_EVENT_TRANSPORT, CLAP_TRANSPORT_HAS_BEATS_TIMELINE,
        CLAP_TRANSPORT_HAS_TEMPO, CLAP_TRANSPORT_IS_PLAYING,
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

/// A host at `tempo`, not rolling.
fn transport(tempo: f64) -> TransportEvent {
    transport_at(tempo, None)
}

/// How the host hands audio over.
#[derive(Clone, Copy, PartialEq)]
enum Buffers {
    /// Input and output in different memory.
    Separate,
    /// The output port writes over the input port's channels.
    InPlace,
    /// No input port data at all.
    NoInput,
}

/// What the host's transport says during a run.
#[derive(Clone, Copy)]
enum Song<'a> {
    /// The same report every block (or none).
    Fixed(Option<&'a TransportEvent>),
    /// Playing at a tempo from a song position, advancing block by block.
    Playing { tempo: f64, from: f64 },
}

/// A plugin instance that is activated and processing.
struct Rig {
    instance: PluginInstance<TestHost>,
    processor: Option<StartedPluginAudioProcessor<TestHost>>,
    input_ports: AudioPorts,
    output_ports: AudioPorts,
}

impl Rig {
    fn new() -> Self {
        let mut instance = new_instance();
        let config = PluginAudioConfiguration { sample_rate: SR, min_frames_count: 1, max_frames_count: BLOCK as u32 };
        let processor = instance.activate(|_, _| (), config).unwrap().start_processing().unwrap();
        Self {
            instance,
            processor: Some(processor),
            input_ports: AudioPorts::with_capacity(2, 1),
            output_ports: AudioPorts::with_capacity(2, 1),
        }
    }

    /// Plays `input` through the plugin in blocks, with `events` at their frames.
    fn run(&mut self, input: &Stereo, events: &[(usize, Ev)], transport: Option<&TransportEvent>) -> Stereo {
        self.run_with(input, events, Song::Fixed(transport), Buffers::Separate)
    }

    fn run_with(&mut self, input: &Stereo, events: &[(usize, Ev)], song: Song, how: Buffers) -> Stereo {
        let total = input[0].len();
        let mut out: Stereo = [Vec::with_capacity(total), Vec::with_capacity(total)];
        let mut start = 0;
        while start < total {
            let end = (start + BLOCK).min(total);
            let mut block_events = EventBuffer::new();
            for &(at, ev) in events.iter().filter(|(at, _)| (start..end).contains(at)) {
                ev.push(&mut block_events, (at - start) as u32);
            }
            let rolling;
            let transport = match song {
                Song::Fixed(t) => t,
                Song::Playing { tempo, from } => {
                    rolling = transport_at(tempo, Some(from + start as f64 / SR * tempo / 60.0));
                    Some(&rolling)
                }
            };
            let [l, r] = self.block([&input[0][start..end], &input[1][start..end]], &block_events, transport, how);
            out[0].extend(l);
            out[1].extend(r);
            start = end;
        }
        out
    }

    fn block(&mut self, input: [&[f32]; 2], events: &EventBuffer, transport: Option<&TransportEvent>, how: Buffers) -> Stereo {
        let n = input[0].len();
        let processor = self.processor.as_mut().unwrap();
        let mut out_events = EventBuffer::new();
        let mut in_copy = [input[0].to_vec(), input[1].to_vec()];
        // Garbage, so anything the plugin leaves unwritten shows.
        let mut out = [vec![9.0f32; n], vec![9.0f32; n]];
        let input_events = InputEvents::from_buffer(events);
        let mut output_events = OutputEvents::from_buffer(&mut out_events);
        match how {
            Buffers::Separate | Buffers::NoInput => {
                let inputs = if how == Buffers::NoInput {
                    InputAudioBuffers::empty()
                } else {
                    self.input_ports.with_input_buffers([AudioPortBuffer {
                        latency: 0,
                        channels: AudioPortBufferType::f32_input_only(in_copy.iter_mut().map(|b| InputChannel::variable(b.as_mut_slice()))),
                    }])
                };
                let mut outputs = self.output_ports.with_output_buffers([AudioPortBuffer {
                    latency: 0,
                    channels: AudioPortBufferType::f32_output_only(out.iter_mut().map(|b| b.as_mut_slice())),
                }]);
                processor.process(&inputs, &mut outputs, &input_events, &mut output_events, None, transport).unwrap();
            }
            Buffers::InPlace => {
                let mut channels = [in_copy[0].as_mut_ptr(), in_copy[1].as_mut_ptr()];
                let port = clap_audio_buffer {
                    data32: channels.as_mut_ptr(),
                    data64: std::ptr::null_mut(),
                    channel_count: 2,
                    latency: 0,
                    constant_mask: 0,
                };
                let raw_inputs = [port];
                let mut raw_outputs = [port];
                // SAFETY: both ports point at the same two live channels of `n` frames, which is
                // what a host does for an in-place pair; they outlive the call.
                let inputs = unsafe { InputAudioBuffers::from_raw_buffers(&raw_inputs, n as u32) };
                let mut outputs = unsafe { OutputAudioBuffers::from_raw_buffers(&mut raw_outputs, n as u32) };
                processor.process(&inputs, &mut outputs, &input_events, &mut output_events, None, transport).unwrap();
                out = in_copy;
            }
        }
        assert!(out.iter().flatten().all(|v| v.is_finite() && v.abs() <= 4.0), "bad output");
        out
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
}

impl Drop for Rig {
    fn drop(&mut self) {
        if let Some(processor) = self.processor.take() {
            self.instance.deactivate(processor.stop_processing());
        }
    }
}

/// Asserts that `out` repeats the `period` frames of `input` from `start` at least twice: the
/// first time as the input itself, then again.
fn assert_repeats(input: &Stereo, out: &Stereo, start: usize, period: usize) {
    for ch in 0..2 {
        let slice = &input[ch][start + EDGE..start + period - EDGE];
        let first = &out[ch][start + EDGE..start + period - EDGE];
        assert!(max_diff(first, slice) < 1e-3, "channel {ch}: the first pass is the input ({})", max_diff(first, slice));
        let second = &out[ch][start + period + EDGE..start + 2 * period - EDGE];
        assert!(max_diff(second, slice) < 1e-3, "channel {ch}: the second pass repeats it ({})", max_diff(second, slice));
        let passing = &input[ch][start + period + EDGE..start + 2 * period - EDGE];
        assert!(max_diff(second, passing) > 0.1, "channel {ch}: and is not the input passing through");
    }
}

/// Asserts that `out` is `input`, bit for bit, from frame `from` on.
fn assert_dry_from(input: &Stereo, out: &Stereo, from: usize, what: &str) {
    for ch in 0..2 {
        let bits = |x: &[f32]| x.iter().map(|v| v.to_bits()).collect::<Vec<_>>();
        assert!(bits(&out[ch][from..]) == bits(&input[ch][from..]), "{what}: channel {ch} is the input again");
    }
}

// ---- description --------------------------------------------------------------------------

#[test]
fn describes_itself_as_a_stereo_effect_played_from_keys() {
    let entry = entry();
    let factory = entry.get_plugin_factory().unwrap();
    let descriptors: Vec<_> = factory.plugin_descriptors().collect();
    assert_eq!(descriptors.len(), 1);
    let d = &descriptors[0];
    assert_eq!(d.id().unwrap().to_str().unwrap(), PLUGIN_ID);
    assert_eq!(d.id().unwrap().to_str().unwrap(), "com.dsds.glitch");
    assert_eq!(d.name().unwrap().to_str().unwrap(), "Glitch");
    assert_eq!(d.vendor().unwrap().to_str().unwrap(), "dsds");
    let features: Vec<&str> = d.features().map(|f| f.to_str().unwrap()).collect();
    assert_eq!(features, ["audio-effect", "glitch", "delay", "stereo"]);

    let mut instance = new_instance();
    let plugin = instance.plugin_handle();
    let ports = plugin.get_extension::<PluginAudioPorts>().unwrap();
    for is_input in [true, false] {
        assert_eq!(ports.count(&plugin, is_input), 1);
        let mut buffer = AudioPortInfoBuffer::new();
        let info = ports.get(&plugin, 0, is_input, &mut buffer).unwrap();
        assert_eq!(info.channel_count, 2);
        assert!(info.flags.contains(AudioPortFlags::IS_MAIN));
        assert_eq!(info.port_type, Some(AudioPortType::STEREO));
        assert_eq!(info.in_place_pair, Some(info.id), "input and output are an in-place pair");
    }
    let notes = plugin.get_extension::<PluginNotePorts>().unwrap();
    assert_eq!(notes.count(&plugin, true), 1);
    assert_eq!(notes.count(&plugin, false), 0);
    let mut buffer = NotePortInfoBuffer::new();
    let info = notes.get(&plugin, 0, true, &mut buffer).unwrap();
    assert_eq!(info.name, b"Keys");
    assert!(info.supported_dialects.contains(NoteDialects::CLAP | NoteDialects::MIDI));
    assert_eq!(info.preferred_dialect, Some(NoteDialect::Midi));
}

#[test]
fn exposes_parameters_with_text() {
    let mut instance = new_instance();
    let plugin = instance.plugin_handle();
    let params = plugin.get_extension::<PluginParams>().unwrap();
    assert_eq!(params.count(&plugin), 12);
    let mut names = Vec::new();
    for i in 0..params.count(&plugin) {
        let mut buffer = ParamInfoBuffer::new();
        let info = params.get_info(&plugin, i, &mut buffer).unwrap();
        assert_eq!(info.id.get(), i + 1, "ids are 1..=12 in order");
        assert!(info.min_value < info.max_value);
        assert!(info.flags.contains(ParamInfoFlags::IS_AUTOMATABLE));
        assert_eq!(params.get_value(&plugin, info.id), Some(info.default_value));
        let name = String::from_utf8_lossy(info.name).into_owned();
        let stepped = info.flags.contains(ParamInfoFlags::IS_STEPPED);
        let should_step = ["Chaos Rate", "Seed", "Play Pad", "Tempo Sync"].contains(&name.as_str());
        assert_eq!(stepped, should_step, "{name}");
        if stepped {
            // Every step reads as text and the text reads back as the same step.
            let mut v = info.min_value;
            while v <= info.max_value {
                let mut text = [0u8; 64];
                let shown = params.value_to_text(&plugin, info.id, v, &mut text).unwrap().to_vec();
                let shown = CString::new(shown).unwrap();
                assert_eq!(params.text_to_value(&plugin, info.id, &shown), Some(v), "{name}: {shown:?}");
                v += 1.0;
            }
        }
        names.push((name, info.min_value, info.max_value, info.default_value));
    }
    let want: [(&str, f64, f64, f64); 12] = [
        ("Mix", 0.0, 1.0, 1.0),
        ("Amount", 0.0, 1.0, 1.0),
        ("Level", -60.0, 6.0, 0.0),
        ("Chaos", 0.0, 1.0, 0.0),
        ("Chaos Rate", 0.0, 20.0, 12.0),
        ("Seed", 0.0, 99.0, 0.0),
        ("Play Pad", 0.0, 24.0, 0.0),
        ("Glide", 1.0, 2000.0, 80.0),
        ("Weight", 0.0, 1.0, 0.15),
        ("Smooth", 0.0, 1.0, 0.2),
        ("Tempo Sync", 0.0, 1.0, 1.0),
        ("Manual BPM", 40.0, 240.0, 120.0),
    ];
    for (got, want) in names.iter().zip(want) {
        assert_eq!((got.0.as_str(), got.1, got.2, got.3), want);
    }

    let text = |id: u32, value: f64| {
        let mut buffer = [0u8; 64];
        let shown = params.value_to_text(&plugin, ClapId::new(id), value, &mut buffer).unwrap();
        String::from_utf8_lossy(shown).into_owned()
    };
    assert_eq!(text(1, 0.5), "50 %");
    assert_eq!(text(3, -60.0), "-inf dB");
    assert_eq!(text(5, 12.0), "1/16");
    assert_eq!(text(6, 42.0), "42");
    assert_eq!(text(7, 0.0), "None");
    assert_eq!(text(7, 15.0), "15");
    assert_eq!(text(8, 80.0), "80 ms");
    assert_eq!(params.text_to_value(&plugin, ClapId::new(5), c"1/32t"), Some(16.0));
    assert_eq!(params.text_to_value(&plugin, ClapId::new(7), c"none"), Some(0.0));
    assert_eq!(params.text_to_value(&plugin, ClapId::new(6), c"150"), Some(99.0));
}

// ---- audio --------------------------------------------------------------------------------

#[test]
fn idle_output_is_the_input_bit_for_bit() {
    let input = music(frames(4.0, 120.0) + 37);
    for how in [Buffers::Separate, Buffers::InPlace] {
        let mut rig = Rig::new();
        let t = transport(120.0);
        let out = rig.run_with(&input, &[], Song::Fixed(Some(&t)), how);
        assert!(out == input, "untouched while no pad acts");
    }
    // Playing, with notes outside the pad keys.
    let mut rig = Rig::new();
    let events = [(100, Ev::On(PAD_KEYS - 1)), (200, Ev::On(PAD_KEYS + 24)), (5000, Ev::Off(PAD_KEYS - 1))];
    let out = rig.run_with(&input, &events, Song::Playing { tempo: 120.0, from: 3.0 }, Buffers::Separate);
    assert!(out == input, "keys outside the pads do nothing");
    // A host that connects no input hears silence, not garbage.
    let mut rig = Rig::new();
    let out = rig.run_with(&input, &[], Song::Fixed(None), Buffers::NoInput);
    assert!(out.iter().flatten().all(|v| *v == 0.0));
}

#[test]
fn a_roll_pad_repeats_the_first_slice_at_the_host_tempo() {
    for tempo in [120.0, 60.0] {
        let period = frames(0.25, tempo);
        let input = music(3 * period);
        let mut rig = Rig::new();
        let out = rig.run(&input, &[(0, Ev::On(pad_key(ROLL_16)))], Some(&transport(tempo)));
        assert_repeats(&input, &out, 0, period);
    }
    // Also in place.
    let period = frames(0.25, 120.0);
    let input = music(3 * period);
    let mut rig = Rig::new();
    let t = transport(120.0);
    let out = rig.run_with(&input, &[(0, Ev::On(pad_key(ROLL_16)))], Song::Fixed(Some(&t)), Buffers::InPlace);
    assert_repeats(&input, &out, 0, period);
}

#[test]
fn without_tempo_sync_the_manual_tempo_rules() {
    let period = frames(0.25, 240.0);
    let input = music(4 * period);
    let mut rig = Rig::new();
    let events = [(0, Ev::Param(11, 0.0)), (0, Ev::Param(12, 240.0)), (0, Ev::On(pad_key(ROLL_16)))];
    let out = rig.run(&input, &events, Some(&transport(120.0)));
    assert_repeats(&input, &out, 0, period);
}

#[test]
fn a_block_without_a_transport_goes_back_to_the_manual_tempo() {
    let period = frames(0.25, 240.0);
    let input = music(4 * period);
    let mut rig = Rig::new();
    rig.run(&music(BLOCK), &[(0, Ev::Param(12, 240.0))], Some(&transport(120.0)));
    let out = rig.run(&input, &[(0, Ev::On(pad_key(ROLL_16)))], None);
    assert_repeats(&input, &out, 0, period);
}

#[test]
fn the_crush_pad_rounds_the_sound_to_few_levels() {
    let input = music(frames(1.0, 120.0));
    let mut rig = Rig::new();
    let out = rig.run(&input, &[(0, Ev::On(pad_key(CRUSH)))], Some(&transport(120.0)));
    // Five bits: steps of 1/16. After the few ms it takes to engage, nothing else comes out.
    let settled = 1000;
    for ch in 0..2 {
        let mut levels: Vec<i32> = Vec::new();
        for (j, &v) in out[ch].iter().enumerate().skip(settled) {
            let steps = v * 16.0;
            assert!((steps - steps.round()).abs() < 1e-4, "channel {ch}, frame {j}: {v}");
            if !levels.contains(&(steps.round() as i32)) {
                levels.push(steps.round() as i32);
            }
        }
        assert!(levels.len() <= 17, "{levels:?}");
        assert!(max_diff(&out[ch][settled..], &input[ch][settled..]) > 0.01, "and it is not the input");
    }
}

#[test]
fn releasing_the_key_returns_to_the_input() {
    let period = frames(0.25, 120.0);
    let input = music(5 * period);
    let release = 2 * period + 1000;
    for pad in [ROLL_16, CRUSH] {
        let mut rig = Rig::new();
        let out = rig.run(&input, &[(0, Ev::On(pad_key(pad))), (release, Ev::Off(pad_key(pad)))], Some(&transport(120.0)));
        if pad == ROLL_16 {
            assert_repeats(&input, &out, 0, period);
        }
        // A few ms of fade, then the input again, exactly.
        assert_dry_from(&input, &out, release + frames(0.1, 120.0), "after the release");
    }
}

#[test]
fn a_note_inside_a_block_starts_at_its_frame() {
    let period = frames(0.25, 120.0);
    let at = 100;
    let input = music(3 * period + BLOCK);
    let mut rig = Rig::new();
    let out = rig.run(&input, &[(at, Ev::On(pad_key(ROLL_16)))], Some(&transport(120.0)));
    assert_repeats(&input, &out, at, period);
    assert!(out[0][..at] == input[0][..at], "nothing changes before the note");
}

#[test]
fn midi_notes_and_all_notes_off_work_too() {
    let period = frames(0.25, 120.0);
    let input = music(5 * period);
    let k = pad_key(ROLL_16);
    let off_at = 2 * period + 1000;
    let back = off_at + frames(0.1, 120.0);
    let cases: [(&str, Ev, Ev); 4] = [
        ("note off", Ev::Midi([0x90, k, 100]), Ev::Midi([0x80, k, 0])),
        ("note on with velocity 0", Ev::Midi([0x91, k, 100]), Ev::Midi([0x91, k, 0])),
        ("all notes off", Ev::Midi([0x90, k, 100]), Ev::Midi([0xB0, 123, 0])),
        ("all sound off", Ev::On(k), Ev::Midi([0xB3, 120, 0])),
    ];
    for (what, on, off) in cases {
        let mut rig = Rig::new();
        let out = rig.run(&input, &[(0, on), (off_at, off)], Some(&transport(120.0)));
        assert_repeats(&input, &out, 0, period);
        assert_dry_from(&input, &out, back, what);
    }
}

#[test]
fn the_play_pad_parameter_holds_a_pad() {
    let period = frames(0.25, 120.0);
    let input = music(5 * period);
    let release = 2 * period + 1000;
    let mut rig = Rig::new();
    let events = [(0, Ev::Param(7, ROLL_16 as f64 + 1.0)), (release, Ev::Param(7, 0.0))];
    let out = rig.run(&input, &events, Some(&transport(120.0)));
    assert_repeats(&input, &out, 0, period);
    assert_dry_from(&input, &out, release + frames(0.1, 120.0), "Play Pad back to None");
}

#[test]
fn chaos_follows_the_song_the_same_way_every_time_and_changes_with_the_seed() {
    let input = music(frames(8.0, 120.0));
    let render = |seed: f64, from: f64| {
        let mut rig = Rig::new();
        let events = [(0, Ev::Param(4, 0.6)), (0, Ev::Param(6, seed))];
        rig.run_with(&input, &events, Song::Playing { tempo: 120.0, from }, Buffers::Separate)
    };
    let a = render(0.0, 16.0);
    assert!(a != input, "Chaos played something");
    assert!(a == render(0.0, 16.0), "two instances, the same song: the same glitches");
    assert!(a != render(1.0, 16.0), "another seed plays differently");
    assert!(a != render(0.0, 48.0), "and another part of the song too");
    // Chaos off again: back to the input, once the echoes of the last firings have rung out
    // (Dub throw's take about a dozen beats here).
    let input = music(frames(32.0, 120.0));
    let mut rig = Rig::new();
    let events = [(0, Ev::Param(4, 0.6)), (frames(4.0, 120.0), Ev::Param(4, 0.0))];
    let out = rig.run_with(&input, &events, Song::Playing { tempo: 120.0, from: 16.0 }, Buffers::Separate);
    assert!(out[0][..frames(4.0, 120.0)] != input[0][..frames(4.0, 120.0)]);
    assert_dry_from(&input, &out, frames(24.0, 120.0), "Chaos at zero");
}

#[test]
fn parameters_change_by_events_and_by_flush() {
    let mut rig = Rig::new();
    rig.run(&music(BLOCK), &[(10, Ev::Param(6, 42.0)), (20, Ev::Param(5, 9.0))], None);
    assert_eq!(rig.param(6), 42.0);
    assert_eq!(rig.param(5), 9.0);

    // While the plugin is not processing the host flushes changes instead.
    let mut instance = new_instance();
    let params = instance.plugin_handle().get_extension::<PluginParams>().unwrap();
    let mut events = EventBuffer::new();
    Ev::Param(2, 0.5).push(&mut events, 0);
    let mut out = EventBuffer::new();
    let mut handle = instance.inactive_plugin_handle().unwrap();
    params.flush(&mut handle, &InputEvents::from_buffer(&events), &mut OutputEvents::from_buffer(&mut out));
    let plugin = instance.plugin_handle();
    assert_eq!(params.get_value(&plugin, ClapId::new(2)), Some(0.5));
    assert_eq!(out.len(), 0, "the plugin has nothing to say back");
}

// ---- state --------------------------------------------------------------------------------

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
fn state_round_trips_between_instances() {
    let mut a = Rig::new();
    a.run(&music(BLOCK), &[(0, Ev::Param(6, 42.0)), (0, Ev::Param(2, 0.25))], None);
    let mut state: serde_json::Value = serde_json::from_slice(&a.save()).unwrap();
    assert_eq!(state["format"], "dsds.glitch");
    assert_eq!(state["version"], 1);
    assert_eq!(state["doc"]["pads"].as_array().unwrap().len(), 24);
    assert_eq!(state["doc"]["pads"][CRUSH]["kind"], "crush");
    state["doc"]["pad_base"] = 48.into();
    state["doc"]["pads"][3]["name"] = "Rush hour".into();
    state["doc"]["pads"][3]["values"]["climb"] = (-2.5).into();
    state["doc"]["pads"][4]["chaos"] = false.into();
    state["doc"]["pads"][CRUSH] = serde_json::json!({ "name": "Wah", "kind": "filter", "values": { "mode": 1, "cutoff": 900 } });
    assert!(a.load(&serde_json::to_vec(&state).unwrap()));
    let saved = a.save();

    let mut b = Rig::new();
    assert_eq!(b.param(6), 0.0);
    assert!(b.load(&saved));
    assert_eq!(b.param(6), 42.0);
    assert_eq!(b.param(2), 0.25);
    assert_eq!(b.save(), saved);
    let loaded: serde_json::Value = serde_json::from_slice(&saved).unwrap();
    assert_eq!(loaded["doc"]["pads"][3]["values"]["climb"], -2.5);
    assert_eq!(loaded["doc"]["pads"][4]["chaos"], false);
    assert_eq!(loaded["doc"]["pads"][CRUSH]["values"]["cutoff"], 900.0);
    assert_eq!(loaded["doc"]["pads"][CRUSH]["values"]["resonance"], 0.5, "missing values take their defaults");
    let names = note_names(&mut b.instance);
    assert_eq!(names[0], (48, "Roll 1/8".to_owned()));
    assert_eq!(names[3], (51, "Rush hour".to_owned()));
    assert_eq!(names[CRUSH], (62, "Wah".to_owned()));

    // The loaded keys reach the audio: Roll 1/16 is on C#3 now, and C#2 does nothing.
    b.run(&music(BLOCK), &[(0, Ev::Param(2, 1.0))], None);
    let period = frames(0.25, 120.0);
    let input = music(3 * period);
    let out = b.run(&input, &[(0, Ev::On(48 + ROLL_16 as u8))], Some(&transport(120.0)));
    assert_repeats(&input, &out, 0, period);
    let mut c = Rig::new();
    assert!(c.load(&saved));
    let out = c.run(&input, &[(0, Ev::On(pad_key(ROLL_16)))], Some(&transport(120.0)));
    assert!(out == input);
}

#[test]
fn damaged_foreign_and_newer_states_are_refused() {
    let mut rig = Rig::new();
    rig.run(&music(BLOCK), &[(0, Ev::Param(6, 42.0))], None);
    let saved = rig.save();
    let mut state: serde_json::Value = serde_json::from_slice(&saved).unwrap();

    assert!(!rig.load(b"garbage"), "damaged");
    state["format"] = "dsds.repeater".into();
    assert!(!rig.load(&serde_json::to_vec(&state).unwrap()), "another plugin's");
    state["format"] = "dsds.glitch".into();
    state["version"] = 2.into();
    assert!(!rig.load(&serde_json::to_vec(&state).unwrap()), "from a newer version");
    assert_eq!(rig.save(), saved, "and the instance is untouched");

    // Unknown parameters are ignored and missing ones take their defaults.
    state["version"] = 1.into();
    state["params"] = serde_json::json!({ "chaos": 0.5, "from_the_future": 3.0 });
    assert!(rig.load(&serde_json::to_vec(&state).unwrap()));
    assert_eq!(rig.param(4), 0.5);
    assert_eq!(rig.param(6), 0.0);
}

#[test]
fn a_state_with_unknown_tricks_or_values_still_loads() {
    let mut rig = Rig::new();
    let mut state: serde_json::Value = serde_json::from_slice(&rig.save()).unwrap();
    state["doc"]["pads"][0] = serde_json::json!({ "name": "Granules", "kind": "granulator", "values": { "grains": 7 } });
    state["doc"]["pads"][ROLL_16]["values"]["warp"] = 3.into();
    state["doc"]["pads"][ROLL_16]["values"].as_object_mut().unwrap().remove("decay");
    assert!(rig.load(&serde_json::to_vec(&state).unwrap()));
    let names = note_names(&mut rig.instance);
    assert_eq!(names[0], (36, "Roll 1/8".to_owned()), "an unknown trick is the factory pad");
    let loaded: serde_json::Value = serde_json::from_slice(&rig.save()).unwrap();
    assert_eq!(loaded["doc"]["pads"][0]["kind"], "tape");
    assert!(loaded["doc"]["pads"][ROLL_16]["values"].get("warp").is_none(), "an unknown value is dropped");
    assert_eq!(loaded["doc"]["pads"][ROLL_16]["values"]["decay"], 0.0, "a missing one is the default");
    // And the pads play.
    let period = frames(0.25, 120.0);
    let input = music(3 * period);
    let out = rig.run(&input, &[(0, Ev::On(pad_key(ROLL_16)))], Some(&transport(120.0)));
    assert_repeats(&input, &out, 0, period);
}

#[test]
fn names_its_keys_and_tells_the_host_when_they_change() {
    let mut rig = Rig::new();
    let names = note_names(&mut rig.instance);
    assert_eq!(names.len(), 24, "one name per pad");
    assert_eq!(names[0], (36, "Roll 1/8".to_owned()));
    assert_eq!(names[ROLL_16], (37, "Roll 1/16".to_owned()));
    assert_eq!(names[CRUSH], (50, "Crush".to_owned()));
    assert_eq!(names[23], (59, "Dub throw".to_owned()));

    let mut state: serde_json::Value = serde_json::from_slice(&rig.save()).unwrap();
    state["doc"]["pads"][CRUSH]["name"] = "Bits".into();
    let (changes, callbacks) = (note_name_changes(&rig.instance), callback_requests(&rig.instance));
    assert!(rig.load(&serde_json::to_vec(&state).unwrap()));
    assert!(callback_requests(&rig.instance) > callbacks, "asks for the main thread");
    assert_eq!(note_name_changes(&rig.instance), changes, "and says nothing before it gets it");
    rig.instance.call_on_main_thread_callback();
    assert_eq!(note_name_changes(&rig.instance), changes + 1);
    assert_eq!(note_names(&mut rig.instance)[CRUSH], (50, "Bits".to_owned()));

    // Nothing changed: nothing is announced.
    assert!(rig.load(&serde_json::to_vec(&state).unwrap()));
    rig.instance.call_on_main_thread_callback();
    assert_eq!(note_name_changes(&rig.instance), changes + 1);
}

#[test]
fn tolerates_a_host_that_leaves_the_transport_header_blank() {
    // Seen in the wild: the transport pointer is set and its tempo is right, but the event
    // header was never filled in.
    let mut blank = transport(60.0);
    // SAFETY: only the header is changed; the plugin must not rely on it.
    unsafe { blank.as_raw_mut() }.header.type_ = 0;
    unsafe { blank.as_raw_mut() }.header.size = 0;
    let period = frames(0.25, 60.0);
    let input = music(3 * period);
    let mut rig = Rig::new();
    let out = rig.run(&input, &[(0, Ev::On(pad_key(ROLL_16)))], Some(&blank));
    assert_repeats(&input, &out, 0, period);
}

// ---- editor window ------------------------------------------------------------------------

mod gui {
    use super::*;
    use clack_extensions::gui::{GuiApiType, GuiConfiguration, GuiSize, PluginGui};
    use clack_host::events::spaces::CoreEventSpace;
    use std::sync::Mutex;
    use std::time::{Duration, Instant};
    use x11rb::connection::Connection;
    use x11rb::protocol::xproto::{
        AtomEnum, ButtonPressEvent, ConnectionExt, EventMask, ImageFormat, KeyButMask, MotionNotifyEvent, Window,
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

    #[test]
    fn opens_as_a_floating_window() {
        if !display_available() {
            return;
        }
        let _one = WINDOWS.lock().unwrap_or_else(|e| e.into_inner());
        let mut instance = new_instance();
        let plugin = instance.plugin_handle();
        let gui = plugin.get_extension::<PluginGui>().unwrap();
        assert!(gui.is_api_supported(&plugin, FLOATING));
        gui.create(&plugin, FLOATING).unwrap();
        gui.set_scale(&plugin, 1.0).unwrap();
        assert_eq!(gui.get_size(&plugin), Some(GuiSize { width: 980, height: 640 }));
        gui.show(&plugin).unwrap();
        pump(&mut instance, Duration::from_millis(400));
        let plugin = instance.plugin_handle();
        gui.hide(&plugin).unwrap();
        gui.destroy(&plugin);
        // And again: a host may open and close the editor many times.
        gui.create(&plugin, FLOATING).unwrap();
        gui.show(&plugin).unwrap();
        pump(&mut instance, Duration::from_millis(200));
        gui.destroy(&instance.plugin_handle());
    }

    /// Finds the deepest window titled `title`: the window manager's frame carries the title too.
    fn find_window(conn: &RustConnection, parent: Window, title: &[u8], depth: u32) -> Option<(u32, Window)> {
        let children = conn.query_tree(parent).ok()?.reply().ok()?.children;
        let deeper = children.into_iter().filter_map(|c| find_window(conn, c, title, depth + 1)).max_by_key(|m| m.0);
        deeper.or_else(|| {
            let name = conn.get_property(false, parent, AtomEnum::WM_NAME, AtomEnum::ANY, 0, 256).ok()?.reply().ok()?;
            (name.value == title).then_some((depth, parent))
        })
    }

    /// Sends pointer events to a window, as the X server would.
    struct Pointer {
        conn: RustConnection,
        root: Window,
        id: Window,
        /// Physical pixels per logical pixel.
        scale: f32,
    }

    impl Pointer {
        fn event(&self, response_type: u8, x: f32, y: f32, button: u8, held: bool) -> ButtonPressEvent {
            ButtonPressEvent {
                response_type,
                detail: button,
                sequence: 0,
                time: x11rb::CURRENT_TIME,
                root: self.root,
                event: self.id,
                child: x11rb::NONE,
                root_x: 0,
                root_y: 0,
                event_x: (x * self.scale) as i16,
                event_y: (y * self.scale) as i16,
                state: if held { KeyButMask::BUTTON1 } else { KeyButMask::default() },
                same_screen: true,
            }
        }

        fn send(&self, instance: &mut PluginInstance<TestHost>, event: impl Into<[u8; 32]>) {
            self.conn.send_event(false, self.id, EventMask::NO_EVENT, event).unwrap();
            self.conn.flush().unwrap();
            pump(instance, Duration::from_millis(40));
        }

        fn move_to(&self, instance: &mut PluginInstance<TestHost>, x: f32, y: f32, held: bool) {
            let e = self.event(MOTION_NOTIFY_EVENT, x, y, 0, held);
            let motion = MotionNotifyEvent {
                response_type: e.response_type,
                detail: x11rb::protocol::xproto::Motion::NORMAL,
                sequence: 0,
                time: e.time,
                root: e.root,
                event: e.event,
                child: e.child,
                root_x: 0,
                root_y: 0,
                event_x: e.event_x,
                event_y: e.event_y,
                state: e.state,
                same_screen: true,
            };
            self.send(instance, motion);
        }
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
    fn knob_edits_reach_the_host_as_gestures() {
        if !display_available() {
            return;
        }
        let _one = WINDOWS.lock().unwrap_or_else(|e| e.into_inner());
        let title = "Glitch host test: gestures";
        let mut instance = new_instance();
        let plugin = instance.plugin_handle();
        let gui = plugin.get_extension::<PluginGui>().unwrap();
        gui.create(&plugin, FLOATING).unwrap();
        gui.set_scale(&plugin, 1.0).unwrap();
        gui.suggest_title(&plugin, &CString::new(title).unwrap());
        gui.show(&plugin).unwrap();

        let (conn, screen) = x11rb::connect(None).unwrap();
        let root = conn.setup().roots[screen].root;
        // Wait until the window manager has finished re-parenting the window.
        let (mut id, mut stable) = (None, 0);
        for _ in 0..300 {
            let found = find_window(&conn, root, title.as_bytes(), 0);
            stable = if found.is_some() && found == id { stable + 1 } else { 0 };
            id = found;
            if stable >= 10 {
                break;
            }
            pump(&mut instance, Duration::from_millis(10));
        }
        let id = id.expect("the editor window should appear").1;
        let geometry = conn.get_geometry(id).unwrap().reply().unwrap();
        if !wait_until_drawn(&mut instance, &conn, id, geometry.width, geometry.height) {
            // Seen with a screen that never presents (a closed laptop lid): the window exists
            // but never draws, so it never looks at the pointer either.
            eprintln!("skipped: the editor window never drew on this display");
            gui.destroy(&instance.plugin_handle());
            return;
        }
        let pointer = Pointer { conn, root, id, scale: f32::from(geometry.width) / glitch::editor::WIDTH };

        // Drag Amount down by 40 px. A real pointer passing over the window can spoil a synthetic
        // drag; try again a few times before giving up.
        let knob = glitch::editor::knob_rect(glitch::params::AMOUNT).unwrap();
        let c = knob.center();
        let flushes = |instance: &PluginInstance<TestHost>| instance.access_shared_handler(|h| h.flush_requests.load(Ordering::SeqCst));
        for _ in 0..3 {
            pump(&mut instance, Duration::from_millis(100));
            pointer.move_to(&mut instance, c.x, c.y, false);
            let event = pointer.event(BUTTON_PRESS_EVENT, c.x, c.y, 1, false);
            pointer.send(&mut instance, event);
            for step in 1..=4 {
                pointer.move_to(&mut instance, c.x, c.y + 10.0 * step as f32, true);
            }
            let event = pointer.event(BUTTON_RELEASE_EVENT, c.x, c.y + 40.0, 1, true);
            pointer.send(&mut instance, event);
            if flushes(&instance) > 0 {
                break;
            }
        }
        assert!(flushes(&instance) > 0, "asks the host to flush");
        let params = instance.plugin_handle().get_extension::<PluginParams>().unwrap();
        let mut out = EventBuffer::new();
        let mut handle = instance.inactive_plugin_handle().unwrap();
        params.flush(&mut handle, &InputEvents::empty(), &mut OutputEvents::from_buffer(&mut out));

        let amount = ClapId::new(2);
        let mut seen = Vec::new();
        for event in &out {
            match event.as_core_event() {
                Some(CoreEventSpace::ParamGestureBegin(e)) if e.param_id() == Some(amount) => seen.push("begin"),
                Some(CoreEventSpace::ParamValue(e)) if e.param_id() == Some(amount) => {
                    if seen.last() != Some(&"value") {
                        seen.push("value");
                    }
                }
                Some(CoreEventSpace::ParamGestureEnd(e)) if e.param_id() == Some(amount) => seen.push("end"),
                _ => {}
            }
        }
        assert!(!seen.is_empty() && seen.chunks(3).all(|g| g == ["begin", "value", "end"]), "{seen:?}");
        let plugin = instance.plugin_handle();
        let value = params.get_value(&plugin, amount).unwrap();
        assert!(value < 0.95, "Amount went down, to {value}");
        gui.destroy(&plugin);
    }
}
