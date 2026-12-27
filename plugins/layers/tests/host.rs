//! Drives the plugin through the CLAP API the way a host does, in-process.

use clack_extensions::audio_ports::{AudioPortFlags, AudioPortInfoBuffer, PluginAudioPorts};
use clack_extensions::note_name::{NoteNameBuffer, PluginNoteName};
use clack_extensions::note_ports::{NoteDialects, NotePortInfoBuffer, PluginNotePorts};
use clack_extensions::params::{ParamInfoBuffer, ParamInfoFlags, PluginParams};
use clack_extensions::state::PluginState;
use clack_host::events::event_types::{
    MidiEvent, NoteChokeEvent, NoteExpressionEvent, NoteExpressionType, NoteOffEvent, NoteOnEvent, ParamValueEvent,
};
use clack_host::events::Match;
use clack_host::prelude::*;
use layers::{OUTPUT_NAMES, PLUGIN_ID};
use layers_engine::{presets, Instrument, Layer, Loop, State, Wave};
use std::ffi::CString;
use std::time::{Duration, Instant};

const SR: f64 = 48_000.0;
/// Largest block the test host ever passes.
const MAX_FRAMES: usize = 4096;

struct HostShared;

impl SharedHandler<'_> for HostShared {
    fn request_restart(&self) {}
    fn request_process(&self) {}
    fn request_callback(&self) {}
}

struct TestHost;

impl HostHandlers for TestHost {
    type Shared<'a> = HostShared;
    type MainThread<'a> = ();
    type AudioProcessor<'a> = ();
}

fn new_instance() -> PluginInstance<TestHost> {
    // Through the exported `clap_entry`, exactly what a host finds in the .clap file.
    // SAFETY: the descriptor is the plugin's own static entry point.
    let entry = unsafe { PluginEntry::load_from_raw(&layers::clap_entry, c"/test/layers.clap") }.unwrap();
    let info = HostInfo::new("test host", "dsds", "", "0").unwrap();
    let id = CString::new(PLUGIN_ID).unwrap();
    PluginInstance::<TestHost>::new(|_| HostShared, |_| (), &entry, &id, &info).unwrap()
}

/// Something the host sends at a frame.
#[derive(Clone, Copy)]
enum Ev {
    /// Key, note id, velocity (0..=1).
    On(u8, u32, f64),
    Off(u8, u32),
    Choke(u8),
    Express(u32, NoteExpressionType, f64),
    Midi([u8; 3]),
    /// Parameter id, plain value.
    Param(u32, f64),
}

impl Ev {
    fn push(self, buffer: &mut EventBuffer, time: u32) {
        let note = |key: u8, id: u32| Pckn::new(0u16, 0u16, u16::from(key), id);
        match self {
            Ev::On(k, id, v) => buffer.push(&NoteOnEvent::new(time, note(k, id), v)),
            Ev::Off(k, id) => buffer.push(&NoteOffEvent::new(time, note(k, id), 0.0)),
            Ev::Choke(k) => buffer.push(&NoteChokeEvent::new(time, Pckn::new(0u16, 0u16, u16::from(k), Match::All))),
            Ev::Express(id, kind, v) => {
                buffer.push(&NoteExpressionEvent::new(time, Pckn::new(Match::All, Match::All, Match::All, id), kind, v));
            }
            Ev::Midi(data) => buffer.push(&MidiEvent::new(time, 0, data)),
            Ev::Param(id, value) => buffer.push(&ParamValueEvent::new(time, ClapId::new(id), Pckn::match_all(), value)),
        }
    }
}

/// A plugin instance that is activated and processing.
struct Rig {
    instance: PluginInstance<TestHost>,
    processor: Option<StartedPluginAudioProcessor<TestHost>>,
    ports: AudioPorts,
}

impl Rig {
    fn new(state: &State) -> Self {
        let mut instance = new_instance();
        let config = PluginAudioConfiguration { sample_rate: SR, min_frames_count: 1, max_frames_count: MAX_FRAMES as u32 };
        let processor = instance.activate(|_, _| (), config).unwrap().start_processing().unwrap();
        let mut rig = Self { instance, processor: Some(processor), ports: AudioPorts::with_capacity(64, 20) };
        assert!(rig.load(&state.to_json()));
        rig
    }

