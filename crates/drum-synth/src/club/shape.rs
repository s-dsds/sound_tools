//! What the club drums share: an envelope that holds, noise with a middle and sides, a few tone
//! controls, a bank of partials, and the finish: the bend that makes a drum as dense as a sample that
//! has been through a studio, without what folds back.

use crate::dsp::{db, noise_scale, tau_factor, Rng, TOP_HZ};
use dsp_kit::clip::{Curve, Table};
use dsp_kit::filter::{Svf, SvfCoefs};
use dsp_kit::oversample::{ratio_for, Oversampler};
use std::f64::consts::{PI, TAU};
use std::sync::OnceLock;

/// Frames from the input of a [`Finish`] to its output. The models run ahead by as many before the hit
/// begins, so that it begins on time.
pub(super) const AHEAD: usize = Oversampler::LATENCY;
/// Below this an envelope is over: far under what the voice stops at, however hard it is driven after.
const GONE: f32 = 1e-6;

/// tanh, by table: the curve is asked for many times a frame.
fn curve() -> &'static Table {
    static CURVE: OnceLock<Table> = OnceLock::new();
    CURVE.get_or_init(|| Table::new(16.0, |x| Curve::Soft.bend(x)))
}

/// Up at once or over an attack, stays, and falls by equal ratios.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Env {
    level: f32,
    rise: f32,
    attack: u32,
    hold: u32,
    fall: f32,
}

impl Env {
    /// `tau` is the time in which it falls to 37 %, all in seconds.
    pub fn new(attack: f64, hold: f64, tau: f64, sample_rate: f64) -> Self {
        let frames = |t: f64| (t.max(0.0) * sample_rate).round() as u32;
        let attack = frames(attack);
        let rise = if attack > 0 { 1.0 / attack as f32 } else { 0.0 };
        Self { level: if attack > 0 { 0.0 } else { 1.0 }, rise, attack, hold: frames(hold), fall: tau_factor(tau, sample_rate) }
    }

    #[inline]
    pub fn next(&mut self) -> f32 {
        let now = self.level;
        if self.attack > 0 {
            self.attack -= 1;
            self.level = if self.attack == 0 { 1.0 } else { now + self.rise };
        } else if self.hold > 0 {
            self.hold -= 1;
        } else {
            self.level = if now > GONE { now * self.fall } else { 0.0 };
        }
        now
    }

    /// The most it still reaches.
    pub fn most(&self) -> f32 {
        if self.attack > 0 { 1.0 } else { self.level }
    }
}

/// Two channels of noise from two that have nothing to do with each other: a middle, and `width` of
/// sides.
pub(super) struct Noise {
    middle: Rng,
    side: Rng,
    scale: f32,
}

impl Noise {
    pub fn new(rng: &mut Rng, sample_rate: f64) -> Self {
        // Uniform noise has a third of its peak's power.
        let scale = 3f32.sqrt() * noise_scale(sample_rate);
        Self { middle: Rng::new(rng.next()), side: Rng::new(rng.next()), scale }
    }

    /// Middle and side, each with a power of 1 at 48 kHz.
    #[inline]
    pub fn next(&mut self) -> [f32; 2] {
        [self.middle.noise() * self.scale, self.side.noise() * self.scale]
    }
}

/// What a [`Tone`] does to what goes through it.
#[derive(Clone, Copy)]
pub(super) enum Cut {
    /// 12 dB an octave, with this Q.
    Low(f64),
    High(f64),
    /// A bell of this many dB and this Q.
    Bell(f32, f64),
    /// Everything above, by this many dB.
    Shelf(f32),
}

/// One filter for a middle and a side.
#[derive(Clone, Copy)]
pub(super) struct Tone {
    coefs: SvfCoefs,
    cut: Cut,
    gain: f32,
    state: [Svf; 2],
}

