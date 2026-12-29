//! Oscillators that stay clean however high they climb.
//!
//! A saw is drawn as if there were no sample rate, and at each of its jumps the difference between a jump
//! and the same jump without its inaudible part is added from a table. The difference begins before the
//! jump, so everything comes out [`DELAY`] frames late, sines too.

use std::f64::consts::{PI, TAU};
use std::sync::OnceLock;

/// Frames a correction covers.
const TAPS: usize = 32;
/// Frames the oscillators are late.
pub const DELAY: usize = TAPS / 2;
const PHASES: usize = 128;
/// The highest pitch, in turns per frame.
const HIGHEST: f64 = 0.24;
/// Room for what is still to come; a power of two.
const ROOM: usize = 64;

type Rows = Vec<[f64; TAPS]>;

/// The rest of the power series of the modified Bessel function a Kaiser window is made of.
fn bessel(x: f64) -> f64 {
    let (mut sum, mut term) = (1.0, 1.0);
    for k in 1..40 {
        term *= (0.5 * x / f64::from(k)).powi(2);
        sum += term;
    }
    sum
}

/// What to add around a jump of 1, by the part of a frame since the jump.
fn table() -> &'static Rows {
    static TABLE: OnceLock<Rows> = OnceLock::new();
    TABLE.get_or_init(|| {
        const FINE: usize = 16;
        /// Half way down here, in turns per frame: 20 kHz passes, and what folds back lies over it.
        const CUT: f64 = 0.495;
        const WINDOW: f64 = 9.0;
        let half = DELAY as f64;
        let kernel = |t: f64| {
            let x = 2.0 * CUT * t;
            let sinc = if x.abs() < 1e-9 { 1.0 } else { (PI * x).sin() / (PI * x) };
            sinc * bessel(WINDOW * (1.0 - (t / half).powi(2)).max(0.0).sqrt())
        };
        let points = TAPS * PHASES;
        let dt = 1.0 / (PHASES * FINE) as f64;
        let mut steps = vec![0.0; points + 1];
        for i in 0..points {
            let area: f64 = (0..FINE).map(|k| kernel(((i * FINE + k) as f64 + 0.5) * dt - half)).sum();
            steps[i + 1] = steps[i] + area;
        }
        let total = steps[points];
        let at = |row: usize, k: usize| steps[k * PHASES + row] / total - if k >= DELAY { 1.0 } else { 0.0 };
        (0..=PHASES).map(|row| std::array::from_fn(|k| at(row, k))).collect()
    })
}

/// Builds the table, so that the audio thread never has to.
pub fn prepare() {
    table();
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Wave {
    #[default]
    Saw,
    Square,
    Sine,
}

impl Wave {
    pub const ALL: [Wave; 3] = [Wave::Saw, Wave::Square, Wave::Sine];
}

/// Up to seven oscillators into two sides.
#[derive(Clone)]
pub struct Bank {
    table: &'static Rows,
    phase: [f64; Self::MOST],
    /// Left and right, from `at` on.
    ahead: [[f64; 2]; ROOM],
    at: usize,
}

impl Bank {
    pub const MOST: usize = 7;

    pub fn new() -> Self {
        Self { table: table(), phase: [0.0; Self::MOST], ahead: [[0.0; 2]; ROOM], at: 0 }
    }

    pub fn start(&mut self, phases: [f64; Self::MOST]) {
        (self.phase, self.ahead, self.at) = (phases.map(|p| p.rem_euclid(1.0)), [[0.0; 2]; ROOM], 0);
    }

    fn jump(&mut self, since: f64, size: f64, gain: [f64; 2]) {
        let at = since.clamp(0.0, 1.0) * PHASES as f64;
        let row = (at as usize).min(PHASES - 1);
        let part = at - row as f64;
        let table = self.table;
        for (k, (a, b)) in table[row].iter().zip(&table[row + 1]).enumerate() {
            let v = size * (a + (b - a) * part);
            let out = &mut self.ahead[(self.at + k) % ROOM];
            out[0] += v * gain[0];
            out[1] += v * gain[1];
        }
    }

    /// Adds one frame of oscillator `n`, `turn` turns further on.
    #[inline]
    pub fn add(&mut self, n: usize, wave: Wave, turn: f64, gain: [f64; 2]) {
        let turn = turn.clamp(0.0, HIGHEST);
        let before = self.phase[n];
        let mut phase = before + turn;
        let value = match wave {
            Wave::Sine => (TAU * phase).sin(),
            Wave::Saw => {
                if phase >= 1.0 {
                    self.jump((phase - 1.0) / turn, -2.0, gain);
                }
                2.0 * (phase - phase.floor()) - 1.0
            }
            Wave::Square => {
                if before < 0.5 && phase >= 0.5 {
                    self.jump((phase - 0.5) / turn, -2.0, gain);
                }
                if phase >= 1.0 {
                    self.jump((phase - 1.0) / turn, 2.0, gain);
                }
                if phase - phase.floor() < 0.5 { 1.0 } else { -1.0 }
            }
        };
        phase -= phase.floor();
        self.phase[n] = phase;
        let out = &mut self.ahead[(self.at + DELAY) % ROOM];
        out[0] += value * gain[0];
        out[1] += value * gain[1];
    }

    /// The frame all have been added to.
    #[inline]
    pub fn next(&mut self) -> [f64; 2] {
        let out = std::mem::take(&mut self.ahead[self.at]);
        self.at = (self.at + 1) % ROOM;
        out
    }
}

impl Default for Bank {
    fn default() -> Self {
        Self::new()
    }
}
