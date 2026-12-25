//! The sources all voices share: the wobble lane, the step sequencer and chaos.

use crate::lfo::{Locked, Time, HAIR};
use crate::params::{self, chaos, seq, wobble, RATE_BEATS};
use crate::patch::{WobbleShape, SEQ_STEPS};
use crate::program::{Lane, Program};

/// First of the twelve keys that play the wobble's speed.
pub const RATE_KEY: u8 = 84;
pub const RATE_KEYS: u8 = 12;
/// What each plays, as an index into `params::RATE_LABELS`.
pub const RATE_OF_KEY: [usize; RATE_KEYS as usize] = [3, 6, 7, 9, 11, 10, 12, 14, 15, 17, 18, 20];

/// Name of a rate key for the host's piano roll ("Wobble 1/8T"), None for the others.
pub fn rate_key_name(key: u8) -> Option<String> {
    let i = key.checked_sub(RATE_KEY).filter(|&i| i < RATE_KEYS)?;
    Some(format!("Wobble {}", params::RATE_LABELS[RATE_OF_KEY[usize::from(i)]]))
}

const SPEEDS: [f64; 5] = [0.25, 0.5, 1.0, 2.0, 4.0];
/// Longest smoothing of the steps between one wobble and the next.
const EDGE_TIME: f64 = 0.02;

#[derive(Clone, Copy, Debug, Default)]
pub struct WobblePlayer {
    phase: Locked,
    key: Option<u8>,
    last: f32,
    started: bool,
    pub step: u8,
    pub shown: f32,
}

impl WobblePlayer {
    /// The lane's value at the end of the step; `p` are the wobble parameters in table order and
    /// `key` the rate key held (0..12).
    pub fn advance(&mut self, time: &Time, p: &[f32], lane: &Lane, key: Option<u8>) -> f32 {
        let position = (if p[wobble::MODE] >= 0.5 { time.beat } else { time.phrase }) + HAIR;
        let at = position.rem_euclid(lane.beats);
        let index = lane.starts[..lane.len].iter().rposition(|&s| s <= at).unwrap_or(0);
        let step = lane.steps[index];
        if key != self.key {
            self.key = key;
            self.phase.unlock();
        }
        let phase = match key {
            Some(k) => {
                let rate = 1.0 / RATE_BEATS[RATE_OF_KEY[usize::from(k.min(RATE_KEYS - 1))]];
                self.phase.follow(rate, position * rate, time.beats, 1.0)
            }
            None => {
                let rate = SPEEDS[p[wobble::SPEED] as usize] / RATE_BEATS[usize::from(step.rate)];
                let goal = (at - lane.starts[index]) * rate;
                if self.key.is_none() && self.phase.is_locked() {
                    // A new speed of the lane itself is part of the pattern: no easing.
                    self.phase = Locked::default();
                }
                self.phase.follow(rate, goal, time.beats, 1.0)
            }
        };
        let phase = if phase as f32 >= 1.0 { 0.0 } else { phase as f32 };
        // A key held over a step without a wobble must still be heard.
        let shape = match (key, step.shape) {
            (Some(_), WobbleShape::Open | WobbleShape::Closed) => WobbleShape::Sine,
            (_, shape) => shape,
        };
        let smooth = p[wobble::SMOOTH];
        let open = lane.shapes[shape as usize].eval(phase, smooth, true);
        let goal = (step.low + (step.high - step.low) * open) * p[wobble::DEPTH];
        let tau = EDGE_TIME * f64::from(smooth * smooth);
        self.last = if !self.started || tau < 1e-5 { goal } else { self.last + (goal - self.last) * (1.0 - (-time.seconds / tau).exp()) as f32 };
        self.started = true;
        self.step = index as u8;
        self.shown = phase;
        self.last
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct StepPlayer {
    phase: Locked,
    pub step: u8,
}

impl StepPlayer {
    pub fn advance(&mut self, time: &Time, p: &[f32], program: &Program) -> f32 {
        let position = if p[seq::MODE] >= 0.5 { time.beat } else { time.phrase };
        let count = program.step_count.clamp(1, SEQ_STEPS);
        let x = self.phase.run(1.0 / RATE_BEATS[p[seq::RATE] as usize], position, time.beats, count as f64);
        let step = (x as usize).min(count - 1);
        self.step = step as u8;
        let level = program.steps[step];
        let glide = p[seq::SMOOTH];
        let u = (x - step as f64) as f32;
        if u >= glide {
            return level;
        }
        let before = program.steps[(step + count - 1) % count];
        before + (level - before) * soft(u / glide)
    }
}

/// Wanders: a new random goal at the rate, reached at once or gradually.
#[derive(Clone, Copy, Debug)]
pub struct ChaosPlayer {
    phase: f64,
    from: f32,
    to: f32,
    last: f32,
    rng: Rng,
}

impl Default for ChaosPlayer {
    fn default() -> Self {
        let mut rng = Rng::new(0xC4A0);
        let to = rng.bipolar();
        Self { phase: 0.0, from: 0.0, to, last: 0.0, rng }
    }
}

impl ChaosPlayer {
    pub fn advance(&mut self, time: &Time, p: &[f32]) -> f32 {
        self.phase += time.seconds * f64::from(p[chaos::RATE]);
        if self.phase >= 1.0 {
            self.phase = self.phase.fract();
            self.from = self.last;
            self.to = self.rng.bipolar();
        }
        let glide = p[chaos::SMOOTH];
        let u = self.phase as f32;
        self.last = if u >= glide { self.to } else { self.from + (self.to - self.from) * soft(u / glide) };
        self.last
    }
}

/// 0 to 1 with a flat start and end.
pub fn soft(x: f32) -> f32 {
    x * x * (3.0 - 2.0 * x)
}

/// A small random generator (splitmix64).
#[derive(Clone, Copy, Debug)]
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Self(seed)
    }
    pub fn next(&mut self) -> u32 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        ((z ^ (z >> 31)) >> 32) as u32
    }
    /// -1..=1.
    pub fn bipolar(&mut self) -> f32 {
        self.next() as i32 as f32 / 2_147_483_648.0
    }
}