impl Tone {
    pub fn new(cut: Cut, hz: f64, sample_rate: f64) -> Self {
        let (q, gain) = match cut {
            Cut::Low(q) | Cut::High(q) => (q, 0.0),
            Cut::Bell(gain, q) => (q, db(gain) - 1.0),
            Cut::Shelf(gain) => (0.6, db(gain) - 1.0),
        };
        // Warped as the trapezoid is, a cutoff over 20 kHz would sit elsewhere at every rate.
        Self { coefs: SvfCoefs::new(hz.min(TOP_HZ), q, sample_rate), cut, gain, state: [Svf::default(); 2] }
    }

    #[inline]
    pub fn one(&mut self, side: usize, x: f32) -> f32 {
        let out = self.state[side].tick(&self.coefs, x);
        match self.cut {
            Cut::Low(_) => out.low,
            Cut::High(_) => out.high,
            Cut::Bell(..) => x + self.gain * out.band_unity(),
            Cut::Shelf(_) => x + self.gain * out.high,
        }
    }

    #[inline]
    pub fn two(&mut self, [m, s]: [f32; 2]) -> [f32; 2] {
        [self.one(0, m), self.one(1, s)]
    }

    pub fn flush(&mut self) {
        self.state.iter_mut().for_each(Svf::flush);
    }
}

/// Nothing below `hz`, 24 dB an octave.
pub(super) fn steep_cut(hz: f64, sample_rate: f64) -> [Tone; 2] {
    [0.541, 1.307].map(|q| Tone::new(Cut::High(q), hz, sample_rate))
}

/// Through one filter after the other.
#[inline]
pub(super) fn through(tones: &mut [Tone], x: [f32; 2]) -> [f32; 2] {
    tones.iter_mut().fold(x, |x, tone| tone.two(x))
}

/// Most partials in a [`Partials`].
const MOST: usize = 40;

/// The ring of metal: sines that belong to no note, each with its own fall and place.
pub(super) struct Partials {
    re: [f32; MOST],
    im: [f32; MOST],
    cos: [f32; MOST],
    sin: [f32; MOST],
    side: [f32; MOST],
    len: usize,
}

impl Partials {
    pub const NONE: Self =
        Self { re: [0.0; MOST], im: [0.0; MOST], cos: [0.0; MOST], sin: [0.0; MOST], side: [0.0; MOST], len: 0 };

    /// `len` partials with a power of 1 together. Where they lie comes from `which` alone, so that it is
    /// the same metal at every hit; where they begin from `rng`. `ring` says how long one at so many Hz
    /// rings, and how loud it is.
    pub fn new(which: u32, len: usize, [low, high]: [f64; 2], pitch: f64, ring: impl Fn(f64) -> (f64, f64), rng: &mut Rng, sample_rate: f64) -> Self {
        let mut p = Self::NONE;
        let mut metal = Rng::new(which);
        let mut hz = [0.0f64; MOST];
        let len = len.min(MOST);
        for k in 0..len {
            // One in each step of the range, somewhere in its middle: near neighbours beat too slowly, and
            // an octave between two would be a note.
            let step = (high / low).powf(1.0 / len as f64);
            let place = |r: f32| low * step.powf(k as f64 + 0.15 + 0.7 * f64::from(r));
            hz[k] = place(metal.unit());
            for _ in 0..40 {
                if !clashes(&hz[..k], hz[k]) {
                    break;
                }
                hz[k] = place(metal.unit());
            }
            let (level, side) = (0.75 + 0.5 * metal.unit(), if metal.noise() < 0.0 { -1.0 } else { 1.0 });
            let (turn, begin) = (hz[k] * pitch, TAU * f64::from(rng.unit()));
            if turn >= TOP_HZ {
                continue;
            }
            let i = p.len;
            let (tau, loud) = ring(turn);
            let r = f64::from(tau_factor(tau, sample_rate));
            let (sin, cos) = (TAU * turn / sample_rate).sin_cos();
            let level = f64::from(level) * loud * (2.0 / len as f64).sqrt();
            (p.re[i], p.im[i]) = ((level * begin.cos()) as f32, (level * begin.sin()) as f32);
            (p.cos[i], p.sin[i], p.side[i]) = ((r * cos) as f32, (r * sin) as f32, side);
            p.len += 1;
        }
        p
    }

