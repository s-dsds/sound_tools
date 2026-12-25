//! Tools for units with one channel: resampling with both allpass chains of a half-band filter in
//! one register, cutting into pieces, and fading a unit in and out.

use crate::MAX_BLOCK;
use bass_fx::parts::{design, guard, out, Lin, Pair, STEEP, STEEP_WIDTH};

/// A half-band filter for one channel, with `2 P` allpasses. The two chains run side by side, so
/// it costs half of the stereo one in bass-fx, whose maths it shares.
#[derive(Clone)]
pub(crate) struct Half1<const P: usize> {
    c: [Pair; P],
    x: [Pair; P],
    y: [Pair; P],
}

impl<const P: usize> Half1<P> {
    pub fn new(coefs: &[f64]) -> Self {
        Self { c: std::array::from_fn(|i| Pair([coefs[2 * i], coefs[2 * i + 1]])), x: [Pair::ZERO; P], y: [Pair::ZERO; P] }
    }

    #[inline(always)]
    fn tick(&mut self, mut v: Pair) -> Pair {
        for i in 0..P {
            let y = (v - self.y[i]) * self.c[i] + self.x[i];
            self.x[i] = v;
            self.y[i] = y;
            v = y;
        }
        v
    }

    #[inline(always)]
    pub fn up(&mut self, x: f64) -> [f64; 2] {
        self.tick(Pair::of(x)).0
    }

    #[inline(always)]
    pub fn down(&mut self, x: [f64; 2]) -> f64 {
        let y = self.tick(Pair([x[1], x[0]])).0;
        (y[0] + y[1]) * 0.5
    }

    fn reset(&mut self) {
        self.x = [Pair::ZERO; P];
        self.y = [Pair::ZERO; P];
    }

    fn flush(&mut self) {
        self.x.iter_mut().chain(&mut self.y).for_each(Pair::flush);
    }
}

/// Up to twice the rate and down again.
#[derive(Clone)]
pub(crate) struct Over2 {
    up: Half1<4>,
    down: Half1<4>,
}

impl Over2 {
    pub fn new() -> Self {
        let half = Half1::new(&design::<STEEP>(STEEP_WIDTH));
        Self { up: half.clone(), down: half }
    }

    /// Runs `f` on both halves of a sample.
    #[inline(always)]
    pub fn tick(&mut self, x: f64, f: impl FnOnce([f64; 2]) -> [f64; 2]) -> f64 {
        self.down.down(f(self.up.up(x)))
    }

    pub fn flush(&mut self) {
        self.up.flush();
        self.down.flush();
    }

    pub fn reset(&mut self) {
        self.up.reset();
        self.down.reset();
    }
}

/// Up to four times the rate and down again.
#[derive(Clone)]
pub(crate) struct Over4 {
    outer: Over2,
    up: Half1<2>,
    down: Half1<2>,
}

impl Over4 {
    pub fn new() -> Self {
        // The second step has room: what it must stop is an octave away.
        let half = Half1::new(&design::<4>(0.26));
        Self { outer: Over2::new(), up: half.clone(), down: half }
    }

    pub fn up(&mut self, x: &[f32], four: &mut [f64]) {
        for (x, four) in x.iter().zip(four.chunks_exact_mut(4)) {
            let [a, b] = self.outer.up.up(f64::from(guard(*x)));
            four[..2].copy_from_slice(&self.up.up(a));
            four[2..].copy_from_slice(&self.up.up(b));
        }
        self.outer.up.flush();
        self.up.flush();
    }

    /// `level` is a gain on the way out.
    pub fn down(&mut self, four: &[f64], x: &mut [f32], mut level: Lin) {
        for (x, four) in x.iter_mut().zip(four.chunks_exact(4)) {
            let two = [self.down.down([four[0], four[1]]), self.down.down([four[2], four[3]])];
            *x = out(self.outer.down.down(two) * level.next());
        }
        self.outer.down.flush();
        self.down.flush();
    }

    pub fn reset(&mut self) {
        self.outer.reset();
        self.up.reset();
        self.down.reset();
    }
}

#[inline]
pub(crate) fn peak(x: &[f32]) -> f64 {
    f64::from(x.iter().fold(0.0f32, |m, v| m.max(v.abs())))
}

/// State that has died away, or broken, becomes 0.
#[inline]
pub(crate) fn flush(v: &mut f64) {
    if !(v.abs() > 1e-60 && v.is_finite()) {
        *v = 0.0;
    }
}

/// Decaying average: the share of the way gone in one step of a follower with this time constant.
#[inline]
pub(crate) fn rate(seconds: f64, sr: f64) -> f64 {
    1.0 - (-1.0 / (seconds.max(1e-6) * sr)).exp()
}

