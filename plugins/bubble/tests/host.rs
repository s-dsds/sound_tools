//! Drives the plugin through the CLAP API the way a host does, in-process.

use bubble::PLUGIN_ID;
use bubble_engine::params::*;
use bubble_engine::Patch;
use clack_extensions::audio_ports::{AudioPortFlags, AudioPortInfoBuffer, AudioPortType, PluginAudioPorts};
use clack_extensions::note_ports::{NoteDialect, NoteDialects, NotePortInfoBuffer, PluginNotePorts};
use clack_extensions::params::{ParamInfoBuffer, ParamInfoFlags, PluginParams};
use clack_extensions::state::PluginState;
use clack_host::events::event_types::{
    MidiEvent, NoteChokeEvent, NoteExpressionEvent, NoteExpressionType, NoteOffEvent, NoteOnEvent, ParamValueEvent,
};
use clack_host::events::spaces::CoreEventSpace;
use clack_host::prelude::*;
use std::ffi::CString;

const SR: f64 = 48_000.0;
const MAX_FRAMES: usize = 4096;
const SECOND: usize = 48_000;

struct Quiet;

impl SharedHandler<'_> for Quiet {
    fn request_restart(&self) {}
    fn request_process(&self) {}
    fn request_callback(&self) {}
}

struct TestHost;

impl HostHandlers for TestHost {
    type Shared<'a> = Quiet;
    type MainThread<'a> = ();
    type AudioProcessor<'a> = ();
}

fn entry() -> PluginEntry {
    // Through the exported `clap_entry`, exactly what a host finds in the .clap file.
    // SAFETY: the descriptor is the plugin's own static entry point.
    unsafe { PluginEntry::load_from_raw(&bubble::clap_entry, c"/test/bubble.clap") }.unwrap()
}

fn id(index: usize) -> ClapId {
    ClapId::new(TABLE[index].id)
}

/// Something the host sends at a frame.
#[derive(Clone, Copy)]
enum Ev {
    On(u8),
    Off(u8),
    /// With a note id of their own.
    OnId(u8, u32),
    OffId(u8, u32),
    Choke(u8),
    Midi([u8; 3]),
    /// Table index, plain value.
    Param(usize, f64),
    Express(u8, NoteExpressionType, f64),
}

impl Ev {
    fn push(self, buffer: &mut EventBuffer, time: u32) {
        let key = |k: u8, id: u32| Pckn::new(0u16, 0u16, u16::from(k), id);
        match self {
            Ev::On(k) => buffer.push(&NoteOnEvent::new(time, key(k, 0), 1.0)),
            Ev::Off(k) => buffer.push(&NoteOffEvent::new(time, key(k, 0), 0.0)),
            Ev::OnId(k, n) => buffer.push(&NoteOnEvent::new(time, key(k, n), 1.0)),
            Ev::OffId(k, n) => buffer.push(&NoteOffEvent::new(time, key(k, n), 0.0)),
            Ev::Choke(k) => buffer.push(&NoteChokeEvent::new(time, key(k, 0))),
            Ev::Midi(data) => buffer.push(&MidiEvent::new(time, 0, data)),
            Ev::Param(i, value) => buffer.push(&ParamValueEvent::new(time, id(i), Pckn::match_all(), value)),
            Ev::Express(k, kind, value) => buffer.push(&NoteExpressionEvent::new(time, key(k, 0), kind, value)),
        }
    }
}

/// A plugin instance that is activated and processing.
struct Rig {
    instance: PluginInstance<TestHost>,
    processor: Option<StartedPluginAudioProcessor<TestHost>>,
    ports: AudioPorts,
    /// Parameter values the plugin told the host.
    told: Vec<(ClapId, f64)>,
}

impl Rig {
    fn new() -> Self {
        let info = HostInfo::new("test host", "dsds", "", "0").unwrap();
        let id = CString::new(PLUGIN_ID).unwrap();
        let mut instance = PluginInstance::<TestHost>::new(|_| Quiet, |_| (), &entry(), &id, &info).unwrap();
        let config = PluginAudioConfiguration { sample_rate: SR, min_frames_count: 1, max_frames_count: MAX_FRAMES as u32 };
        let processor = instance.activate(|_, _| (), config).unwrap().start_processing().unwrap();
        Self { instance, processor: Some(processor), ports: AudioPorts::with_capacity(2, 1), told: Vec::new() }
    }

    fn with(patch: &Patch) -> Self {
        let mut rig = Self::new();
        assert!(rig.load(patch.to_json().as_bytes()));
        rig
    }

