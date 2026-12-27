//! The plugin inside a host.
#![allow(dead_code)]

use grit::params::DEFS;
use grit_engine::Settings;
use plugin_host::*;
use std::path::Path;

pub const RATE: f64 = 48_000.0;
/// Largest block.
pub const LARGEST: usize = 1_024;

pub fn load() -> Plugin {
    // SAFETY: the entry is the plugin's own, made by clack.
    let file = unsafe { PluginFile::linked(&grit::clap_entry, Path::new("/tests/grit.clap")) }.unwrap();
    let host = Host { name: "tests".into(), vendor: "dsds".into(), url: String::new(), version: "0".into() };
    file.load(grit::PLUGIN_ID, &host).unwrap()
}

/// The parameters for these settings, all at the start of a block.
pub fn sets(settings: &Settings) -> Vec<Event> {
    grit::params::values(settings).into_iter().enumerate().map(|(i, v)| Event::param(0, DEFS[i].id, v)).collect()
}

/// A saw that changes its note and creeps up all the while, with noise that begins now and then: something at
/// every frequency, never the same twice.
pub fn music(frames: usize) -> [Vec<f32>; 2] {
    let (mut phase, mut seed) = (0.0f32, 1u32);
    let left: Vec<f32> = (0..frames)
        .map(|n| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            phase = (phase + 0.002 + 0.001 * (n / 6_000 % 4) as f32 + 3e-8 * n as f32).fract();
            let noise = (seed >> 8) as f32 / (1u32 << 24) as f32 - 0.5;
            (phase - 0.5) * 0.7 + noise * (-((n % 12_000) as f32) / 900.0).exp()
        })
        .collect();
    let right = left.iter().scan(0.0f32, |low, x| {
        *low += 0.3 * (x - *low);
        Some(*low)
    });
    [right.collect(), left]
}

/// Plays a processor over a sound.
pub struct Rig {
    pub processor: Processor,
    inputs: AudioBuffers,
    outputs: AudioBuffers,
    pub said: EventList,
    pub transport: Transport,
    time: usize,
}

impl Rig {
    pub fn new(plugin: &mut Plugin) -> Self {
        Self {
            processor: plugin.activate(RATE, LARGEST).unwrap(),
            inputs: AudioBuffers::new(&[2], LARGEST),
            outputs: AudioBuffers::new(&[2], LARGEST),
            said: EventList::with_capacity(512),
            transport: Transport { tempo: 120.0, ..Transport::default() }.playing(),
            time: 0,
        }
    }

    /// One block, written over the sound.
    pub fn block(&mut self, sound: [&mut [f32]; 2], events: &[Event]) {
        let frames = sound[0].len();
        for (channel, sound) in sound.iter().enumerate() {
            self.inputs.channel_mut(0, channel)[..frames].copy_from_slice(sound);
        }
        self.said.clear();
        self.processor.process(&mut Block {
            frames,
            steady_time: self.time as u64,
            transport: &self.transport,
            inputs: self.inputs.ports(),
            outputs: self.outputs.ports_mut(),
            events,
            events_out: &mut self.said,
        });
        for (channel, sound) in sound.into_iter().enumerate() {
            sound.copy_from_slice(&self.outputs.channel(0, channel)[..frames]);
        }
        self.time += frames;
        self.transport = self.transport.after(frames, RATE);
    }

    /// A whole sound in blocks of these sizes, over and over; the events lie at frames of the whole.
    pub fn play(&mut self, input: &[Vec<f32>; 2], events: &[Event], blocks: &[usize]) -> [Vec<f32>; 2] {
        let [mut left, mut right] = input.clone();
        let mut at = 0;
        for size in blocks.iter().copied().cycle() {
            let end = (at + size).min(left.len());
            if at == end {
                break;
            }
            let last = end == left.len();
            let now: Vec<Event> = events
                .iter()
                .filter(|e| (at..end).contains(&(e.frame as usize)) || last && e.frame as usize >= end)
                .map(|e| Event { frame: e.frame - at as u32, ..*e })
                .collect();
            self.block([&mut left[at..end], &mut right[at..end]], &now);
            at = end;
        }
        [left, right]
    }
}

/// A fresh plugin over this sound.
pub fn through(input: &[Vec<f32>; 2], events: &[Event], blocks: &[usize]) -> [Vec<f32>; 2] {
    let mut plugin = load();
    let mut rig = Rig::new(&mut plugin);
    rig.play(input, events, blocks)
}

pub fn rms(sound: &[f32]) -> f32 {
    (sound.iter().map(|x| x * x).sum::<f32>() / sound.len().max(1) as f32).sqrt()
}