/// Reads a table of 11 values, one per tenth of a knob.
#[inline]
pub(crate) fn between(table: &[f64; 11], knob: f64) -> f64 {
    let at = 10.0 * knob.clamp(0.0, 1.0);
    let i = (at as usize).min(9);
    table[i] + (table[i + 1] - table[i]) * (at - i as f64)
}

/// The samples between two of the host's at four times the rate, worked on side by side: that is
/// what makes it affordable.
pub(crate) type Four = [f64; 4];

#[inline(always)]
pub(crate) fn each(x: Four, f: impl Fn(f64) -> f64) -> Four {
    let mut y = x;
    for y in &mut y {
        *y = f(*y);
    }
    y
}

/// How long a [`Switch`] takes, in seconds.
const SWITCH: f64 = 0.006;

/// Turns a unit on and off without a click. While it is off, the unit is not called at all.
#[derive(Clone, Copy, Debug)]
pub struct Switch {
    share: f64,
    step: f64,
    fresh: bool,
}

impl Switch {
    pub fn new(sample_rate: f64) -> Self {
        Self { share: 0.0, step: 1.0 / (SWITCH * sample_rate.max(8000.0)), fresh: true }
    }

    /// The next `mono` is a jump.
    pub fn reset(&mut self) {
        self.fresh = true;
    }

    /// Whether anything of the unit is heard.
    pub fn is_on(&self) -> bool {
        self.share > 0.0
    }

    /// Where the fade goes over the next `n` frames.
    fn fade(&mut self, on: bool, n: usize) -> (f64, f64) {
        let goal = f64::from(u8::from(on));
        if std::mem::take(&mut self.fresh) {
            self.share = goal;
        }
        let from = self.share;
        let step = self.step * n as f64;
        self.share = if on { (from + step).min(1.0) } else { (from - step).max(0.0) };
        (from, self.share)
    }

    /// `unit` gets pieces of at most [`MAX_BLOCK`] frames. Call `unit.reset()` before turning it on
    /// again if its old tail should not be heard.
    pub fn mono(&mut self, on: bool, x: &mut [f32], mut unit: impl FnMut(&mut [f32])) {
        for x in x.chunks_mut(MAX_BLOCK) {
            let (from, to) = self.fade(on, x.len());
            if from == 0.0 && to == 0.0 {
                continue;
            }
            let mut dry = [0.0f32; MAX_BLOCK];
            dry[..x.len()].copy_from_slice(x);
            unit(x);
            if from < 1.0 || to < 1.0 {
                let mut share = Lin::new(from, to, x.len());
                for (x, dry) in x.iter_mut().zip(dry) {
                    let dry = f64::from(guard(dry));
                    *x = out(dry + (f64::from(*x) - dry) * share.next());
                }
            }
        }
    }

    /// The same for a unit with two channels.
    pub fn stereo(&mut self, on: bool, l: &mut [f32], r: &mut [f32], mut unit: impl FnMut(&mut [f32], &mut [f32])) {
        bass_fx::parts::pieces(l, r, |l, r| {
            let (from, to) = self.fade(on, l.len());
            if from == 0.0 && to == 0.0 {
                return;
            }
            let mut dry = [Pair::ZERO; MAX_BLOCK];
            for ((dry, l), r) in dry.iter_mut().zip(l.iter()).zip(r.iter()) {
                *dry = Pair::new(guard(*l), guard(*r));
            }
            unit(l, r);
            if from < 1.0 || to < 1.0 {
                let mut share = Lin::new(from, to, l.len());
                for ((l, r), dry) in l.iter_mut().zip(r.iter_mut()).zip(dry) {
                    let y = dry + (Pair::new(*l, *r) - dry) * share.next();
                    (*l, *r) = (out(y.0[0]), out(y.0[1]));
                }
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn going_up_and_down_again_takes_as_long_as_the_amp_says() {
        let mut o = Over4::new();
        let w = std::f64::consts::TAU * 1000.0 / 48_000.0;
        let (mut re, mut im) = (0.0, 0.0);
        for block in 0..300 {
            let mut x: [f32; 64] = std::array::from_fn(|i| (w * (block * 64 + i) as f64).sin() as f32);
            let mut four = [0.0; 256];
            o.up(&x, &mut four);
            o.down(&four, &mut x, Lin::new(1.0, 1.0, 64));
            for (i, y) in x.iter().enumerate().filter(|_| block >= 150) {
                let (s, c) = (w * (block * 64 + i) as f64).sin_cos();
                (re, im) = (re + f64::from(*y) * s, im - f64::from(*y) * c);
            }
        }
        let late = im.atan2(re) / w;
        assert!((late - crate::Amp::LATENCY).abs() < 0.3, "{late} frames");
    }
}