    /// Plays `frames` frames in host blocks of `block`; the left and right channel, or what
    /// `channels` there are.
    fn run_in(&mut self, frames: usize, events: &[(usize, Ev)], block: usize, channels: usize) -> Vec<Vec<f32>> {
        // Garbage, so anything the plugin leaves unwritten shows.
        let mut out = vec![vec![9.0f32; frames]; channels];
        for start in (0..frames).step_by(block) {
            let end = (start + block).min(frames);
            let (mut input, mut output) = (EventBuffer::new(), EventBuffer::new());
            for &(at, ev) in events.iter().filter(|(at, _)| (start..end).contains(at)) {
                ev.push(&mut input, (at - start) as u32);
            }
            let parts: Vec<&mut [f32]> = out.iter_mut().map(|c| &mut c[start..end]).collect();
            let channels = AudioPortBufferType::f32_output_only(parts);
            let mut outputs = self.ports.with_output_buffers([AudioPortBuffer { latency: 0, channels }]);
            let events = &mut OutputEvents::from_buffer(&mut output);
            let processor = self.processor.as_mut().unwrap();
            let input = InputEvents::from_buffer(&input);
            processor.process(&InputAudioBuffers::empty(), &mut outputs, &input, events, None, None).unwrap();
            for event in &output {
                if let Some(CoreEventSpace::ParamValue(e)) = event.as_core_event() {
                    self.told.push((e.param_id().unwrap(), e.value()));
                }
            }
        }
        assert!(out.iter().flatten().all(|v| v.is_finite() && v.abs() <= 1.0), "bad output");
        out
    }

    /// The left channel.
    fn run(&mut self, frames: usize, events: &[(usize, Ev)]) -> Vec<f32> {
        self.run_in(frames, events, 256, 2).swap_remove(0)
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
        plugin.get_extension::<PluginParams>().unwrap().get_value(&plugin, id(index)).unwrap()
    }
}

impl Drop for Rig {
    fn drop(&mut self) {
        if let Some(processor) = self.processor.take() {
            self.instance.deactivate(processor.stop_processing());
        }
    }
}

/// One clean sine a key, at once and dry.
fn sine() -> Patch {
    Patch::default()
        .bars("008000000")
        .with(LEAK, 0.0)
        .with(CLICK, 0.0)
        .with(PERC_ON, 0.0)
        .with(VIBRATO, 0.0)
        .with(DRIVE_ON, 0.0)
        .with(ROTARY_ON, 0.0)
        .with(VELOCITY, 0.0)
        .with(ATTACK, 0.0)
        .with(RELEASE, 0.0)
        .with(SWELL, 1.0)
}

fn rms(x: &[f32]) -> f32 {
    (x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32).sqrt()
}

/// Pitch of a sine by its rising zero crossings.
fn pitch(x: &[f32]) -> f64 {
    let crossing = |(i, w): (usize, &[f32])| (w[0] < 0.0 && w[1] >= 0.0).then(|| i as f64 + f64::from(w[0] / (w[0] - w[1])));
    let rising: Vec<f64> = x.windows(2).enumerate().filter_map(crossing).collect();
    assert!(rising.len() > 3, "no pitch: level {}", rms(x));
    SR * (rising.len() - 1) as f64 / (rising[rising.len() - 1] - rising[0])
}

// ---- what it says it is -------------------------------------------------------------------

#[test]
fn it_describes_itself_as_a_stereo_instrument_with_notes_in() {
    let entry = entry();
    let factory = entry.get_plugin_factory().unwrap();
    let descriptor = factory.plugin_descriptors().next().unwrap();
    assert_eq!(descriptor.id().unwrap().to_str().unwrap(), PLUGIN_ID);
    assert!(descriptor.features().any(|f| f == c"instrument"));

    let mut rig = Rig::new();
    let mut plugin = rig.instance.plugin_handle();
    let audio = plugin.get_extension::<PluginAudioPorts>().unwrap();
    assert_eq!((audio.count(&mut plugin, true), audio.count(&mut plugin, false)), (0, 1));
    let mut buffer = AudioPortInfoBuffer::new();
    let port = audio.get(&mut plugin, 0, false, &mut buffer).unwrap();
    assert_eq!((port.channel_count, port.port_type), (2, Some(AudioPortType::STEREO)));
    assert!(port.flags.contains(AudioPortFlags::IS_MAIN));

    let notes = plugin.get_extension::<PluginNotePorts>().unwrap();
    assert_eq!((notes.count(&mut plugin, true), notes.count(&mut plugin, false)), (1, 0));
    let mut buffer = NotePortInfoBuffer::new();
    let port = notes.get(&mut plugin, 0, true, &mut buffer).unwrap();
    assert_eq!(port.supported_dialects, NoteDialects::CLAP | NoteDialects::MIDI);
    assert_eq!(port.preferred_dialect, Some(NoteDialect::Clap));
}

