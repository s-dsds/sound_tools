//! The ways of bending a wave while it is read.
//!
//! Each warp turns the phase of the note into the phase the table is read at, and says how fast
//! that moves, so the read can pick a band-limited level. Where a warp makes the wave jump, the
//! jump is rounded over the two samples around it (polyBLEP). At amount 0 every warp is exactly
//! the plain wave, and what it does grows continuously from there.

use crate::table::{wrap, FramePos, Wavetable};
use std::f32::consts::{FRAC_PI_2, TAU};

/// Same order as the labels of the synth's "Warp" parameter.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
#[repr(u8)]
pub enum Warp {
    #[default]
    Off,
    /// The wave restarts with the note while it runs up to 16 times faster.
    Sync,
    /// The same, but gliding into the restart instead of jumping.
    SoftSync,
    /// Leans the wave toward its start.
    BendPlus,
    /// Leans the wave toward its end.
    BendMinus,
    /// Leans both halves toward the middle.
    BendBoth,
    /// Reads the wave faster, then is silent until the next cycle.
    Pwm,
    /// Moves the middle of the wave toward its start, as the phase distortion synths did.
    Asym,
    /// Turns the second half around, until it mirrors the first.
    Mirror,
    /// Squeezes the wave with a sine, past the point where it reads backwards.
    Squeeze,
    /// Folds peaks back down.
    Fold,
    /// Reads the wave in steps, 3 per cycle at most.
    Quantize,
    /// The copy's own output pushes its phase.
    Feedback,
    /// A burst per cycle, whose colour does not follow the pitch of the note.
    Formant,
}

impl Warp {
    pub const ALL: [Warp; 14] = [
        Warp::Off,
        Warp::Sync,
        Warp::SoftSync,
        Warp::BendPlus,
        Warp::BendMinus,
        Warp::BendBoth,
        Warp::Pwm,
        Warp::Asym,
        Warp::Mirror,
        Warp::Squeeze,
        Warp::Fold,
        Warp::Quantize,
        Warp::Feedback,
        Warp::Formant,
    ];

    /// By position in the list; anything beyond it is `Off`.
    pub fn from_index(index: usize) -> Self {
        Self::ALL.get(index).copied().unwrap_or(Warp::Off)
    }

    /// The two numbers the per-sample code works with. They, not the amount, are ramped inside a
    /// block. `speed` is the note's in cycles per sample, `hz` the same in Hz.
    pub(crate) fn params(self, amount: f32, hz: f32, speed: f32) -> [f32; 2] {
        let a = amount;
        // On high notes a wave that runs this many times faster is a sine near the top of hearing;
        // beyond that there is nothing left to play.
        let most = (0.2 / speed.max(1e-6)).max(1.0);
        match self {
            Warp::Off => [0.0; 2],
            // Exponential, so an even movement of the amount is an even glide of the wave's pitch.
            Warp::Sync | Warp::SoftSync => [(4.0 * a).exp2().min(most), 0.0],
            Warp::BendPlus => [(-4.8 * a).exp2(), 0.0],
            Warp::BendMinus | Warp::BendBoth => [(4.8 * a).exp2(), 0.0],
            Warp::Pwm => {
                let width = (-4.6 * a).exp2();
                // Short waves carry little energy; give some of it back.
                [1.0 / width, width.powf(-0.25)]
            }
            Warp::Asym => [0.5 * (-4.6 * a).exp2(), 0.0],
            Warp::Mirror => [a, 0.0],
            Warp::Squeeze => [0.8 * a, 0.0],
            Warp::Fold => [1.0 + 8.0 * a * a.sqrt(), (8.0 * a).min(1.0)],
            Warp::Quantize => {
                let steps = (8.0 - 6.4 * a).exp2();
                // Steps shorter than two samples would only alias.
                let room = ((0.5 - steps * speed) * 4.0).clamp(0.0, 1.0);
                [steps, (8.0 * a).min(1.0) * room]
            }
            Warp::Feedback => [0.38 * a, 0.0],
            Warp::Formant => {
                let fixed = (4.0 * a).min(1.0);
                // From the note's own pitch to a fixed 55 Hz, then up 4.5 octaves.
                let ratio = (hz.max(1.0) / 55.0).powf(-fixed) * (4.5 * a).exp2();
                [ratio.clamp(0.25, 64.0).min(most), fixed]
            }
        }
    }
}

