//! Playing an instrument into memory.
#![allow(dead_code)]

use layers_engine::*;
use sample_kit::SampleData;
use std::f64::consts::TAU;
use std::sync::Arc;

pub const SR: f64 = 48_000.0;

/// Something done to the engine at a frame.
#[derive(Clone, Copy)]
pub enum Do {
    /// Key, velocity. The note's id is its key.
    On(u8, f32),
    /// Key, channel, id, velocity.
    Say(u8, i16, i32, f32),
    Off(u8),
    /// By id alone.
    OffId(i32),
    Choke(u8),
    Express(u8, Expression),
    ExpressId(i32, Expression),
    Set(usize, f32),
    Bend(f32),
    Pedal(bool),
}

pub struct Rig {
    pub engine: Engine,
    pub values: Vec<f32>,
}

impl Rig {
    pub fn new(instrument: Instrument, sounds: Vec<SampleData>) -> Self {
        Self::with(State::new(instrument), sounds.into_iter().map(|s| Some(Arc::new(s))).collect())
    }

    /// A rig for one layer that plays `sound`, C-5 being its own pitch.
    pub fn one(layer: Layer, sound: SampleData) -> Self {
        Self::new(Instrument::of(layer), vec![sound])
    }

    pub fn with(state: State, sounds: Vec<Option<Arc<SampleData>>>) -> Self {
        let mut engine = Engine::new(SR, 1024);
        engine.set_controls(&state.controls());
        drop(engine.set_program(Arc::new(Program::new(state.instrument.clone(), sounds))));
        Self { engine, values: (0..params::COUNT).map(|i| state.value(i)).collect() }
    }

    pub fn set(mut self, index: usize, value: f32) -> Self {
        self.act(Do::Set(index, value));
        self
    }

    pub fn act(&mut self, what: Do) {
        let e = &mut self.engine;
        let target = |key: u8| Target::key(key);
        match what {
            Do::On(key, velocity) => e.note_on(Note { key, channel: 0, id: i32::from(key) }, velocity),
            Do::Say(key, channel, id, velocity) => e.note_on(Note { key, channel, id }, velocity),
            Do::Off(key) => e.note_off(target(key)),
            Do::OffId(id) => e.note_off(Target { id: Some(id), ..Target::ALL }),
            Do::Choke(key) => e.choke(target(key)),
            Do::Express(key, x) => e.express(target(key), x),
            Do::ExpressId(id, x) => e.express(Target { id: Some(id), ..Target::ALL }, x),
            Do::Set(index, value) => {
                self.values[index] = value;
                e.set_controls(&Controls::read(|i| self.values[i]));
            }
            Do::Bend(v) => e.bend(v),
            Do::Pedal(down) => e.pedal(down),
        }
    }

    /// `frames` frames of every output, rendered in blocks of `block` split at the events.
    pub fn outputs(&mut self, frames: usize, events: &[(usize, Do)], block: usize) -> Vec<[Vec<f32>; 2]> {
        let mut out = vec![[Vec::new(), Vec::new()]; OUTPUTS];
        let mut at = 0;
        let mut next = 0;
        while at < frames {
            while next < events.len() && events[next].0 <= at {
                self.act(events[next].1);
                next += 1;
            }
            let until = events.get(next).map_or(frames, |e| e.0.min(frames));
            // Blocks lie on a grid, as a host's do.
            let n = (block - at % block).min(until - at);
            self.engine.process(n);
            for (k, out) in out.iter_mut().enumerate() {
                let (l, r) = self.engine.output(k);
                out[0].extend(&l[..n]);
                out[1].extend(&r[..n]);
            }
            at += n;
        }
        out
    }

    pub fn play(&mut self, frames: usize, events: &[(usize, Do)]) -> [Vec<f32>; 2] {
        self.outputs(frames, events, 256).swap_remove(0)
    }

    pub fn left(&mut self, frames: usize, events: &[(usize, Do)]) -> Vec<f32> {
        let [l, _] = self.play(frames, events);
        l
    }
}

pub fn mono(samples: Vec<f32>) -> SampleData {
    SampleData::new(vec![samples], SR)
}

/// A sine whose frames are at `hz` at the engine's rate.
pub fn sine(hz: f64, frames: usize) -> SampleData {
    mono((0..frames).map(|i| (0.5 * (TAU * hz * i as f64 / SR).sin()) as f32).collect())
}

/// A constant, so that what comes out is the gain.
pub fn level(value: f32, frames: usize) -> SampleData {
    mono(vec![value; frames])
}

pub fn peak(x: &[f32]) -> f32 {
    x.iter().fold(0.0, |m, v| m.max(v.abs()))
}

pub fn rms(x: &[f32]) -> f32 {
    (x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32).sqrt()
}

pub fn max_step(x: &[f32]) -> f32 {
    x.windows(2).fold(0.0, |m, w| m.max((w[1] - w[0]).abs()))
}

/// The pitch of a steady sound, from its upward crossings of zero.
pub fn hz(x: &[f32]) -> f64 {
    let up: Vec<f64> = (1..x.len())
        .filter(|&i| x[i - 1] < 0.0 && x[i] >= 0.0)
        .map(|i| i as f64 - f64::from(x[i] / (x[i] - x[i - 1])))
        .collect();
    assert!(up.len() > 2, "no pitch");
    (up.len() - 1) as f64 / (up[up.len() - 1] - up[0]) * SR
}

pub fn near(a: f32, b: f32, by: f32) -> bool {
    (a - b).abs() <= by
}
