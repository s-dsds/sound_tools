//! Distortion: nine ways to break up, at four times the sample rate.
//!
//! The dry sound takes the same way up and down as the wet one, so the two are always in phase
//! and Mix never hollows anything out.

use crate::half::{Half, STEEP, STEEP_WIDTH};
use crate::tools::{clamp, db, floor, guard, limit, out, peak_of, pieces, soft, unit, Lin, Pair, Tail};
use crate::{DistKind, DistSettings, MAX_BLOCK};
use std::array::from_fn;

const OVER: usize = 4;
/// Where the tone control tips over.
const TONE_HZ: f64 = 700.0;

#[derive(Clone, Copy)]
struct Sound {
    gain: f64,
    offset: f64,
    /// 0..=1, for the kinds that do more than clip.
    drive: f64,
    makeup: f64,
    low: f64,
    high: f64,
    mix: f64,
    /// Tuning of the low cut, and how much of it is in: nothing at 20 Hz, all from 25 Hz.
    cut: f64,
    thin: f64,
}

/// How the curve of a kind maps one sample.
#[inline(always)]
fn curve(kind: DistKind, x: f64, drive: f64) -> f64 {
    match kind {
        DistKind::Tube => {
            // Leans to one side as it gets louder: even harmonics first, then a wide knee.
            let t = x + 0.35 * x * x / (1.0 + x.abs());
            t / (1.0 + t * t).sqrt()
        }
        DistKind::SoftClip => soft(x),
        DistKind::HardClip => limit(x, 1.0),
        DistKind::Diode => {
            if x > 0.0 {
                soft(x)
            } else {
                0.3 * soft(x / 0.3)
            }
        }
        DistKind::Foldback => fold(x),
        DistKind::SineFold => {
            // sin(pi/2 x), folded first so that a short series does.
            let t = fold(x);
            let q = t * t;
            t * (1.570_796_3 - q * (0.645_963_7 - q * (0.079_688_5 - q * 0.004_521_5)))
        }
        DistKind::Rectify => {
            let y = soft(x);
            y + (1.6 * y.abs() - y) * drive
        }
        DistKind::Bitcrush => {
            // From 12 bits to about three steps in all.
            let step = 0.7 * (-11.0 * (1.0 - drive)).exp2();
            limit(floor(x / step + 0.5) * step, 1.4)
        }
        DistKind::Downsample => x,
    }
}

/// A triangle that turns back at ±1.
#[inline(always)]
fn fold(x: f64) -> f64 {
    let t = (x - 1.0) * 0.25;
    ((t - floor(t)) * 4.0 - 2.0).abs() - 1.0
}

/// Input gain in dB at full drive. Folding that far would only be noise.
fn range(kind: DistKind) -> f64 {
    match kind {
        DistKind::Foldback | DistKind::SineFold => 30.0,
        DistKind::Rectify => 14.0,
        DistKind::Bitcrush => 12.0,
        DistKind::Downsample => 0.0,
        _ => 48.0,
    }
}

/// Gain that keeps a bass at about -12 dBFS as loud as it came in: the curve is tried on a saw
/// and something like a sine, at three levels around that.
fn makeup(kind: DistKind, gain: f64, offset: f64, drive: f64) -> f64 {
    const STEPS: usize = 16;
    const LEVELS: [f64; 3] = [0.21, 0.27, 0.34];
    let rest = curve(kind, offset, drive);
    let mut ratio = 0.0;
    for level in LEVELS {
        for saw in [true, false] {
            let (mut before, mut sum, mut after) = (0.0, 0.0, 0.0);
            for i in 0..STEPS {
                let p = (i as f64 + 0.5) / STEPS as f64;
                let half = 2.0 * (p % 0.5);
                let arch = 4.0 * half * (1.0 - half);
                let x = level * if saw { 2.0 * p - 1.0 } else if p < 0.5 { arch } else { -arch };
                let y = curve(kind, x * gain + offset, drive) - rest;
                before += x * x;
                sum += y;
                after += y * y;
            }
            let n = STEPS as f64;
            ratio += (after / n - (sum / n) * (sum / n)) / (before / n);
        }
    }
    let mut ratio = ratio / (2 * LEVELS.len()) as f64;
    // Folded many times over, everything ends up equally loud; too few points would only find
    // that out with a flutter.
    let folded = match kind {
        DistKind::Foldback => 1.0 / 3.0,
        DistKind::SineFold => 0.5,
        _ => 0.0,
    };
    if folded > 0.0 {
        let much = (0.27 * gain - 1.5).clamp(0.0, 1.0);
        ratio += (folded / (0.27 * 0.27 * 0.42) - ratio) * much;
    }
    (1.0 / ratio.max(1e-9)).sqrt().clamp(1e-3, 4.0)
}

