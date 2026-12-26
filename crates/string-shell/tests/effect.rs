//! Dubwise in a host: sound goes in and comes out, late as it says, and it says how long it rings.

mod common;

use clack_extensions::audio_ports::{AudioPortFlags, AudioPortInfoBuffer, AudioPortType, PluginAudioPorts};
use clack_extensions::latency::PluginLatency;
use clack_extensions::note_name::PluginNoteName;
use clack_extensions::note_ports::PluginNotePorts;
use clack_extensions::state::PluginState;
use clack_extensions::tail::{HostTail, HostTailImpl, PluginTail, TailLength};
use clack_host::prelude::*;
use common::{entry, transport_at, Ev, SR};
use std::sync::atomic::{AtomicUsize, Ordering};
use string_engine::params::index_of;
use string_engine::{factory_patches, Kind, Patch};

static CHANGES: AtomicUsize = AtomicUsize::new(0);

struct Quiet;
impl SharedHandler<'_> for Quiet {
    fn request_restart(&self) {}
    fn request_process(&self) {}
    fn request_callback(&self) {}
}

/// Hears that the tail has changed.
struct Ears;
impl AudioProcessorHandler<'_> for Ears {}
impl HostTailImpl for Ears {
    fn changed(&mut self) {
        CHANGES.fetch_add(1, Ordering::SeqCst);
    }
}

struct Listener;
impl HostHandlers for Listener {
    type Shared<'a> = Quiet;
    type MainThread<'a> = ();
    type AudioProcessor<'a> = Ears;
    fn declare_extensions(builder: &mut HostExtensions<Self>, _: &Quiet) {
        builder.register::<HostTail>();
    }
}

struct Rig {
    instance: PluginInstance<Listener>,
    processor: Option<StartedPluginAudioProcessor<Listener>>,
    beat: f64,
}

impl Rig {
    fn new(patch: &Patch) -> Self {
        let info = HostInfo::new("test host", "dsds", "", "0").unwrap();
        let mut instance = PluginInstance::new(|_| Quiet, |_| (), &entry(Kind::Dubwise), c"test.dubwise", &info).unwrap();
        let mut it = Self { processor: None, beat: 0.0, instance: {
            load(&mut instance, patch.to_json().as_bytes());
            instance
        } };
        let config = PluginAudioConfiguration { sample_rate: SR, min_frames_count: 1, max_frames_count: 4096 };
        it.processor = Some(it.instance.activate(|_, _| Ears, config).unwrap().start_processing().unwrap());
        it
    }

    /// One block; `events` at their frames.
    fn block(&mut self, x: [&[f32]; 2], events: &[(usize, Ev)]) -> [Vec<f32>; 2] {
        let n = x[0].len();
        let (mut ways_in, mut ways_out) = (AudioPorts::with_capacity(2, 1), AudioPorts::with_capacity(2, 1));
        let mut given = x.map(<[f32]>::to_vec);
        let mut out = [vec![9.0f32; n], vec![9.0f32; n]];
        let [a, b] = &mut given;
        let ways = [a, b].map(|c| InputChannel::from_buffer(&mut c[..], false));
        let input = ways_in.with_input_buffers([AudioPortBuffer { latency: 0, channels: AudioPortBufferType::f32_input_only(ways) }]);
        let [l, r] = &mut out;
        let channels = AudioPortBufferType::f32_output_only([&mut l[..], &mut r[..]]);
        let mut output = ways_out.with_output_buffers([AudioPortBuffer { latency: 0, channels }]);
        let (mut sent, mut said) = (EventBuffer::new(), EventBuffer::new());
        events.iter().for_each(|(at, e)| e.push(&mut sent, *at as u32));
        let song = transport_at(120.0, self.beat);
        self.beat += n as f64 / SR * 2.0;
        let (sent, mut said) = (InputEvents::from_buffer(&sent), OutputEvents::from_buffer(&mut said));
        self.processor.as_mut().unwrap().process(&input, &mut output, &sent, &mut said, None, Some(&song)).unwrap();
        out
    }

    /// All of `x` in blocks of `size`, with events at frames of the whole.
    fn run(&mut self, x: &[f32], events: &[(usize, Ev)], size: usize) -> [Vec<f32>; 2] {
        let mut out = [Vec::new(), Vec::new()];
        for (i, x) in x.chunks(size).enumerate() {
            let from = i * size;
            let now: Vec<_> = events.iter().filter(|e| (from..from + x.len()).contains(&e.0)).map(|e| (e.0 - from, e.1)).collect();
            for (out, got) in out.iter_mut().zip(self.block([x, x], &now)) {
                out.extend(got);
            }
        }
        out
    }

    fn tail(&mut self) -> TailLength {
        let mut processor = self.processor.as_mut().unwrap().plugin_handle();
        let tail = processor.get_extension::<PluginTail>().unwrap();
        tail.get(&processor)
    }
}

impl Drop for Rig {
    fn drop(&mut self) {
        if let Some(p) = self.processor.take() {
            self.instance.deactivate(p.stop_processing());
        }
    }
}

fn load(instance: &mut PluginInstance<Listener>, mut bytes: &[u8]) {
    let mut plugin = instance.plugin_handle();
    plugin.get_extension::<PluginState>().unwrap().load(&mut plugin, &mut bytes).unwrap();
}