    /// Middle and side.
    #[inline]
    pub fn next(&mut self) -> [f32; 2] {
        let mut sum = [[0.0f32; 8]; 2];
        for g in 0..self.len.div_ceil(8) {
            for l in 0..8 {
                let i = 8 * g + l;
                let re = self.re[i] * self.cos[i] - self.im[i] * self.sin[i];
                let im = self.re[i] * self.sin[i] + self.im[i] * self.cos[i];
                (self.re[i], self.im[i]) = (re, im);
                sum[0][l] += im;
                sum[1][l] += im * self.side[i];
            }
        }
        sum.map(|s| s.iter().sum())
    }

    /// About the most they still reach together: never do all of them meet. Those that have died away stop.
    pub fn most(&mut self) -> f32 {
        let mut sum = 0.0;
        for (re, im) in self.re.iter_mut().zip(&mut self.im) {
            let size = *re * *re + *im * *im;
            if size < GONE * GONE {
                (*re, *im) = (0.0, 0.0);
            } else {
                sum += size;
            }
        }
        3.0 * sum.sqrt()
    }
}

/// Whether `hz` is nearer than 90 Hz to one of the others or a whole ratio away from it.
fn clashes(others: &[f64], hz: f64) -> bool {
    others.iter().any(|o| {
        let ratio = hz.max(*o) / hz.min(*o);
        (hz - o).abs() < 90.0 || (ratio > 1.5 && (ratio - ratio.round()).abs() < 0.012)
    })
}

/// How far a wave with a peak of 1 is driven so that what is quiet comes up by `finish` dB against its
/// peak.
fn drive_for(finish: f32) -> f64 {
    let gain = 10f64.powf(f64::from(finish) / 20.0);
    if gain < 1.001 {
        return 0.0;
    }
    let mut d = (3.0 * (gain - 1.0)).sqrt().min(gain);
    for _ in 0..30 {
        d = 0.5 * (d + gain * d.tanh());
    }
    d
}

/// The bend at the end: quiet parts up by so many dB, the peak where it was.
#[derive(Clone, Copy)]
pub(super) struct Bend {
    /// 0 lets everything through as it is.
    drive: f64,
    level: f64,
}

impl Bend {
    pub fn new(finish: f32) -> Self {
        let drive = drive_for(finish);
        Self { drive, level: if drive > 0.0 { 1.0 / drive.tanh() } else { 1.0 } }
    }

    /// At the plain rate, for noise and low notes bent a little: their overtones are gone long before they
    /// could fold back, and noise that folds is noise.
    #[inline]
    pub fn plain(&self, x: f32) -> f32 {
        if self.drive > 0.0 { (self.level * curve().bend(self.drive * f64::from(x))) as f32 } else { x }
    }

    /// What it makes of something very quiet.
    pub fn gain(&self) -> f32 {
        if self.drive > 0.0 { (self.drive * self.level) as f32 } else { 1.0 }
    }
}

/// The same at many times the rate and averaged: the clean clipper of [`dsp_kit::clip`], which remembers
/// the area it has just worked out. What comes out is [`AHEAD`] frames late.
pub(super) struct Finish {
    over: Oversampler,
    bend: Bend,
    last: f64,
    area: f64,
}

impl Finish {
    /// `share` is what part of the usual room above the band it gets.
    pub fn new(sample_rate: f64, share: usize) -> Self {
        let over = Oversampler::new((ratio_for(sample_rate) / share).max(1));
        Self { over, bend: Bend::new(0.0), last: 0.0, area: curve().area(0.0) }
    }

    pub fn start(&mut self, finish: f32) {
        self.over.reset();
        self.bend = Bend::new(finish);
        (self.last, self.area) = (0.0, curve().area(0.0));
    }