fn sound(s: &DistSettings, sr: f64) -> Sound {
    let drive = unit(s.drive);
    let gain = db(range(s.kind) * drive);
    // Grows a little slower than the gain: at full drive some spit is left, but not only spit.
    let offset = clamp(s.bias, -1.0, 1.0) * 0.22 * gain.powf(0.88);
    let tone = clamp(s.tone, -1.0, 1.0);
    let (low, high) = if tone < 0.0 { (db(-3.0 * tone), db(26.0 * tone)) } else { (db(-7.0 * tone), db(13.0 * tone)) };
    let lowcut = clamp(s.lowcut, 20.0, 500.0);
    let cut = (std::f64::consts::PI * lowcut / (sr * OVER as f64)).tan();
    let thin = ((lowcut - 20.0) / 5.0).min(1.0);
    Sound { gain, offset, drive, makeup: makeup(s.kind, gain, offset, drive), low, high, mix: unit(s.mix), cut, thin }
}

/// Distortion with a drive of up to 48 dB that keeps its loudness.
pub struct Dist {
    sr: f64,
    target: DistSettings,
    now: Option<(DistSettings, Sound)>,
    up: (Half<STEEP>, Half<4>),
    down: (Half<4>, Half<STEEP>),
    /// The sample-and-hold of "Downsample": progress to the next sample, and the held one.
    hold: (f64, Pair),
    tone: Pair,
    dc: Pair,
    /// The two states of the low cut.
    low: [Pair; 2],
    tone_c: f64,
    dc_c: f64,
    tail: Tail,
}

impl Dist {
    pub fn new(sample_rate: f64) -> Self {
        let sr = sample_rate.max(8000.0);
        let pole = |hz: f64| 1.0 - (-std::f64::consts::TAU * hz / (sr * OVER as f64)).exp();
        Self {
            sr,
            target: DistSettings::default(),
            now: None,
            up: (Half::new(STEEP_WIDTH), Half::new(0.26)),
            down: (Half::new(0.26), Half::new(STEEP_WIDTH)),
            hold: (1.0, Pair::ZERO),
            tone: Pair::ZERO,
            dc: Pair::ZERO,
            low: [Pair::ZERO; 2],
            tone_c: pole(TONE_HZ),
            dc_c: pole(6.0),
            tail: Tail::new(),
        }
    }

    pub fn set(&mut self, settings: &DistSettings) {
        self.target = *settings;
    }

    pub fn process(&mut self, l: &mut [f32], r: &mut [f32]) {
        pieces(l, r, |l, r| self.block(l, r));
    }

    fn block(&mut self, l: &mut [f32], r: &mut [f32]) {
        let n = l.len();
        let to = match &self.now {
            Some((was, sound)) if *was == self.target => *sound,
            _ => sound(&self.target, self.sr),
        };
        let (was, from) = self.now.replace((self.target, to)).unwrap_or((self.target, to));
        let input = peak_of(l, r);

        let mut dry = [Pair::ZERO; MAX_BLOCK * OVER];
        for ((l, r), four) in l.iter().zip(r.iter()).zip(dry.chunks_exact_mut(OVER)) {
            let two = self.up.0.up(Pair::new(guard(*l), guard(*r)));
            for (x, pair) in two.into_iter().zip(four.chunks_exact_mut(2)) {
                pair.copy_from_slice(&self.up.1.up(x));
            }
        }
        let dry = &dry[..n * OVER];
        let mut cut = [Pair::ZERO; MAX_BLOCK * OVER];
        let fed = if from.thin > 0.0 || to.thin > 0.0 {
            self.cut_lows(&from, &to, dry, &mut cut[..n * OVER]);
            &cut[..n * OVER]
        } else {
            self.low = [Pair::ZERO; 2];
            dry
        };
        let mut wet = [Pair::ZERO; MAX_BLOCK * OVER];
        let wet = &mut wet[..n * OVER];
        if was.kind == self.target.kind {
            self.shape(was.kind, &from, &to, fed, wet);
        } else {
            // One kind fades into the other.
            let mut old = [Pair::ZERO; MAX_BLOCK * OVER];
            let held = self.hold;
            self.shape(was.kind, &from, &from, fed, &mut old[..n * OVER]);
            self.hold = held;
            self.shape(self.target.kind, &to, &to, fed, wet);
            let mut fade = Lin::new(0.0, 1.0, wet.len());
            for (w, o) in wet.iter_mut().zip(old) {
                *w = o + (*w - o) * fade.next();
            }
        }

        let frames = n * OVER;
        let (mut low, mut high, mut mix) =
            (Lin::new(from.low, to.low, frames), Lin::new(from.high, to.high, frames), Lin::new(from.mix, to.mix, frames));
        for (((l, r), dry), wet) in l.iter_mut().zip(r.iter_mut()).zip(dry.chunks_exact(OVER)).zip(wet.chunks_exact(OVER)) {
            let y: [Pair; OVER] = from_fn(|i| {
                self.dc += (wet[i] - self.dc) * self.dc_c;
                let w = wet[i] - self.dc;
                self.tone += (w - self.tone) * self.tone_c;
                let w = self.tone * low.next() + (w - self.tone) * high.next();
                dry[i] + (w - dry[i]) * mix.next()
            });
            let two = [self.down.0.down([y[0], y[1]]), self.down.0.down([y[2], y[3]])];
            let y = self.down.1.down(two);
            *l = out(y.0[0]);
            *r = out(y.0[1]);
        }
        self.up.0.flush();
        self.up.1.flush();
        self.down.0.flush();
        self.down.1.flush();
        self.dc.flush();
        self.tone.flush();
        self.low.iter_mut().for_each(Pair::flush);
        self.tail.feed(input.max(peak_of(l, r)), n);
    }