fn at(key: &str) -> usize {
    index_of(key).unwrap_or_else(|| panic!("no parameter {key}"))
}
fn sine(frames: usize) -> Vec<f32> {
    (0..frames).map(|i| 0.4 * (i as f32 * 0.05).sin()).collect()
}
fn peak(x: &[f32]) -> f32 {
    x.iter().fold(0.0, |m, v| m.max(v.abs()))
}
fn named(name: &str) -> &'static Patch {
    factory_patches(Kind::Dubwise).iter().find(|p| p.name == name).unwrap()
}

#[test]
fn it_describes_itself_as_a_stereo_effect_without_notes() {
    let mut instance = common::new_instance(Kind::Dubwise);
    let entry = entry(Kind::Dubwise);
    let descriptor = entry.get_plugin_factory().unwrap().plugin_descriptors().next().unwrap();
    let features: Vec<&str> = descriptor.features().map(|f| f.to_str().unwrap()).collect();
    assert_eq!(features, ["audio-effect", "delay", "reverb", "stereo"]);
    let plugin = instance.plugin_handle();
    let ports = plugin.get_extension::<PluginAudioPorts>().unwrap();
    assert_eq!((ports.count(&plugin, true), ports.count(&plugin, false)), (1, 1));
    let mut buffer = AudioPortInfoBuffer::new();
    for input in [true, false] {
        let info = ports.get(&plugin, 0, input, &mut buffer).unwrap();
        assert_eq!((info.channel_count, info.port_type, info.flags), (2, Some(AudioPortType::STEREO), AudioPortFlags::IS_MAIN));
        assert!(info.in_place_pair.is_some());
    }
    assert!(plugin.get_extension::<PluginNotePorts>().is_none() && plugin.get_extension::<PluginNoteName>().is_none());
    assert!(plugin.get_extension::<PluginTail>().is_some());
    let latency = plugin.get_extension::<PluginLatency>().unwrap();
    assert_eq!(latency.get(&mut instance.plugin_handle()), 32);
}

#[test]
fn as_it_starts_it_is_a_wire_that_is_late_as_it_says_in_every_block_size() {
    let x = sine(9000);
    for size in [1, 31, 256, 4096] {
        let y = Rig::new(&Patch::init(Kind::Dubwise)).run(&x, &[], size);
        for side in &y {
            let off = side[32..].iter().zip(&x).fold(0.0f32, |m, (y, x)| m.max((y - x).abs()));
            assert!(off < 1e-5 && peak(&side[..32]) == 0.0, "{size}: {off}");
        }
    }
}

#[test]
fn pads_work_at_the_frame_they_are_pressed() {
    let x = sine(24_000);
    let press = [(9000, Ev::Param(at("desk_drop"), 1.0)), (15_000, Ev::Param(at("desk_drop"), 0.0))];
    let runs: Vec<_> = [64, 1000, 4096].map(|size| Rig::new(&Patch::init(Kind::Dubwise)).run(&x, &press, size)).into();
    assert!(runs[0] == runs[1] && runs[1] == runs[2]);
    let y = &runs[0][0];
    assert!(peak(&y[8000..9000]) > 0.39 && peak(&y[10_000..15_000]) < 1e-4 && peak(&y[16_000..]) > 0.39);
}

#[test]
fn a_host_that_sends_rubbish_gets_its_sound_back_afterwards() {
    for name in ["Dub Station", "Round and Round", "Great Plate", "Four Track Dub"] {
        let mut rig = Rig::new(named(name));
        let mut bad = sine(2048);
        for (i, x) in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 1e38, -1e38].into_iter().enumerate() {
            bad[i * 300] = x;
        }
        let first = rig.run(&bad, &[(10, Ev::Param(at("desk_input"), f64::NAN))], 512);
        assert!(first.iter().flatten().all(|x| x.is_finite() && x.abs() <= 8.0), "{name}");
        rig.run(&vec![0.0; 30 * SR as usize], &[], 4096);
        let y = rig.run(&sine(4096), &[], 512);
        assert!(y.iter().flatten().all(|x| x.is_finite()) && (0.2..1.5).contains(&peak(&y[0])), "{name}: {}", peak(&y[0]));
    }
}

#[test]
fn it_says_how_long_it_rings_and_tells_when_that_changes() {
    let mut rig = Rig::new(named("Bright Plate"));
    let TailLength::Finite(plate) = rig.tail() else { panic!("a plate ends") };
    assert!((1.5..4.0).contains(&(f64::from(plate) / SR)), "{plate}");
    let quiet = [0.0; 256];
    let before = CHANGES.load(Ordering::SeqCst);
    rig.block([&quiet, &quiet], &[]);
    assert_eq!(rig.tail(), TailLength::Finite(plate));
    rig.block([&quiet, &quiet], &[(0, Ev::Param(at("desk_hold"), 1.0))]);
    assert_eq!(rig.tail(), TailLength::Infinite);
    assert!(CHANGES.load(Ordering::SeqCst) > before);
}

#[test]
fn a_sound_comes_back_from_a_song_as_it_was_saved() {
    let mut patch = named("Dub Station").clone();
    patch.set("desk_hand1", 0.3).set("desk_input", -3.0);
    let mut rig = Rig::new(&patch);
    let mut saved = Vec::new();
    let mut plugin = rig.instance.plugin_handle();
    plugin.get_extension::<PluginState>().unwrap().save(&mut plugin, &mut saved).unwrap();
    let back = Patch::from_json(Kind::Dubwise, &saved).unwrap();
    assert_eq!((back.board(), back.get("desk_hand1"), back.get("desk_input")), (patch.board(), Some(0.3), Some(-3.0)));
    for other in Kind::INSTRUMENTS {
        assert!(Patch::from_json(other, &saved).is_err(), "{}", other.name());
    }
}