    /// Plays `frames` frames in host blocks of `block` into stereo ports: `out[port][channel]`.
    fn run(&mut self, frames: usize, events: &[(usize, Ev)], block: usize, ports: usize) -> Vec<Vec<Vec<f32>>> {
        let mut out = vec![vec![Vec::<f32>::with_capacity(frames); 2]; ports];
        let mut start = 0;
        while start < frames {
            let n = block.min(frames - start);
            let mut buffer = EventBuffer::new();
            for &(at, ev) in events.iter().filter(|(at, _)| (start..start + n).contains(at)) {
                ev.push(&mut buffer, (at - start) as u32);
            }
            // Garbage, so anything the plugin leaves unwritten shows.
            let mut audio = vec![vec![vec![9.0f32; n]; 2]; ports];
            let mut outputs = self.ports.with_output_buffers(audio.iter_mut().map(|port| AudioPortBuffer {
                latency: 0,
                channels: AudioPortBufferType::f32_output_only(port.iter_mut().map(|c| c.as_mut_slice())),
            }));
            let events = InputEvents::from_buffer(&buffer);
            let processor = self.processor.as_mut().unwrap();
            processor.process(&InputAudioBuffers::empty(), &mut outputs, &events, &mut OutputEvents::void(), None, None).unwrap();
            for (out, port) in out.iter_mut().zip(&audio) {
                out.iter_mut().zip(port).for_each(|(o, c)| o.extend(c));
            }
            start += n;
        }
        assert!(out.iter().flatten().flatten().all(|v| v.is_finite() && v.abs() <= 4.0), "bad output");
        out
    }