    /// A high-pass of 12 dB per octave. From rest it starts as the plain sound, so it can come in
    /// at any moment.
    fn cut_lows(&mut self, from: &Sound, to: &Sound, dry: &[Pair], wet: &mut [Pair]) {
        let n = wet.len();
        let (mut cut, mut thin) = (Lin::new(from.cut, to.cut, n), Lin::new(from.thin, to.thin, n));
        let [mut a, mut b] = self.low;
        for (x, y) in dry.iter().zip(wet) {
            let g = cut.next();
            let k = std::f64::consts::SQRT_2;
            let high = (*x - a * (g + k) - b) * (1.0 / (1.0 + g * (g + k)));
            let band = high * g + a;
            a = high * g + band;
            let low = band * g + b;
            b = band * g + low;
            *y = *x + (high - *x) * thin.next();
        }
        self.low = [a, b];
    }

    fn shape(&mut self, kind: DistKind, from: &Sound, to: &Sound, dry: &[Pair], wet: &mut [Pair]) {
        use DistKind::*;
        // One loop per kind, so that none asks which it is for every sample.
        match kind {
            Tube => Self::bend(|x, d| curve(Tube, x, d), from, to, dry, wet),
            SoftClip => Self::bend(|x, d| curve(SoftClip, x, d), from, to, dry, wet),
            HardClip => Self::bend(|x, d| curve(HardClip, x, d), from, to, dry, wet),
            Diode => Self::bend(|x, d| curve(Diode, x, d), from, to, dry, wet),
            Foldback => Self::bend(|x, d| curve(Foldback, x, d), from, to, dry, wet),
            SineFold => Self::bend(|x, d| curve(SineFold, x, d), from, to, dry, wet),
            Rectify => Self::bend(|x, d| curve(Rectify, x, d), from, to, dry, wet),
            Bitcrush => Self::bend(|x, d| curve(Bitcrush, x, d), from, to, dry, wet),
            Downsample => {
                // From 20 kHz down to 300 Hz.
                let rate = |d: f64| 20_000.0 * 0.015f64.powf(d) / (self.sr * OVER as f64);
                let mut step = crate::tools::Geo::new(rate(from.drive), rate(to.drive), wet.len());
                for (x, y) in dry.iter().zip(wet) {
                    self.hold.0 += step.next();
                    if self.hold.0 >= 1.0 {
                        self.hold.0 -= floor(self.hold.0);
                        self.hold.1 = *x;
                    }
                    *y = self.hold.1;
                }
            }
        }
    }

    #[inline(always)]
    fn bend(f: impl Fn(f64, f64) -> f64, from: &Sound, to: &Sound, dry: &[Pair], wet: &mut [Pair]) {
        let n = wet.len();
        let (mut gain, mut offset) = (Lin::new(from.gain, to.gain, n), Lin::new(from.offset, to.offset, n));
        let (mut makeup, mut drive) = (Lin::new(from.makeup, to.makeup, n), Lin::new(from.drive, to.drive, n));
        for (x, y) in dry.iter().zip(wet) {
            let (o, d) = (offset.next(), drive.next());
            // Silence stays at 0 whatever the bias.
            let rest = f(o, d);
            *y = ((*x * gain.next() + o).map(|v| f(v, d)) - rest) * makeup.next();
        }
    }

    pub fn reset(&mut self) {
        self.now = None;
        self.up.0.reset();
        self.up.1.reset();
        self.down.0.reset();
        self.down.1.reset();
        self.hold = (1.0, Pair::ZERO);
        self.tone = Pair::ZERO;
        self.dc = Pair::ZERO;
        self.low = [Pair::ZERO; 2];
        self.tail = Tail::new();
    }

    pub fn idle(&self) -> bool {
        self.tail.over((0.02 * self.sr) as usize)
    }
}
