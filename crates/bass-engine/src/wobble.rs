//! The sources all voices share: the wobble lane, the step sequencer and chaos.

use crate::lanes;
use crate::lfo::{Locked, Time, HAIR};
use crate::params::{self, chaos, seq, wobble, RATE_1_16, RATE_BEATS};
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

/// How long one lane takes to give way to another.
const LANE_FADE: f64 = 0.01;
/// Lanes change on sixteenths; what comes at most this much later (of one) still counts as on it.
const LANE_LATE: f64 = 0.25;

/// Plays the lane that is chosen, the patch's own or a ready-made one, and changes over to
/// another on the next sixteenth or with the next note.
#[derive(Clone, Copy, Debug, Default)]
pub struct WobblePlayer {
    now: Runner,
    /// The choice it plays, and the one before while that fades out.
    choice: usize,
    leaving: Option<(usize, Runner, f64)>,
    /// Sixteenths of the song at the last step.
    sixteenth: f64,
    pub step: u8,
    pub shown: f32,
    /// The Depth it was last played with.
    pub depth: f32,
}

impl WobblePlayer {
    /// Starts over after a silence in which it did not run, with the rate key held now.
    pub fn wake(&mut self, key: Option<u8>) {
        *self = Self { now: Runner { key, ..Runner::default() }, ..Self::default() };
    }

    /// The lane's value at the end of the step; `p` are the wobble parameters in table order,
    /// `own` the patch's lane, `key` the rate key held (0..12) and `note` whether a note starts.
    pub fn advance(&mut self, time: &Time, p: &[f32], own: &Lane, key: Option<u8>, note: bool) -> f32 {
        let wanted = p[wobble::LANE] as usize;
        let sixteenth = (if p[wobble::MODE] >= 0.5 { time.beat } else { time.phrase } + HAIR) / RATE_BEATS[RATE_1_16];
        if !self.now.started {
            self.choice = wanted;
        } else if wanted != self.choice && self.leaving.is_none() {
            let edge = sixteenth.floor() != self.sixteenth.floor() || sixteenth.rem_euclid(1.0) < LANE_LATE;
            if edge || note {
                self.leaving = Some((self.choice, self.now, 0.0));
                self.now = Runner { key, ..Runner::default() };
                self.choice = wanted;
            }
        }
        self.sixteenth = sixteenth;
        let mut value = self.now.advance(time, p, lanes::built(self.choice).unwrap_or(own), key);
        if let Some((choice, runner, x)) = &mut self.leaving {
            let old = runner.advance(time, p, lanes::built(*choice).unwrap_or(own), key);
            *x += time.seconds / LANE_FADE;
            value = old + (value - old) * soft(x.min(1.0) as f32);
            if *x >= 1.0 {
                self.leaving = None;
            }
        }
        (self.step, self.shown, self.depth) = (self.now.step, self.now.shown, p[wobble::DEPTH]);
        value
    }
}

/// Runs through one lane.
#[derive(Clone, Copy, Debug, Default)]
struct Runner {
    phase: Locked,
    key: Option<u8>,
    /// How far Rate Shift moves the speeds, in entries of the list.
    shift: isize,
    /// Place in the pattern, in beats.
    at: f64,
    last: f32,
    started: bool,
    step: u8,
    shown: f32,
}

impl Runner {
    fn advance(&mut self, time: &Time, p: &[f32], lane: &Lane, key: Option<u8>) -> f32 {
        let position = (if p[wobble::MODE] >= 0.5 { time.beat } else { time.phrase }) + HAIR;
        let at = position.rem_euclid(lane.beats);
        let index = lane.starts[..lane.len].iter().rposition(|&s| s <= at).unwrap_or(0);
        let step = lane.steps[index];
        if key != self.key {
            self.key = key;
            self.phase.unlock();
        }
        let shift = p[wobble::SHIFT].round() as isize;
        if shift != self.shift {
            self.shift = shift;
            // Played like a rate key: the wobble goes on from where it is.
            self.phase.unlock();
        }
        // Each step starts a new wobble. That is also where the lane is back in step after a rate
        // key: easing toward a phase that starts over again and again might never arrive.
        let edge = index != usize::from(self.step) || at < self.at;
        self.at = at;
        let phase = match key {
            Some(k) => {
                let rate = 1.0 / RATE_BEATS[RATE_OF_KEY[usize::from(k.min(RATE_KEYS - 1))]];
                self.phase.follow(rate, position * rate, time.beats)
            }
            None => {
                let rate = SPEEDS[p[wobble::SPEED] as usize] / RATE_BEATS[usize::from(step.rate).saturating_add_signed(shift).min(RATE_BEATS.len() - 1)];
                let goal = (at - lane.starts[index]) * rate;
                if edge || self.phase.is_locked() {
                    // Nor is a new speed of the lane itself eased into: it is part of the pattern.
                    self.phase = Locked::default();
                }
                self.phase.follow(rate, goal, time.beats)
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
    rate: f64,
    /// The rate changed: the step stays until the next edge of the new grid.
    held: bool,
    /// Where the glide into this step came from, if not from the step before.
    from: Option<f32>,
    last: f32,
    pub step: u8,
}

impl StepPlayer {
    pub fn advance(&mut self, time: &Time, p: &[f32], program: &Program) -> f32 {
        let position = (if p[seq::MODE] >= 0.5 { time.beat } else { time.phrase }) + HAIR;
        let count = program.step_count.clamp(1, SEQ_STEPS);
        let rate = 1.0 / RATE_BEATS[p[seq::RATE] as usize];
        if self.rate != 0.0 && rate != self.rate {
            self.held = true;
        }
        self.rate = rate;
        let x = position * rate;
        if self.held {
            if x.floor() == ((position - time.beats) * rate).floor() {
                return self.last;
            }
            self.held = false;
            self.from = Some(self.last);
        } else if x.rem_euclid(count as f64) as usize != usize::from(self.step) {
            self.from = None;
        }
        let x = x.rem_euclid(count as f64);
        let step = (x as usize).min(count - 1);
        self.step = step as u8;
        let level = program.steps[step];
        let glide = p[seq::SMOOTH];
        let u = (x - step as f64) as f32;
        self.last = if u >= glide {
            level
        } else {
            let before = self.from.unwrap_or(program.steps[(step + count - 1) % count]);
            before + (level - before) * soft(u / glide)
        };
        self.last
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
#[inline]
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
