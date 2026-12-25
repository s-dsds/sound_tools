//! Tremolo as in the amps: a lamp that glows up faster than it dies, down to a chopper.

use crate::TremSettings;
use bass_fx::parts::{clamp, guard, limit, out, peak_of, pieces, unit, Lin, Pair, Tail};
use std::f64::consts::TAU;

/// Frames between new gains, counted by the unit itself.
const GRID: usize = 8;

/// Stereo tremolo.
pub struct Trem {
    sr: f64,
    target: TremSettings,
    /// Depth and shape on their way.
    now: Option<[f64; 2]>,
    phase: f64,
    /// How far the phase still has to be moved to be in time.
    owed: f64,
    gain: Lin,
    was: f64,
    left: usize,
    tail: Tail,
}

/// Loudness of a pulse, 0..=1, at `phase` 0..1: loudest at 0.
fn pulse(phase: f64, shape: f64) -> f64 {
    // The lamp leans: it is bright a little longer than it is dark.
    let turn = (TAU * phase).cos();
    let smooth = 0.5 + 0.5 * turn;
    let smooth = smooth * (1.25 - 0.25 * smooth);
    // Steeper and steeper around the middle, ending on ramps of about 3 ms at 5 Hz.
    let steep = 1.0 + 30.0 * shape * shape * shape;
    let chopped = 0.5 + 0.5 * limit(turn * steep, 1.0) * (1.5 - 0.5 * limit(turn * steep, 1.0).powi(2));
    smooth + (chopped - smooth) * (3.0 * shape).min(1.0)
}

/// What goes missing in the dips comes back as a little loudness.
fn gain(phase: f64, depth: f64, shape: f64) -> f64 {
    (1.0 - depth * (1.0 - pulse(phase, shape))) * (1.0 + 0.3 * depth)
}

impl Trem {
    pub fn new(sample_rate: f64) -> Self {
        Self {
            sr: sample_rate.max(8000.0),
            target: TremSettings::default(),
            now: None,
            phase: 0.0,
            owed: 0.0,
            gain: Lin::STILL,
            was: 1.0,
            left: 0,
            tail: Tail::new(),
        }
    }

    pub fn set(&mut self, settings: &TremSettings) {
        self.target = *settings;
    }

    /// Where in its pulse (0..1, 0 is loudest) it should be right now, to stay locked to a song.
    /// It gets there within a few hundredths of a second, without a jump. Call it as often as you
    /// like.
    pub fn align(&mut self, phase: f64) {
        if phase.is_finite() {
            let off = (phase - self.phase).rem_euclid(1.0);
            self.owed = if off > 0.5 { off - 1.0 } else { off };
        }
    }

    pub fn process(&mut self, l: &mut [f32], r: &mut [f32]) {
        pieces(l, r, |l, r| self.block(l, r));
    }

    fn block(&mut self, l: &mut [f32], r: &mut [f32]) {
        let n = l.len();
        let to = [unit(self.target.depth), unit(self.target.shape)];
        let fresh = self.now.is_none();
        let from = self.now.replace(to).unwrap_or(to);
        let mut glide = [0, 1].map(|i| Lin::new(from[i], to[i], n));
        if fresh {
            self.phase = (self.phase + self.owed).rem_euclid(1.0);
            self.owed = 0.0;
            self.was = gain(self.phase, to[0], to[1]);
            self.left = 0;
        }
        let step = clamp(self.target.hz, 0.05, 40.0) * GRID as f64 / self.sr;
        let catch = crate::mono::rate(0.02, self.sr / GRID as f64);
        let input = peak_of(l, r);
        for (l, r) in l.iter_mut().zip(r.iter_mut()) {
            let [depth, shape] = glide.each_mut().map(Lin::next);
            if self.left == 0 {
                self.left = GRID;
                let moved = self.owed * catch;
                self.owed -= moved;
                self.phase = (self.phase + step + moved).rem_euclid(1.0);
                let to = gain(self.phase, depth, shape);
                self.gain = Lin::new(self.was, to, GRID);
                self.was = to;
            }
            self.left -= 1;
            let y = Pair::new(guard(*l), guard(*r)) * self.gain.next();
            (*l, *r) = (out(y.0[0]), out(y.0[1]));
        }
        self.tail.feed(input, n);
    }

    /// Also puts the pulse back to its loudest.
    pub fn reset(&mut self) {
        self.now = None;
        self.phase = 0.0;
        self.owed = 0.0;
        self.gain = Lin::STILL;
        self.was = 1.0;
        self.left = 0;
        self.tail = Tail::new();
    }

    pub fn idle(&self) -> bool {
        self.tail.over(0)
    }
}
