//! Time: the song position, phases locked to it, and the LFOs.

use crate::curve::Compiled;
use crate::params::lfo::*;
use crate::params::RATE_BEATS;

/// Beats are compared and cut into cycles a hair late, so that rounding never decides on which
/// side of a beat a step falls.
pub const HAIR: f64 = 1e-7;

/// A host's position is taken over when it is further than this from where we think we are.
/// Otherwise it is only rounding, which would make the sound depend on how often we are told.
const TOLERANCE: f64 = 5e-4;

/// The song position at any frame.
#[derive(Clone, Copy, Debug)]
pub struct Clock {
    per_frame: f64,
    sample_rate: f64,
    pub bpm: f64,
    /// The host tells the position; otherwise the clock runs by itself.
    pub host: bool,
    anchor: (f64, u64),
}

impl Clock {
    pub fn new(sample_rate: f64) -> Self {
        let mut c = Self { per_frame: 0.0, sample_rate, bpm: 0.0, host: false, anchor: (0.0, 0) };
        c.tempo(140.0);
        c
    }
    fn tempo(&mut self, bpm: f64) {
        self.bpm = bpm;
        self.per_frame = bpm / (60.0 * self.sample_rate);
    }
    pub fn beat(&self, frame: u64) -> f64 {
        self.anchor.0 + (frame as f64 - self.anchor.1 as f64) * self.per_frame
    }
    pub fn set(&mut self, bpm: f64, beat: Option<f64>, frame: u64) {
        if bpm.is_finite() && bpm > 0.0 {
            let bpm = bpm.clamp(10.0, 999.0);
            if bpm != self.bpm {
                self.anchor = (self.beat(frame), frame);
                self.tempo(bpm);
            }
        }
        match beat.filter(|b| b.is_finite() && b.abs() < 1e9) {
            Some(b) => {
                if !self.host || (b - self.beat(frame)).abs() > TOLERANCE {
                    self.anchor = (b, frame);
                }
                self.host = true;
            }
            None => self.host = false,
        }
    }
    /// Beat 0 is at `frame`. Only when the clock runs by itself.
    pub fn restart(&mut self, frame: u64) {
        if !self.host {
            self.anchor = (0.0, frame);
        }
    }
}

/// A phase that follows the song: exactly `position * rate` as long as the rate stays, running on
/// without a jump when it changes, and then easing back into step.
#[derive(Clone, Copy, Debug, Default)]
pub struct Locked {
    phase: f64,
    rate: f64,
    locked: bool,
    started: bool,
}

impl Locked {
    /// The phase (0..1) at `position` beats, `beats` after the last call; `rate` is in cycles per
    /// beat.
    pub fn run(&mut self, rate: f64, position: f64, beats: f64) -> f64 {
        self.follow(rate, (position + HAIR) * rate, beats)
    }

    /// The same for any phase to end up on, `goal`.
    pub fn follow(&mut self, rate: f64, goal: f64, beats: f64) -> f64 {
        let goal = goal.rem_euclid(1.0);
        if !std::mem::replace(&mut self.started, true) {
            self.locked = true;
            self.rate = rate;
        }
        let steady = rate == self.rate;
        self.rate = rate;
        self.locked &= steady;
        if self.locked {
            self.phase = goal;
            return goal;
        }
        let step = rate * beats;
        self.phase = (self.phase + step).rem_euclid(1.0);
        if steady {
            // At most half as fast again, or half as slow: heard as a push, not a jump.
            let mut error = goal - self.phase;
            error -= error.round();
            let most = 0.5 * step;
            if error.abs() <= most {
                self.phase = goal;
                self.locked = true;
            } else {
                self.phase = (self.phase + most.copysign(error)).rem_euclid(1.0);
            }
        }
        self.phase
    }

    pub fn is_locked(&self) -> bool {
        self.locked
    }

    /// Leaves the lock, for a change that is not one of the rate.
    pub fn unlock(&mut self) {
        self.locked = false;
    }
}

/// What a control step is about, for everything that moves in time.
#[derive(Clone, Copy, Debug)]
pub struct Time {
    /// Song position at the end of the step.
    pub beat: f64,
    /// Beats since the phrase started, at the end of the step.
    pub phrase: f64,
    /// Length of the step.
    pub beats: f64,
    pub seconds: f64,
    pub bpm: f64,
}

impl Time {
    /// The start of the step: a step of no length.
    pub fn start(&self) -> Self {
        Self { beat: self.beat - self.beats, phrase: self.phrase - self.beats, beats: 0.0, seconds: 0.0, ..*self }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Lfo {
    /// How far Rise has let it in, 0..=1.
    pub depth: f32,
    /// Cycles since the note, in the modes that count them.
    own: f64,
    song: Locked,
    age: f64,
    /// Where in the shape it is, for the editor.
    pub shown: f32,
}

impl Lfo {
    /// Its value at the end of the step; `p` are its parameters, in table order.
    pub fn advance(&mut self, time: &Time, p: &[f32], curve: &Compiled) -> f32 {
        let rate = if p[SYNC] >= 0.5 { 1.0 / RATE_BEATS[p[RATE] as usize] } else { f64::from(p[HZ]) * 60.0 / time.bpm };
        let mode = p[MODE] as usize;
        let offset = f64::from(p[PHASE]);
        self.own += rate * time.beats;
        self.age += time.seconds * 1000.0;
        // Kept running in every mode, so that switching finds it in step.
        let song = self.song.run(rate, time.beat, time.beats);
        let (x, cycles) = match mode {
            1 => ((song + offset).fract(), true),
            2 => ((self.own + offset).min(1.0), false),
            _ => ((self.own + offset + HAIR).fract(), true),
        };
        // Rounding to single precision can reach the end of the cycle: that is the next start.
        let x = if cycles && x as f32 >= 1.0 { 0.0 } else { x as f32 };
        self.shown = x;
        let rise = f64::from(p[RISE]);
        self.depth = if rise > 1.0 { (self.age / rise).min(1.0) as f32 } else { 1.0 };
        curve.eval(x, p[SMOOTH], cycles) * self.depth
    }
}