    fn left(&mut self, frames: usize, events: &[(usize, Ev)]) -> Vec<f32> {
        self.run(frames, events, 256, 8).swap_remove(0).swap_remove(0)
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
}

impl Drop for Rig {
    fn drop(&mut self) {
        if let Some(processor) = self.processor.take() {
            self.instance.deactivate(processor.stop_processing());
        }
    }
}

fn peak(x: &[f32]) -> f32 {
    x.iter().fold(0.0, |m, v| m.max(v.abs()))
}

/// The pitch of a steady sound, from its upward crossings of zero.
fn hz(x: &[f32]) -> f64 {
    let up: Vec<f64> =
        (1..x.len()).filter(|&i| x[i - 1] < 0.0 && x[i] >= 0.0).map(|i| i as f64 - f64::from(x[i] / (x[i] - x[i - 1]))).collect();
    (up.len() - 1) as f64 / (up[up.len() - 1] - up[0]) * SR
}

fn sine() -> State {
    State::new(Instrument::of(Layer::wave(Wave::Sine)))
}

#[test]
fn it_declares_eight_stereo_outputs_and_a_note_input() {
    let mut instance = new_instance();
    let mut plugin = instance.plugin_handle();
    let ports = plugin.get_extension::<PluginAudioPorts>().unwrap();
    assert_eq!((ports.count(&mut plugin, true), ports.count(&mut plugin, false)), (0, 8));
    for (i, name) in OUTPUT_NAMES.iter().enumerate() {
        let mut buffer = AudioPortInfoBuffer::new();
        let info = ports.get(&mut plugin, i as u32, false, &mut buffer).unwrap();
        assert_eq!((info.name, info.channel_count), (name.as_bytes(), 2));
        assert_eq!(info.flags.contains(AudioPortFlags::IS_MAIN), i == 0);
    }
    let notes = plugin.get_extension::<PluginNotePorts>().unwrap();
    assert_eq!((notes.count(&mut plugin, true), notes.count(&mut plugin, false)), (1, 0));
    let mut buffer = NotePortInfoBuffer::new();
    let info = notes.get(&mut plugin, 0, true, &mut buffer).unwrap();
    assert!(info.supported_dialects.contains(NoteDialects::CLAP | NoteDialects::MIDI));
}

#[test]
fn a_host_finds_the_effect_parameters_by_name() {
    let mut instance = new_instance();
    let mut plugin = instance.plugin_handle();
    let params = plugin.get_extension::<PluginParams>().unwrap();
    let count = params.count(&mut plugin);
    assert_eq!(count as usize, layers_engine::params::COUNT);
    let mut found = Vec::new();
    for i in 0..count {
        let mut buffer = ParamInfoBuffer::new();
        let info = params.get_info(&mut plugin, i, &mut buffer).unwrap();
        assert!(info.flags.contains(ParamInfoFlags::IS_AUTOMATABLE));
        let name = String::from_utf8(info.name.to_vec()).unwrap();
        if ["Offset", "Reverse", "Stretch"].contains(&name.as_str()) {
            found.push((name, info.id.get(), info.min_value, info.max_value, params.get_value(&mut plugin, info.id).unwrap()));
        }
    }
    let want = [("Offset", 5, 0.0, 1.0, 0.0), ("Reverse", 6, 0.0, 1.0, 0.0), ("Stretch", 7, 0.25, 4.0, 1.0)];
    assert_eq!(found, want.map(|(n, id, lo, hi, v)| (n.to_owned(), id, lo, hi, v)));
}

#[test]
fn every_preset_plays_through_the_host() {
    for preset in presets::presets() {
        let out = Rig::new(&preset.state).left(9600, &[(100, Ev::On(36, 1, 1.0))]);
        assert_eq!(peak(&out[..100]), 0.0, "{}: not before the note", preset.name);
        assert!(peak(&out) > 0.1, "{}", preset.name);
    }
}

#[test]
fn notes_expressions_and_midi_act_at_their_frames() {
    let play = |events: &[(usize, Ev)]| Rig::new(&sine()).left(24_000, events);
    let plain = play(&[(0, Ev::On(60, 1, 1.0))]);
    assert!((hz(&plain[1000..]) - 261.63).abs() < 0.3);
    let first_change = |events: &[(usize, Ev)]| {
        let out = play(events);
        (0..24_000).find(|&i| (out[i] - plain[i]).abs() > 1e-6).unwrap_or(24_000)
    };
    let with = |at: usize, ev: Ev| first_change(&[(0, Ev::On(60, 1, 1.0)), (at, ev)]);
    for (what, ev) in [
        ("note off", Ev::Off(60, 1)),
        ("choke", Ev::Choke(60)),
        ("volume", Ev::Express(1, NoteExpressionType::Volume, 0.3)),
        ("pan", Ev::Express(1, NoteExpressionType::Pan, 1.0)),
        ("tuning", Ev::Express(1, NoteExpressionType::Tuning, 5.0)),
        ("bend", Ev::Midi([0xe0, 0, 0])),
        ("all sound off", Ev::Midi([0xb0, 120, 0])),
        ("a parameter", Ev::Param(1, -20.0)),
    ] {
        let at = with(5003, ev);
        assert!((5003..5010).contains(&at), "{what}: {at}");
    }
    assert_eq!(with(5003, Ev::Express(2, NoteExpressionType::Volume, 0.3)), 24_000, "another note's id");
    let midi = play(&[(0, Ev::Midi([0x90, 60, 127])), (9000, Ev::Midi([0x80, 60, 0]))]);
    assert!(midi[..9000] == plain[..9000] && peak(&midi[12_000..]) == 0.0);
}

#[test]
fn an_offset_sent_just_before_a_note_is_that_notes() {
    let mut layer = Layer::wave(Wave::Kick);
    layer.root = 60;
    let state = State::new(Instrument::of(layer));
    let whole = Rig::new(&state).left(4800, &[(0, Ev::On(60, 1, 1.0))]);
    let late = Rig::new(&state).left(4800, &[(700, Ev::Param(5, 0.5)), (700, Ev::On(60, 1, 1.0))]);
    assert!(peak(&late[700..]) > 0.0 && peak(&late[700..]) < 0.5 * peak(&whole), "it starts in the quiet half: {}", peak(&late));
    let reverse = Rig::new(&state).left(4800, &[(0, Ev::Param(6, 1.0)), (0, Ev::On(60, 1, 1.0))]);
    assert!(peak(&reverse[..2400]) < 0.5 * peak(&whole[..2400]), "from the end");
}

#[test]
fn a_layers_output_goes_to_its_port_or_to_the_main_one_if_there_is_none() {
    let layers = [0u8, 3, 7].map(|output| Layer { output, keys: [60 + output, 60 + output], ..Layer::wave(Wave::Sine) });
    let state = State::new(Instrument { layers: layers.to_vec(), ..Instrument::default() });
    let play = |ports: usize| Rig::new(&state).run(4800, &[(0, Ev::On(63, 1, 1.0))], 512, ports);
    let all = play(8);
    let heard: Vec<bool> = all.iter().map(|port| peak(&port[0]) > 0.3 && peak(&port[1]) > 0.3).collect();
    assert_eq!(heard, [false, false, false, true, false, false, false, false]);
    assert!(all.iter().zip(&heard).all(|(port, h)| *h || peak(&port[0]) == 0.0));
    let main = play(1);
    assert_eq!(main[0], all[3]);
    let more = play(10);
    assert!(peak(&more[9][0]) == 0.0 && more[..8] == all[..], "ports it does not know are silent");
}

#[test]
fn the_hosts_block_size_makes_no_difference() {
    let events = [
        (3, Ev::On(36, 1, 1.0)),
        (1000, Ev::Param(9, 400.0)),
        (1777, Ev::On(43, 2, 0.6)),
        (2600, Ev::Express(2, NoteExpressionType::Tuning, 3.3)),
        (4001, Ev::Off(36, 1)),
        (5000, Ev::Param(4, 6.0)),
        (6000, Ev::Off(43, 2)),
    ];
    for name in ["Hard Kick", "Squelch", "Machine Drone"] {
        let state = presets::named(name).unwrap().state;
        let whole = Rig::new(&state).run(9000, &events, 4096, 8);
        for block in [1, 61, 512] {
            assert!(Rig::new(&state).run(9000, &events, block, 8) == whole, "{name} in blocks of {block}");
        }
    }
}

#[test]
fn a_state_with_a_file_comes_back_and_plays_its_slices() {
    let path = std::env::temp_dir().join(format!("layers-host-{}.raw", std::process::id()));
    // Four slices of a square wave of growing level, as bytes.
    let bytes: Vec<u8> = (0..8000i32).map(|i| ((i / 2000 + 1) * 25 * if i / 20 % 2 == 0 { 1 } else { -1 }) as i8 as u8).collect();
    std::fs::write(&path, bytes).unwrap();
    let state = State::new(Instrument::sliced(&path, &[0, 2000, 4000, 6000], 36)).with("new_note_scope", 1.0).with("cutoff", 555.0);
    let mut rig = Rig::new(&state);
    let end = Instant::now() + Duration::from_secs(20);
    while peak(&rig.left(1024, &[(0, Ev::On(36, 1, 1.0))])) == 0.0 {
        assert!(Instant::now() < end, "the file never loaded");
        std::thread::sleep(Duration::from_millis(5));
    }
    let loud = |rig: &mut Rig, key: u8| {
        let out = rig.left(9600, &[(4800, Ev::On(key, 2, 1.0))]);
        out[5200..7000].iter().map(|v| v.abs()).sum::<f32>() / 1800.0
    };
    let first = loud(&mut rig, 36);
    for slice in 1..4u8 {
        let got = loud(&mut rig, 36 + slice) / first;
        assert!((got - f32::from(slice + 1)).abs() < 0.1 * f32::from(slice + 1), "slice {slice}: {got}");
    }
    let saved = rig.save();
    let back = State::from_json(&saved).unwrap();
    assert_eq!((back.instrument, back.params["cutoff"]), (state.instrument.clone(), 555.0));
    let mut other = Rig::new(&State::default());
    assert!(other.load(&saved) && other.save() == saved);
    assert!(!other.load(b"nonsense") && other.save() == saved, "a broken state changes nothing");
    let mut plugin = other.instance.plugin_handle();
    let names = plugin.get_extension::<PluginNoteName>().unwrap();
    assert_eq!(names.count(&mut plugin), 4);
    let mut buffer = NoteNameBuffer::new();
    let name = names.get(&mut plugin, 1, &mut buffer).unwrap();
    assert!(name.name.ends_with(b" 2") && name.key == Match::Specific(37));
    std::fs::remove_file(&path).unwrap();
}

#[test]
fn a_new_state_while_notes_sound_leaves_no_note_hanging() {
    let mut held = Layer::wave(Wave::Saw);
    held.main_loop = Loop { ..held.main_loop };
    let mut rig = Rig::new(&State::new(Instrument::of(held)));
    assert!(peak(&rig.left(4800, &[(0, Ev::On(60, 1, 1.0))])) > 0.3);
    assert!(rig.load(&sine().to_json()));
    let out = rig.left(48_000, &[(1000, Ev::Off(60, 1))]);
    assert_eq!(peak(&out[24_000..]), 0.0);
}
