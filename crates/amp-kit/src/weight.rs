//! The bottom octave for big systems.
//!
//! It listens to the fundamental of the note that is playing (its pitch is told, not guessed) and
//! does two things in step with it: it lifts a fundamental that got lost on the way until it
//! carries the note again, and under higher notes it adds a quieter octave below, turning exactly
//! half as fast. Both follow the loudness of the note itself, so it never sounds like a second
//! bass.

use crate::mono::{flush, rate};
use crate::WeightSettings;
use bass_fx::parts::{clamp, guard, limit, out, peak_of, pieces, unit, Lin, Pair, Tail};
use std::f64::consts::{PI, TAU};

/// How sharply it listens: two rounds of this Q. Sharper would be late for the attack.
const Q: f64 = 1.5;
/// Share of the whole note a healthy fundamental has.
const HEALTHY: f64 = 0.85;

/// Low end that follows the note. Stereo, but what it adds is the same on both sides.
pub struct Weight {
    sr: f64,
    target: WeightSettings,
    now: Option<f64>,
    /// The fundamental as a turning vector, after the first and the second round.
    z: [[f64; 2]; 2],
    /// Direction of the octave below, so that it never flips.
    half: [f64; 2],
    /// Loudness of everything, and by how much the fundamental is being lifted.
    whole: f64,
    lift: f64,
    tail: Tail,
}

/// 0 up to `from`, 1 from `to` on (or the other way round), smooth between.
fn ramp(x: f64, from: f64, to: f64) -> f64 {
    let t = ((x - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

impl Weight {
    pub fn new(sample_rate: f64) -> Self {
        Self {
            sr: sample_rate.max(8000.0),
            target: WeightSettings::default(),
            now: None,
            z: [[0.0; 2]; 2],
            half: [1.0, 0.0],
            whole: 0.0,
            lift: 0.0,
            tail: Tail::new(),
        }
    }

    pub fn set(&mut self, settings: &WeightSettings) {
        self.target = *settings;
    }

    pub fn process(&mut self, l: &mut [f32], r: &mut [f32]) {
        pieces(l, r, |l, r| self.block(l, r));
    }

    fn block(&mut self, l: &mut [f32], r: &mut [f32]) {
        let n = l.len();
        let pitch = clamp(self.target.pitch, 0.0, 2000.0);
        let to = if pitch < 15.0 { 0.0 } else { unit(self.target.amount) };
        let from = self.now.replace(to).unwrap_or(to);
        let input = peak_of(l, r);
        if from == 0.0 && to == 0.0 {
            self.z = [[0.0; 2]; 2];
            (self.whole, self.lift) = (0.0, 0.0);
            for v in l.iter_mut().chain(r.iter_mut()) {
                *v = guard(*v);
            }
            self.tail.feed(input, n);
            return;
        }
        let mut amount = Lin::new(from, to, n);
        let hz = pitch.max(15.0);
        let keep = (-PI * hz / (Q * self.sr)).exp();
        let (sin, cos) = (TAU * hz / self.sr).sin_cos();
        let turn = [keep * cos, keep * sin];
        // A fundamental above 200 Hz is not low end, and an octave under 27 Hz is only movement.
        let lifted = 1.0 - ramp(hz, 110.0, 220.0);
        let under = 0.5 * ramp(hz, 54.0, 76.0) * (1.0 - 0.6 * ramp(hz, 130.0, 260.0));
        let (rise, fall) = (rate(0.004, self.sr), rate(0.12, self.sr));
        let settle = rate(0.03, self.sr);
        for (l, r) in l.iter_mut().zip(r.iter_mut()) {
            let x = Pair::new(guard(*l), guard(*r));
            let mid = 0.5 * (x.0[0] + x.0[1]);
            let level = mid.abs();
            self.whole += (level - self.whole) * if level > self.whole { rise } else { fall };
            let mut feed = [2.0 * mid, 0.0];
            for z in &mut self.z {
                *z = [
                    z[0] * turn[0] - z[1] * turn[1] + feed[0] * (1.0 - keep),
                    z[0] * turn[1] + z[1] * turn[0] + feed[1] * (1.0 - keep),
                ];
                feed = *z;
            }
            let [re, im] = feed;
            let size = (re * re + im * im).sqrt();
            let missing = limit(HEALTHY * self.whole / (size + 1e-6) - 1.0, 2.0);
            self.lift += (if missing > 0.0 { missing } else { 0.0 } - self.lift) * settle;
            // The square root of a turning vector turns half as fast; of its two answers the one
            // nearer to the last.
            if size > 1e-9 {
                let root = [(0.5 * (1.0 + re / size)).max(0.0).sqrt(), (0.5 * (1.0 - re / size)).max(0.0).sqrt() * im.signum()];
                let same = root[0] * self.half[0] + root[1] * self.half[1] >= 0.0;
                self.half = if same { root } else { [-root[0], -root[1]] };
            }
            let lift = self.lift * lifted;
            let more = re * lift + size * (1.0 + lift) * under * self.half[0];
            let y = x + Pair::of(more * amount.next());
            (*l, *r) = (out(y.0[0]), out(y.0[1]));
        }
        self.z.iter_mut().flatten().for_each(flush);
        flush(&mut self.whole);
        flush(&mut self.lift);
        self.tail.feed(input.max(peak_of(l, r)), n);
    }

    pub fn reset(&mut self) {
        self.now = None;
        self.z = [[0.0; 2]; 2];
        self.half = [1.0, 0.0];
        (self.whole, self.lift) = (0.0, 0.0);
        self.tail = Tail::new();
    }

    pub fn idle(&self) -> bool {
        self.tail.over((0.1 * self.sr) as usize)
    }
}