    #[inline]
    pub fn run(&mut self, x: f32) -> f32 {
        let Self { over, bend, last, area } = self;
        if bend.drive == 0.0 {
            return over.run(f64::from(x), |x| 0.5 * (x + std::mem::replace(last, x))) as f32;
        }
        let table = curve();
        let y = over.run(bend.drive * f64::from(x), |x| {
            let (was, from) = (std::mem::replace(last, x), std::mem::replace(area, table.area(x)));
            let step = x - was;
            // The areas of two near points differ by nothing but rounding.
            if step.abs() < 1e-6 { table.bend(0.5 * (x + was)) } else { (*area - from) / step }
        });
        (bend.level * y) as f32
    }

    pub fn gain(&self) -> f32 {
        self.bend.gain()
    }
}

/// Left and right from a middle and a side whose low end is taken out: what a club plays in mono.
pub(super) struct Sides {
    cut: [Tone; 2],
}

impl Sides {
    pub fn new(sample_rate: f64) -> Self {
        Self { cut: steep_cut(300.0, sample_rate) }
    }

    /// From left and right.
    #[inline]
    pub fn narrow(&mut self, l: f32, r: f32) -> [f32; 2] {
        let (middle, side) = (0.5 * (l + r), 0.5 * (l - r));
        let side = self.cut.iter_mut().fold(side, |x, cut| cut.one(1, x));
        [middle + side, middle - side]
    }

    pub fn flush(&mut self) {
        self.cut.iter_mut().for_each(Tone::flush);
    }
}

/// A push of half a cosine wave, `seconds` long.
#[derive(Clone, Copy, Default)]
pub(super) struct Push {
    at: f64,
    step: f64,
}

impl Push {
    pub fn new(seconds: f64, sample_rate: f64) -> Self {
        Self { at: 0.0, step: 1.0 / (seconds * sample_rate) }
    }

    #[inline]
    pub fn next(&mut self) -> f32 {
        if self.at >= 1.0 {
            return 0.0;
        }
        let y = (PI * self.at).sin();
        self.at += self.step;
        y as f32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_finish_lifts_what_is_quiet_by_as_much_as_it_says_and_leaves_the_peak() {
        for finish in [0.0f32, 2.0, 6.0, 12.0, 18.0] {
            let mut f = Finish::new(48_000.0, 1);
            for (x, want) in [(1.0f32, 1.0f32), (0.001, 0.001 * db(finish))] {
                f.start(finish);
                let y = (0..400).map(|_| f.run(x)).last().unwrap();
                assert!((y / want - 1.0).abs() < 0.01, "{finish} dB: {x} becomes {y}, not {want}");
            }
            assert!((f.gain() / db(finish) - 1.0).abs() < 0.01, "{finish} dB: {}", f.gain());
        }
    }

    #[test]
    fn an_envelope_rises_holds_and_falls() {
        let mut e = Env::new(0.002, 0.010, 0.020, 1000.0);
        let y: Vec<f32> = (0..60).map(|_| e.next()).collect();
        assert_eq!(&y[..3], &[0.0, 0.5, 1.0]);
        assert!(y[2..=12].iter().all(|v| *v == 1.0), "{y:?}");
        assert!((y[32] - (-1f32).exp()).abs() < 0.02, "{}", y[32]);
    }

    #[test]
    fn no_two_partials_are_near_each_other_or_an_octave_apart() {
        for (which, len, range) in [(1, 24, [5500.0, 13_000.0]), (2, 40, [2800.0, 14_000.0])] {
            let p = Partials::new(which, len, range, 1.0, |_| (1.0, 1.0), &mut Rng::new(1), 48_000.0);
            let hz: Vec<f64> = (0..p.len).map(|i| f64::from(p.sin[i]).atan2(f64::from(p.cos[i])) / TAU * 48_000.0).collect();
            assert_eq!(hz.len(), len);
            for (i, hz_i) in hz.iter().enumerate() {
                assert!(!clashes(&hz[..i], *hz_i), "{hz_i} in {hz:?}");
            }
        }
    }
}