/// What a sample of one copy depends on.
#[derive(Clone, Copy)]
pub(crate) struct Tap<'a> {
    pub table: &'a Wavetable,
    pub at: FramePos,
    /// Phase of the note, 0..=1.
    pub x: f32,
    /// How fast it moves, in cycles per sample; negative while FM turns it around.
    pub v: f32,
    /// The speed the harmonics are chosen for, if not `v`: 0, or for the clean quality one that
    /// does not follow every turn of the modulator.
    pub fast: f32,
}

impl Tap<'_> {
    #[inline(always)]
    fn read(&self, phase: f32, slope: f32) -> f32 {
        let speed = if self.fast > 0.0 { self.fast } else { self.v };
        self.table.read(self.at, phase, speed * slope)
    }

    /// The correction for a jump `distance` cycles away, whose far side is `rise` above this one.
    /// It is a function of where the phase is, not of when it got there, so it works the same
    /// forwards and backwards.
    #[inline(always)]
    fn jump(&self, distance: f32, rise: f32) -> f32 {
        let t = distance / self.v.abs().max(1e-9);
        if t >= 1.0 {
            return 0.0;
        }
        let u = 1.0 - t.max(0.0);
        0.5 * u * u * rise
    }

    /// The correction for the restart of the wave, which jumps from `end` to `start`.
    #[inline(always)]
    fn restart(&self, values: impl Fn() -> (f32, f32)) -> f32 {
        let v = self.v.abs();
        if self.x >= v && self.x <= 1.0 - v {
            return 0.0;
        }
        let (end, start) = values();
        if self.x < 0.5 {
            self.jump(self.x, end - start)
        } else {
            self.jump(1.0 - self.x, start - end)
        }
    }

    /// One sample of warp number `W` with its two parameters; `fed` is the copy's recent output.
    #[inline(always)]
    pub fn sample<const W: u8>(&self, a: f32, b: f32, fed: [f32; 2]) -> f32 {
        let x = self.x;
        match Warp::ALL[W as usize] {
            Warp::Off => self.read(x, 1.0),
            Warp::Sync => self.read(x * a, a) + self.restart(|| (self.read(a, a), self.read(0.0, a))),
            Warp::SoftSync => {
                let y = self.read(x * a, a);
                if x <= 0.5 {
                    return y;
                }
                // Glide into the run that arrives at the start of the wave on time.
                let u = 2.0 * x - 1.0;
                let mix = u * u * (3.0 - 2.0 * u);
                y + (self.read((x - 1.0) * a, a) - y) * mix
            }
            Warp::BendPlus | Warp::BendMinus => {
                let (q, slope) = lean(x, a);
                self.read(q, slope)
            }
            Warp::BendBoth => {
                let (q, slope) = if x < 0.5 { lean(2.0 * x, 1.0 / a) } else { lean(2.0 * x - 1.0, a) };
                self.read(if x < 0.5 { 0.5 * q } else { 0.5 + 0.5 * q }, slope)
            }
            Warp::Pwm => self.gated(a) * b,
            Warp::Asym => {
                if x < a {
                    self.read(x * 0.5 / a, 0.5 / a)
                } else {
                    let slope = 0.5 / (1.0 - a);
                    self.read(0.5 + (x - a) * slope, slope)
                }
            }
            Warp::Mirror => {
                let y = if x < 0.5 { self.read(x * (1.0 + a), 1.0 + a) } else { self.read(x + a * (2.0 - 3.0 * x), 1.0 - 3.0 * a) };
                y + self.restart(|| (self.read(1.0 - a, 1.0 - 3.0 * a), self.read(0.0, 1.0 + a)))
            }
            Warp::Squeeze => {
                let slope = 1.0 + TAU * a * rough_cos_cycles(x);
                self.read(x + a * sin_cycles(x), slope)
            }
            Warp::Fold => {
                let y = self.read(x, 1.0 + (a - 1.0) * 0.3);
                y + (sin_cycles(y * a * 0.25) - y) * b
            }
            Warp::Quantize => self.stepped(a, b),
            Warp::Feedback => {
                let push = a * 0.5 * (fed[0] + fed[1]);
                let slope = 1.0 + a * (fed[0] - fed[1]) / self.v.abs().max(1e-6);
                self.read(x + push, slope)
            }
            Warp::Formant => {
                let y = self.read(x * a, a);
                // A quick rise and a longer fall, like a mouth's answer to each pulse of the voice.
                let rise = (x * 8.0).min(1.0);
                let fall = 1.0 - x;
                let burst = 1.9 * rise * rise * (3.0 - 2.0 * rise) * fall * fall * (1.0 + 2.0 * x);
                let whole = 1.0 - b;
                let restart = if whole > 0.0 { whole * self.restart(|| (self.read(a, a), self.read(0.0, a))) } else { 0.0 };
                y * (whole + b * burst) + restart
            }
        }
    }

    /// "Fold" as its average since the sample before, whose value before folding is `last`. Both
    /// it and the wave it is mixed with come half a sample late.
    #[inline(always)]
    pub fn fold(&self, a: f32, b: f32, last: &mut f32) -> f32 {
        let y = self.read(self.x, 1.0 + (a - 1.0) * 0.3);
        let was = std::mem::replace(last, y);
        let middle = 0.5 * (y + was);
        // The average of a sine is the sine in the middle, made smaller by the distance.
        let half = 0.5 * TAU * (y - was) * a * 0.25;
        let smaller = if half.abs() < 0.03 { 1.0 - half * half * (1.0 / 6.0) } else { half.sin() / half };
        middle + (sin_cycles(middle * a * 0.25) * smaller - middle) * b
    }

    /// The wave `fast` times faster, then silence for the rest of the cycle.
    #[inline(always)]
    fn gated(&self, fast: f32) -> f32 {
        let x = self.x;
        let end = 1.0 / fast;
        let y = if x < end { self.read(x * fast, fast) } else { 0.0 };
        let v = self.v.abs();
        // From the two edges, the start being the one of this cycle or of the next.
        let from_start = if x < 0.5 { x } else { x - 1.0 };
        let from_end = x - end;
        let from_end = if from_end < -0.5 { from_end + 1.0 } else { from_end };
        if fast <= 1.0 || (from_start.abs() >= v && from_end.abs() >= v) {
            return y;
        }
        // At both edges the wave has the same value, and the same slope: in a saw the steepest it
        // has. So the corner is rounded as well as the jump (polyBLEP and polyBLAMP).
        let value = self.read(0.0, fast);
        let slope = self.read(0.5 * v * fast, fast) - self.read(-0.5 * v * fast, fast);
        let edge = |distance: f32| {
            let u = 1.0 - (distance.abs() / v.max(1e-9)).min(1.0);
            let jump = if distance < 0.0 { value } else { -value };
            u * u * (0.5 * jump + slope * u * (1.0 / 6.0))
        };
        y + edge(from_start) - edge(from_end)
    }

    /// The wave read in `steps` steps per cycle, mixed in by `mix` (of the phase, not the sound).
    #[inline(always)]
    fn stepped(&self, steps: f32, mix: f32) -> f32 {
        let x = self.x;
        let k = (x * steps) as i32 as f32;
        // The middle of a step, so the wave does not move sideways.
        let hold = |k: f32| (k + 0.5) / steps;
        let y = self.read(x + mix * (hold(k) - x), 1.0);
        let (low, high) = (k / steps, ((k + 1.0) / steps).min(1.0));
        let v = self.v.abs();
        let mut out = y;
        // The value on the other side of an edge, at the edge itself: `turn` is the edge's place
        // seen from there, 1 instead of 0 for the start of the cycle.
        let beyond = |turn: f32, k: f32| self.read(turn + mix * (hold(k) - turn), 1.0);
        if x - low < v {
            let here = beyond(low, k);
            let there = if k < 0.5 { beyond(1.0, (steps - 1e-3) as i32 as f32) } else { beyond(low, k - 1.0) };
            out += self.jump(x - low, there - here);
        }
        if high - x < v {
            let here = beyond(high, k);
            let there = if high >= 1.0 { beyond(0.0, 0.0) } else { beyond(high, k + 1.0) };
            out += self.jump(high - x, there - here);
        }
        out
    }
}

/// Runs from 0 to 1 with slope `1 / k` at the start and `k` at the end; also gives the slope.
#[inline(always)]
fn lean(x: f32, k: f32) -> (f32, f32) {
    let d = 1.0 / (x + (1.0 - x) * k);
    (x * d, k * d * d)
}

/// `sin(2 pi x)`, good to about 1e-5.
#[inline(always)]
pub(crate) fn sin_cycles(x: f32) -> f32 {
    let x = wrap(x + 0.25);
    // Now a cosine turned by half: fold to a quarter turn either side of 0.
    let y = 0.5 - (2.0 * x - 1.0).abs();
    let s = y * 2.0 * FRAC_PI_2;
    let s2 = s * s;
    s * (1.0 - s2 * (1.0 / 6.0 - s2 * (1.0 / 120.0 - s2 * (1.0 / 5040.0 - s2 / 362_880.0))))
}

/// `cos(2 pi x)` for `x` 0..=1, within 0.02.
#[inline(always)]
fn rough_cos_cycles(x: f32) -> f32 {
    let y = 0.5 - 2.0 * (x - 0.5).abs();
    -y * (3.0 - 4.0 * y * y)
}
