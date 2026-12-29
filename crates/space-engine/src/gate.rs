//! What follows the input: when something begins, how the gate answers, and how far the tail steps back while
//! the input sounds.

use dsp_kit::smooth::coef;
use std::f64::consts::PI;

/// Seconds of the two means that are compared, and how much the quick one must be over the slow one.
const QUICK: f64 = 0.001;
const SLOW: [f64; 2] = [0.03, 0.06];
const OVER: f64 = 2.0;
/// Nothing under this level opens the gate (-50 dBFS).
const LEAST: f64 = 0.003;
/// Seconds after a beginning in which there is no other.
const DEAF: f64 = 0.08;
/// Seconds the gate takes to open.
const OPEN: f64 = 0.001;

/// Finds where sounds begin, whatever their level or length.
pub struct Onset {
    quick: f64,
    slow: f64,
    steps: [f64; 3],
    deaf: usize,
    left: usize,
}

impl Onset {
    pub fn new(sr: f64) -> Self {
        Self { quick: 0.0, slow: 0.0, steps: [coef(QUICK, sr), coef(SLOW[0], sr), coef(SLOW[1], sr)], deaf: (DEAF * sr) as usize, left: 0 }
    }

    pub fn clear(&mut self) {
        (self.quick, self.slow, self.left) = (0.0, 0.0, 0);
    }

    #[inline]
    fn step(&mut self, x: f64) -> bool {
        self.quick += (x - self.quick) * self.steps[0];
        self.slow += (x - self.slow) * self.steps[if x > self.slow { 1 } else { 2 }];
        self.left = self.left.saturating_sub(1);
        let begins = self.left == 0 && self.quick > LEAST && self.quick > OVER * self.slow;
        if begins {
            self.left = self.deaf;
        }
        begins
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum State {
    Shut,
    Open { left: usize },
    Closing { from: f64, done: usize },
}

/// Opens at every beginning, for a time.
pub struct Gate {
    sr: f64,
    onset: Onset,
    state: State,
    gain: f64,
    on: bool,
    time: usize,
    fall: usize,
}

impl Gate {
    pub fn new(sr: f64) -> Self {
        Self { sr, onset: Onset::new(sr), state: State::Shut, gain: 1.0, on: false, time: 1, fall: 1 }
    }

    pub fn snap(&mut self, on: bool) {
        self.onset.clear();
        self.state = State::Shut;
        (self.on, self.gain) = (on, if on { 0.0 } else { 1.0 });
    }

    /// The next grid begins: the settings, in seconds.
    pub fn tick(&mut self, on: bool, time: f64, fall: f64) {
        self.on = on;
        (self.time, self.fall) = ((time * self.sr) as usize, ((fall * self.sr) as usize).max(1));
    }

    /// Nothing of the tail can be heard, and nothing is to come of it.
    pub fn shut(&self) -> bool {
        self.on && self.gain == 0.0 && self.state == State::Shut
    }

    pub fn now(&self) -> f64 {
        self.gain
    }

    /// The gain for a frame in which the input is this loud.
    #[inline]
    pub fn step(&mut self, x: f64) -> f64 {
        let rise = 1.0 / (OPEN * self.sr);
        if self.onset.step(x) {
            self.state = State::Open { left: self.time };
        }
        if !self.on {
            self.state = State::Shut;
            self.gain = (self.gain + rise).min(1.0);
            return self.gain;
        }
        match &mut self.state {
            State::Open { left } => {
                self.gain = (self.gain + rise).min(1.0);
                *left = left.saturating_sub(1);
                if *left == 0 {
                    self.state = State::Closing { from: self.gain, done: 0 };
                }
            }
            State::Closing { from, done } => {
                *done += 1;
                if *done >= self.fall {
                    (self.gain, self.state) = (0.0, State::Shut);
                } else {
                    self.gain = *from * 0.5 * (1.0 + (PI * *done as f64 / self.fall as f64).cos());
                }
            }
            // The gate was only now switched on.
            State::Shut => self.gain = (self.gain - 0.2 * rise).max(0.0),
        }
        self.gain
    }
}

/// How far the tail steps back, 0 to 1: all the way while the input is about as loud as it was of late, not at
/// all once it is well under that. So the level of the send does not matter.
pub struct Duck {
    level: f64,
    steps: [f64; 2],
    /// The highest level of late, dB, and how much it forgets in a grid.
    of_late: f64,
    forget: f64,
}

/// Seconds to follow a rise and a fall.
const FOLLOW: [f64; 2] = [0.005, 0.2];
/// dB under the level of late where stepping back begins to end, and where it has ended.
const NEAR: f64 = 4.0;
const FAR: f64 = 16.0;
/// Under this level nothing steps back, dB.
const FLOOR: f64 = -60.0;

impl Duck {
    pub fn new(sr: f64) -> Self {
        // The highest level is forgotten by 6 dB in a second.
        Self { level: 0.0, steps: FOLLOW.map(|s| coef(s, sr)), of_late: FLOOR, forget: 6.0 * crate::GRID as f64 / sr }
    }

    pub fn clear(&mut self) {
        (self.level, self.of_late) = (0.0, FLOOR);
    }

    #[inline]
    pub fn hear(&mut self, x: f64) {
        self.level += (x - self.level) * self.steps[usize::from(x < self.level)];
        if self.level < 1e-12 {
            self.level = 0.0;
        }
    }

    pub fn tick(&mut self) -> f64 {
        let level = crate::db(self.level);
        self.of_late = (self.of_late - self.forget).max(level).max(FLOOR);
        if level < FLOOR {
            return 0.0;
        }
        let part = ((level - self.of_late + FAR) / (FAR - NEAR)).clamp(0.0, 1.0);
        part * part * (3.0 - 2.0 * part)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_beat_is_found_once_for_each_blow_at_any_level() {
        for level in [1.0, 0.1, 0.02] {
            let mut onset = Onset::new(48_000.0);
            let mut found = Vec::new();
            for i in 0..96_000usize {
                let t = (i % 12_000) as f64 / 48_000.0;
                let x = level * (-t * 25.0).exp() * (2.0 * PI * 190.0 * t).sin().abs();
                if onset.step(x) {
                    found.push(i);
                }
            }
            assert_eq!(found.len(), 8, "{level}: {found:?}");
            assert!(found.iter().all(|i| i % 12_000 < 100), "{found:?}");
        }
    }

    #[test]
    fn a_held_note_begins_once() {
        for hz in [45.0, 60.0, 200.0, 3000.0] {
            let mut onset = Onset::new(48_000.0);
            let count = (0..96_000).filter(|i| onset.step((2.0 * PI * hz * f64::from(*i) / 48_000.0).sin().abs())).count();
            assert_eq!(count, 1, "{hz} Hz");
        }
    }

    #[test]
    fn the_gate_stays_open_for_its_time_and_closes_in_its_fall() {
        let mut gate = Gate::new(48_000.0);
        gate.snap(true);
        gate.tick(true, 0.2, 0.04);
        let gains: Vec<f64> = (0..24_000).map(|i| gate.step(if i < 480 { 0.5 } else { 0.0 })).collect();
        let open = gains.iter().filter(|g| **g > 0.99).count() as f64 / 48.0;
        assert!((open - 200.0).abs() < 5.0, "{open} ms");
        let end = gains.iter().rposition(|g| *g > 0.0).unwrap() as f64 / 48.0;
        assert!((end - 240.0).abs() < 3.0, "{end} ms");
        assert!(gate.shut());
    }
}