#[test]
fn every_parameter_is_listed_with_its_range_and_can_be_automated() {
    let mut rig = Rig::new();
    let plugin = rig.instance.plugin_handle();
    let params = plugin.get_extension::<PluginParams>().unwrap();
    assert_eq!(params.count(&plugin) as usize, PARAMS);
    for (i, p) in TABLE.iter().enumerate() {
        let mut buffer = ParamInfoBuffer::new();
        let info = params.get_info(&plugin, i as u32, &mut buffer).unwrap();
        assert_eq!((info.id, info.name, info.module), (id(i), p.spec.name.as_bytes(), p.block.as_bytes()));
        let range = (info.min_value as f32, info.max_value as f32, info.default_value as f32);
        assert_eq!(range, (p.spec.min, p.spec.max, p.spec.default));
        assert!(info.flags.contains(ParamInfoFlags::IS_AUTOMATABLE), "{}", p.spec.key);
        assert_eq!(info.flags.contains(ParamInfoFlags::IS_STEPPED), p.spec.is_stepped(), "{}", p.spec.key);
    }
}

#[test]
fn a_saved_state_brings_everything_back() {
    let mut patch = Patch { name: "Round \"trip\"".into(), category: "Test".into(), ..Patch::default() };
    for (i, p) in TABLE.iter().enumerate() {
        patch.values[i] = p.spec.sanitize(p.spec.from_normalized((i * 37 % 100) as f32 / 99.0));
    }
    let saved = Rig::with(&patch).save();
    let mut rig = Rig::new();
    assert!(rig.load(&saved));
    assert_eq!(Patch::from_json(&rig.save()).unwrap(), patch);
    for (i, value) in patch.values.iter().enumerate() {
        assert_eq!(rig.param(i) as f32, *value, "{}", TABLE[i].spec.key);
    }
    assert!(!rig.load(b"nonsense"));
    assert_eq!(rig.save(), saved, "a refused state changes nothing");
}

// ---- playing ------------------------------------------------------------------------------

#[test]
fn a_note_starts_and_stops_at_its_frame_at_its_pitch() {
    let mut rig = Rig::with(&sine());
    let out = rig.run(SECOND, &[(10_000, Ev::On(69)), (30_000, Ev::Off(69))]);
    assert_eq!(rms(&out[..10_000]), 0.0, "silent before the key");
    assert!(rms(&out[10_000..10_480]) > 0.01, "there within ten milliseconds");
    assert!((1200.0 * (pitch(&out[12_000..29_000]) / 440.0).log2()).abs() < 3.0);
    assert!(rms(&out[32_000..]) < 1e-4, "gone after it: {}", rms(&out[32_000..]));
}

#[test]
fn volume_and_tuning_expressions_move_only_the_note_they_are_for() {
    let mut rig = Rig::with(&sine());
    rig.run(SECOND / 4, &[(0, Ev::On(69))]);
    let plain = rig.run(SECOND / 2, &[]);
    let tune = |key, by| Ev::Express(key, NoteExpressionType::Tuning, by);
    let up = rig.run(SECOND / 2, &[(0, tune(69, 2.0)), (0, tune(60, 9.0))]);
    let moved = 1200.0 * (pitch(&up[4000..]) / pitch(&plain)).log2();
    assert!((moved - 200.0).abs() < 2.0, "{moved} cents");
    let soft = rig.run(SECOND / 2, &[(0, Ev::Express(69, NoteExpressionType::Volume, 0.25))]);
    let share = rms(&soft[8000..]) / rms(&plain);
    assert!((share - 0.25).abs() < 0.01, "{share}");
}

#[test]
fn an_older_note_ending_on_a_key_does_not_cut_the_newer_one() {
    let mut rig = Rig::with(&sine());
    rig.run(4800, &[(0, Ev::OnId(60, 1)), (2000, Ev::OnId(60, 2)), (2400, Ev::OffId(60, 1))]);
    assert!(rms(&rig.run(4800, &[])) > 0.01);
    rig.run(4800, &[(0, Ev::OffId(60, 2))]);
    assert!(rms(&rig.run(4800, &[])) < 1e-4);
}

#[test]
fn a_choke_and_the_midi_panic_silence_the_organ() {
    for stop in [Ev::Choke(60), Ev::Midi([0xb0, 120, 0]), Ev::Midi([0xb0, 123, 0])] {
        let mut rig = Rig::with(&sine());
        assert!(rms(&rig.run(9600, &[(0, Ev::On(60))])[4800..]) > 0.01);
        rig.run(4800, &[(0, stop)]);
        assert!(rms(&rig.run(4800, &[])) < 1e-4);
    }
}

#[test]
fn the_sustain_pedal_holds_keys_that_were_let_go_of() {
    let mut rig = Rig::with(&sine());
    rig.run(9600, &[(0, Ev::Midi([0x90, 60, 100])), (100, Ev::Midi([0xb0, 64, 127])), (4800, Ev::Midi([0x80, 60, 0]))]);
    assert!(rms(&rig.run(4800, &[])) > 0.01);
    rig.run(4800, &[(0, Ev::Midi([0xb0, 64, 0]))]);
    assert!(rms(&rig.run(4800, &[])) < 1e-4);
}

#[test]
fn the_wheel_switches_the_rotary_speed_and_the_host_hears_of_it_once() {
    let mut rig = Rig::with(&sine().with(ROTARY_ON, 1.0));
    let wheel = |v: u8| Ev::Midi([0xb0, 1, v]);
    rig.run(2560, &[(0, wheel(40)), (600, wheel(70)), (1200, wheel(127))]);
    assert_eq!((rig.param(ROTARY_SPEED), rig.told.as_slice()), (2.0, &[(id(ROTARY_SPEED), 2.0)][..]));
    // Whatever a column set in between stays until the wheel passes its middle again.
    rig.run(512, &[(0, Ev::Param(ROTARY_SPEED, 0.0)), (100, wheel(100))]);
    assert_eq!(rig.param(ROTARY_SPEED), 0.0);
    rig.run(512, &[(0, wheel(3))]);
    assert_eq!(rig.param(ROTARY_SPEED), 1.0);
    rig.run(512, &[(0, Ev::Midi([0xb0, 11, 0]))]);
    assert_eq!(rig.param(SWELL), 0.0, "expression is the swell pedal");
}

#[test]
fn a_parameter_changes_the_sound_from_its_frame_on() {
    let mut rig = Rig::with(&sine());
    rig.run(9600, &[(0, Ev::On(60))]);
    let out = rig.run(SECOND / 2, &[(12_000, Ev::Param(BAR_8, 2.0))]);
    let (before, after) = (rms(&out[2000..12_000]), rms(&out[16_000..]));
    // Six steps of three decibels.
    let fall = 20.0 * (before / after).log10();
    assert!((fall - 18.0).abs() < 1.0, "{fall} dB");
}

#[test]
fn the_output_does_not_depend_on_the_hosts_blocks() {
    let events = [
        (0, Ev::On(48)), (301, Ev::On(64)), (5000, Ev::Param(ROTARY_SPEED, 2.0)), (5017, Ev::Param(BAR_4, 7.0)),
        (9001, Ev::Express(64, NoteExpressionType::Tuning, 0.5)), (15_000, Ev::Off(48)), (15_003, Ev::On(67)),
    ];
    for patch in [&bubble_engine::factory()[0].patch, &Patch::default().with(MODEL, 1.0).with(COMBO_VIB, 1.0)] {
        let whole = Rig::with(patch).run_in(24_000, &events, 4096, 2);
        for block in [1, 37, 512] {
            let parts = Rig::with(patch).run_in(24_000, &events, block, 2);
            let apart = whole.iter().flatten().zip(parts.iter().flatten()).fold(0.0f32, |m, (a, b)| m.max((a - b).abs()));
            assert!(apart < 1e-5, "blocks of {block}: {apart} apart");
        }
    }
}

#[test]
fn a_mono_output_gets_both_sides() {
    let patch = &bubble_engine::factory()[0].patch;
    let events = [(0, Ev::On(60))];
    let stereo = Rig::with(patch).run_in(9600, &events, 256, 2);
    let mono = Rig::with(patch).run_in(9600, &events, 256, 1);
    assert!(rms(&mono[0]) > 0.001);
    assert!(mono[0].iter().zip(stereo[0].iter().zip(&stereo[1])).all(|(m, (l, r))| (m - 0.5 * (l + r)).abs() < 1e-6));
}

#[test]
fn a_reset_silences_everything_and_playing_goes_on_after_it() {
    let mut rig = Rig::with(&sine());
    rig.run(4800, &[(0, Ev::On(60))]);
    rig.processor.as_mut().unwrap().reset();
    assert_eq!(rms(&rig.run(4800, &[])), 0.0);
    assert!(rms(&rig.run(4800, &[(0, Ev::On(60))])) > 0.01);
}
