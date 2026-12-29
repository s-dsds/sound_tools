//! What a filter that stands still makes of one sound to come nearest to another: any equaliser, all-pass, split into bands
//! or delay, and any mix of the two sides. It is found by least squares over the whole of the sounds.

use rustfft::num_complex::Complex;
use rustfft::{Fft, FftPlanner};
use std::cmp::Ordering;
use std::ops::Range;
use std::sync::Arc;

type Bins = Vec<Complex<f64>>;
type Sides = Vec<Vec<f32>>;

/// Length of the filter in samples, at most: 170 ms at 48 kHz.
const TAPS: usize = 8192;
/// A filter has no more taps than one for so many samples of the sound, or it would explain what it cannot know.
const SAMPLES_PER_TAP: usize = 32;
/// At most so many steps to the filter of a round.
const STEPS: usize = 40;
/// What is left to learn when nothing is, against the beginning.
const LEARNED: f64 = 1e-11;
/// Against the power of the sounds. It keeps the filter from making something of next to nothing.
const RIDGE: f64 = 1e-3;
/// What lies this far under the loudest line of the spectrum is not lifted further.
const FLOOR: f64 = 1e-9;
/// Hiss under the sound that goes in, against all of it: -95 dB. A pure tone has harmonics that are only the rounding of its
/// numbers, and without the hiss a filter could make those of a clip from them.
const HISS: f64 = 1.8e-5;
/// Taps of the filter that makes all of the spectrum about as strong.
const WHITE: usize = 2048;

/// The filter, as it is learned.
pub struct Line {
    work: Work,
    filter: Filter,
    /// How it began.
    plain: Filter,
    frames: usize,
    /// The sound that goes in, and the same with all of its spectrum about as strong: else only the bass, where the power
    /// is, would be fitted well.
    source: Sides,
    white: Filter,
    level: Sides,
    like: Like,
}

impl Line {
    /// A filter that is a mere gain yet, to make `aim` of `source`, which is taken `late` samples later. Of more than two
    /// sides the first two count.
    pub fn new(aim: &[Vec<f32>], source: &[Vec<f32>], frames: usize, late: i64) -> Self {
        let taps = TAPS.min((frames / SAMPLES_PER_TAP).next_power_of_two()).max(16);
        let work = Work::new(taps);
        let source: Sides = source.iter().take(2).map(|side| (0..frames as i64).map(|i| sample(side, i - late)).collect()).collect();
        let hissing = with_hiss(&source);
        let white = work.white(&hissing, aim, frames);
        let level = work.run(&white, &hissing, frames);
        let mut filter = Filter { taps: vec![vec![Complex::default(); taps]; aim.len().min(2)], before: taps / 4 };
        for (side, (taps, aim)) in filter.taps.iter_mut().zip(aim).enumerate() {
            let own = source.get(side).unwrap_or(&source[0]);
            let sum = |a: &[f32]| (0..frames as i64).map(|i| f64::from(sample(a, i)) * f64::from(sample(own, i))).sum::<f64>();
            taps[filter.before] = [Complex::new(1.0, 0.0), Complex::i()][side.min(source.len() - 1)] * (sum(aim) / (sum(own) + 1e-30));
        }
        let mut faded = level.clone();
        filter.fade(&mut faded, &(0..frames));
        let like = work.likeness(&faded, frames);
        Self { work, plain: filter.clone(), filter, frames, source, white, level, like }
    }

    /// The filter is a mere gain again.
    pub fn forget(&mut self) {
        self.filter = self.plain.clone();
    }

    /// Brings the filter nearer to the one that makes `aim`: conjugate gradients on the sounds as they are, led by a guess
    /// that takes them to go on for ever as they are on the whole. Only the samples in `from` are looked at.
    pub fn learn(&mut self, aim: &[Vec<f32>], from: Range<usize>, steps: usize) {
        let mut left = less(&self.work.run(&self.white, aim, self.frames), &self.work.run(&self.filter, &self.level, self.frames));
        self.filter.fade(&mut left, &from);
        let held = |filter: &Filter, sides: &Sides| self.work.held(filter, sides, &self.level, self.frames);
        let mut rest = held(&self.filter, &left);
        let sides = rest.len();
        let mut near: Vec<Bins> = rest.iter().map(|rest| self.like.solve(rest)).collect();
        let mut way = Filter { taps: near.clone(), before: self.filter.before };
        let mut size: Vec<f64> = (0..sides).map(|side| dot(&rest[side], &near[side])).collect();
        let enough: Vec<f64> = size.iter().map(|size| size * LEARNED).collect();
        for _ in 0..steps {
            let mut made = self.work.run(&way, &self.level, self.frames);
            self.filter.fade(&mut made, &from);
            let bent = held(&way, &made);
            for side in 0..sides {
                let curve = dot(&way.taps[side], &bent[side]);
                if size[side] <= enough[side] || curve <= 0.0 {
                    continue;
                }
                let far = size[side] / curve;
                add(&mut self.filter.taps[side], &way.taps[side], far);
                let before = rest[side].clone();
                add(&mut rest[side], &bent[side], -far);
                near[side] = self.like.solve(&rest[side]);
                let next = dot(&rest[side], &near[side]);
                let turn = (next - dot(&before, &near[side])) / size[side];
                way.taps[side].iter_mut().zip(&near[side]).for_each(|(way, near)| *way = near + *way * turn);
                size[side] = next;
            }
        }
    }

    /// The sound that the filter makes.
    pub fn made(&self) -> Sides {
        self.work.run(&self.filter, &self.source, self.frames)
    }

    /// The samples for which the filter has all that it needs.
    pub fn counts(&self) -> Range<usize> {
        let (before, after) = self.filter.reach();
        after..self.frames.saturating_sub(before).max(after)
    }
}

/// For each side that comes out the taps for the two sides that go in, as real and imaginary part.
#[derive(Clone)]
struct Filter {
    taps: Vec<Bins>,
    /// So many of the taps look ahead.
    before: usize,
}

impl Filter {
    fn after(&self) -> usize {
        self.taps.first().map_or(0, |taps| taps.len() - 1 - self.before)
    }

    /// Leaves out the ends, where the filter lacks what came before or comes after. A sudden end of a tone would sound in
    /// other tones too, so it is a slow one.
    fn fade(&self, sides: &mut Sides, counts: &Range<usize>) {
        let frames = sides.first().map_or(0, Vec::len);
        let (from, to) = (counts.start.max(self.after()), counts.end.min(frames.saturating_sub(self.before)));
        let length = self.before + 1 + self.after();
        for (i, v) in sides.iter_mut().flat_map(|side| side.iter_mut().enumerate()) {
            let inside = i.saturating_sub(from).min(to.saturating_sub(i));
            if inside < length {
                *v *= (std::f32::consts::FRAC_PI_2 * inside as f32 / length as f32).sin().powi(2);
            }
        }
    }

    /// How far it looks ahead and back, but for a millionth of its power.
    fn reach(&self) -> (usize, usize) {
        let power: Vec<f64> = (0..self.before + 1 + self.after()).map(|i| self.taps.iter().map(|taps| taps[i].norm_sqr()).sum()).collect();
        let little = power.iter().sum::<f64>() * 1e-6;
        let skip = |powers: &mut dyn Iterator<Item = &f64>| {
            let mut sum = 0.0;
            powers.take_while(|power| { sum += **power; sum <= little }).count()
        };
        (self.before.saturating_sub(skip(&mut power.iter())), self.after().saturating_sub(skip(&mut power.iter().rev())))
    }
}

/// Long sounds in pieces: each transform has `taps` samples that the one before had too.
struct Work {
    taps: usize,
    size: usize,
    there: Arc<dyn Fft<f64>>,
    back: Arc<dyn Fft<f64>>,
}

impl Work {
    fn new(taps: usize) -> Self {
        let (size, mut planner) = (4 * taps, FftPlanner::new());
        Self { taps, size, there: planner.plan_fft_forward(size), back: planner.plan_fft_inverse(size) }
    }

    /// Where the pieces begin.
    fn pieces(&self, frames: usize) -> impl Iterator<Item = usize> {
        (0..frames).step_by(self.size - self.taps)
    }

    /// A piece of two sides as one spectrum, from `from` on.
    fn spectrum(&self, sides: &[Vec<f32>], from: i64) -> Bins {
        let of = |side: usize, i: i64| sides.get(side).map_or(0.0, |x| f64::from(sample(x, i)));
        let mut wave: Bins = (from..).take(self.size).map(|i| Complex::new(of(0, i), of(1, i))).collect();
        self.there.process(&mut wave);
        wave
    }

    /// The filter's taps, each side as one spectrum.
    fn spectra(&self, filter: &Filter) -> Vec<Bins> {
        let long = |taps: &Bins| {
            let mut long = taps.clone();
            long.resize(self.size, Complex::default());
            self.there.process(&mut long);
            long
        };
        filter.taps.iter().map(long).collect()
    }

    /// What the filter makes of a piece. Its samples from `taps - 1` on are those that belong to the piece.
    fn made(&self, filter: &[Bins], source: &Bins) -> Bins {
        let mut wave = joined(self.size, |k| {
            let (a, b) = apart(source, k);
            let side = |nr: usize| filter.get(nr).map_or(Complex::default(), |taps| {
                let (f, g) = apart(taps, k);
                (a * f + b * g) / self.size as f64
            });
            (side(0), side(1))
        });
        self.back.process(&mut wave);
        wave
    }

    /// Where the source of a piece begins, for this filter.
    fn source(&self, filter: &Filter, at: usize) -> i64 {
        (at + filter.before + 1) as i64 - self.taps as i64
    }

    fn run(&self, filter: &Filter, sides: &[Vec<f32>], frames: usize) -> Sides {
        let spectra = self.spectra(filter);
        let mut out = vec![Vec::with_capacity(frames); spectra.len()];
        for at in self.pieces(frames) {
            let wave = self.made(&spectra, &self.spectrum(sides, self.source(filter, at)));
            for v in wave[self.taps - 1..self.size - 1].iter().take(frames - at) {
                out.iter_mut().zip([v.re, v.im]).for_each(|(side, v)| side.push(v as f32));
            }
        }
        out
    }

    /// A filter that looks as far ahead as back and makes every part of the two sounds together about as strong. Of the source
    /// alone would not do: what is new where the source has nothing would drown the rest.
    fn white(&self, source: &[Vec<f32>], aim: &[Vec<f32>], frames: usize) -> Filter {
        let half = self.size / 2;
        let mut power = vec![0.0; half + 1];
        for sides in [source, aim] {
            self.powers(sides, frames).iter().zip(&mut power).for_each(|(one, power)| *power += one);
        }
        let floor = power.iter().fold(0.0, |a: f64, b| a.max(*b)) * FLOOR + 1e-30;
        let mut sums = vec![0.0];
        power.iter().for_each(|power| sums.push(sums[sums.len() - 1] + power));
        let height = |k: usize| {
            let far = (k / 8).max(8);
            let (from, to) = (k.saturating_sub(far), (k + far).min(half) + 1);
            (((sums[to] - sums[from]) / (to - from) as f64 + floor) * self.size as f64).sqrt().recip()
        };
        let mut wave: Bins = (0..self.size).map(|k| Complex::new(height(k.min(self.size - k)), 0.0)).collect();
        self.back.process(&mut wave);
        let taps = WHITE.min(self.taps);
        let tap = |i: usize| wave[(self.size + i - taps / 2) % self.size].re * (std::f64::consts::PI * i as f64 / taps as f64).sin().powi(2);
        // Only to find a filter, so any height will do that is the same for both sounds.
        let mut both = [vec![Complex::default(); self.taps], vec![Complex::default(); self.taps]];
        for i in 0..taps {
            (both[0][i], both[1][i]) = (Complex::new(tap(i), 0.0), Complex::new(0.0, tap(i)));
        }
        Filter { taps: both.into(), before: taps / 2 }
    }

    /// The power at each line of the spectrum, all of it together 1.
    fn powers(&self, sides: &[Vec<f32>], frames: usize) -> Vec<f64> {
        let half = self.size / 2;
        let mut power = vec![0.0; half + 1];
        let window: Vec<f32> = (0..self.size).map(|i| (std::f32::consts::PI * i as f32 / self.size as f32).sin().powi(2)).collect();
        for at in (0..frames).step_by(half) {
            let piece = |side: &Vec<f32>| window.iter().enumerate().map(|(i, w)| w * sample(side, (at + i) as i64)).collect();
            let spectrum = self.spectrum(&sides.iter().take(2).map(piece).collect::<Sides>(), 0);
            for (k, power) in power.iter_mut().enumerate() {
                let (a, b) = apart(&spectrum, k);
                *power += a.norm_sqr() + b.norm_sqr();
            }
        }
        let all = power.iter().sum::<f64>() + 1e-30;
        power.iter().map(|power| power / all).collect()
    }

    /// How like the two sides are to themselves and to each other, some samples later.
    fn likeness(&self, sides: &[Vec<f32>], frames: usize) -> Like {
        let mut spectra = [(); 4].map(|()| vec![Complex::default(); self.size / 2 + 1]);
        for at in self.pieces(frames) {
            let from = at as i64 - self.taps as i64;
            let all = self.spectrum(sides, from);
            let new = |side: &Vec<f32>| (from..).take(self.size).map(|i| if i < at as i64 { 0.0 } else { sample(side, i) }).collect();
            let own = self.spectrum(&sides.iter().map(new).collect::<Sides>(), 0);
            for k in 0..=self.size / 2 {
                let ((a, b), (c, d)) = (apart(&own, k), apart(&all, k));
                spectra[0][k] += a * c.conj();
                spectra[1][k] += b * d.conj();
                spectra[2][k] += a * d.conj();
                spectra[3][k] += b * c.conj();
            }
        }
        Like::new(&spectra, self)
    }

    /// Each side of `left` held against both sides of `source` at each of the taps.
    fn held(&self, filter: &Filter, left: &[Vec<f32>], source: &[Vec<f32>], frames: usize) -> Vec<Bins> {
        let mut sums = vec![[(); 2].map(|()| vec![Complex::default(); self.size / 2 + 1]); filter.taps.len()];
        for at in self.pieces(frames) {
            let source = self.spectrum(source, self.source(filter, at));
            let from = (at + 1) as i64 - self.taps as i64;
            let end = (at + self.size - self.taps) as i64;
            let new = |side: &Vec<f32>| (from..).take(self.size).map(|i| if (at as i64..end).contains(&i) { sample(side, i) } else { 0.0 }).collect();
            let left = self.spectrum(&left.iter().map(new).collect::<Sides>(), 0);
            for k in 0..=self.size / 2 {
                let ((a, b), (c, d)) = (apart(&left, k), apart(&source, k));
                for (sum, left) in sums.iter_mut().zip([a, b]) {
                    sum[0][k] += left * c.conj();
                    sum[1][k] += left * d.conj();
                }
            }
        }
        let lags = |[a, b]: [Bins; 2]| {
            let mut both = joined(self.size, |k| (a[k] / self.size as f64, b[k] / self.size as f64));
            self.back.process(&mut both);
            both.truncate(self.taps);
            both
        };
        sums.into_iter().map(lags).collect()
    }
}

pub fn less(a: &[Vec<f32>], b: &[Vec<f32>]) -> Sides {
    a.iter().zip(b).map(|(a, b)| a.iter().zip(b).map(|(a, b)| a - b).collect()).collect()
}

fn with_hiss(sides: &[Vec<f32>]) -> Sides {
    let count = sides.iter().map(Vec::len).sum::<usize>().max(1) as f64;
    let height = HISS * (3.0 * sides.iter().flatten().map(|v| f64::from(*v).powi(2)).sum::<f64>() / count).sqrt();
    let mut seed = 1u64;
    let mut hiss = || {
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        height * ((seed >> 32) as f64 / 2_147_483_648.0 - 1.0)
    };
    sides.iter().map(|side| side.iter().map(|v| (f64::from(*v) + hiss()) as f32).collect()).collect()
}

fn dot(a: &Bins, b: &Bins) -> f64 {
    a.iter().zip(b).map(|(a, b)| a.re * b.re + a.im * b.im).sum()
}

fn add(a: &mut Bins, b: &Bins, times: f64) {
    a.iter_mut().zip(b).for_each(|(a, b)| *a += b * times);
}

fn sample(x: &[f32], i: i64) -> f32 {
    usize::try_from(i).ok().and_then(|i| x.get(i)).copied().filter(|v| v.is_finite()).unwrap_or(0.0)
}

/// The spectra of the real and of the imaginary part of a wave, at one line.
pub fn apart(both: &[Complex<f64>], k: usize) -> (Complex<f64>, Complex<f64>) {
    let (x, y) = (both[k], both[(both.len() - k) % both.len()].conj());
    ((x + y) * 0.5, (x - y) * Complex::new(0.0, -0.5))
}

/// The other way: one spectrum for two real waves, from those of each up to the middle.
fn joined(size: usize, mut of: impl FnMut(usize) -> (Complex<f64>, Complex<f64>)) -> Bins {
    let mut both = vec![Complex::default(); size];
    for k in 0..=size / 2 {
        let (a, b) = of(k);
        both[(size - k) % size] = Complex::new(a.re + b.im, b.re - a.im);
        both[k] = Complex::new(a.re - b.im, a.im + b.re);
    }
    both
}

/// The normal equations of the filter: how like the source is to itself at every distance of two taps.
struct Like {
    taps: usize,
    there: Arc<dyn Fft<f64>>,
    back: Arc<dyn Fft<f64>>,
    /// Left with left, right with right, left with right.
    spectra: [Bins; 3],
    ridge: f64,
    /// A rough inverse, as if the taps went round in a circle: with it few steps are enough.
    round: [Arc<dyn Fft<f64>>; 2],
    inverse: [Bins; 3],
}

impl Like {
    /// From the spectra of left with left, right with right, left with right and right with left.
    fn new(spectra: &[Bins; 4], work: &Work) -> Self {
        let length = 2 * work.taps;
        let mut planner = FftPlanner::new();
        let there = planner.plan_fft_forward(length);
        // Two of them at a time, as real and imaginary part.
        let two = |nr: usize| {
            let mut lags = joined(work.size, |k| (spectra[nr][k] / work.size as f64, spectra[nr + 1][k] / work.size as f64));
            work.back.process(&mut lags);
            lags
        };
        let (same, cross) = (two(0), two(2));
        let lags = |nr: usize, i: usize| Complex::from([same[i].re, same[i].im, cross[i].re, cross[i].im][nr]);
        // A piece knows what lies before it and not what comes. Left before right is right after left.
        let pairs = [(0, 0), (1, 1), (2, 3)];
        let spectra = pairs.map(|(later, earlier)| {
            let lag = |i: usize| match i.cmp(&work.taps) {
                Ordering::Less => lags(later, i),
                Ordering::Equal => Complex::default(),
                Ordering::Greater => lags(earlier, length - i),
            };
            let mut short: Bins = (0..length).map(lag).collect();
            there.process(&mut short);
            short
        });
        let ridge = RIDGE * (same[0].re + same[0].im) + 1e-30;
        let round = [planner.plan_fft_forward(work.taps), planner.plan_fft_inverse(work.taps)];
        let mut inverse = pairs.map(|(later, earlier)| {
            let part = |i: usize| i as f64 / work.taps as f64;
            let lag = |i: usize| if i == 0 { lags(later, 0) } else { lags(later, i) * (1.0 - part(i)) + lags(earlier, work.taps - i) * part(i) };
            let mut circle: Bins = (0..work.taps).map(lag).collect();
            round[0].process(&mut circle);
            circle
        });
        for k in 0..work.taps {
            let (left, right, cross) = (inverse[0][k].re.max(0.0) + ridge, inverse[1][k].re.max(0.0) + ridge, inverse[2][k]);
            let cross = cross * (0.999 * (left * right / cross.norm_sqr().max(1e-300)).sqrt()).min(1.0);
            let whole = (left * right - cross.norm_sqr()) * work.taps as f64;
            (inverse[0][k], inverse[1][k], inverse[2][k]) = ((right / whole).into(), (left / whole).into(), -cross / whole);
        }
        Self { taps: work.taps, back: planner.plan_fft_inverse(length), there, spectra, ridge, round, inverse }
    }

    fn times(&self, x: &Bins) -> Bins {
        let length = 2 * self.taps;
        let mut out = x.clone();
        out.resize(length, Complex::default());
        self.there.process(&mut out);
        out = mixed(&out, &self.spectra);
        self.back.process(&mut out);
        out.truncate(self.taps);
        out.iter_mut().zip(x).for_each(|(out, x)| *out = *out / length as f64 + x * self.ridge);
        out
    }

    fn undone(&self, x: &Bins) -> Bins {
        let mut out = x.clone();
        self.round[0].process(&mut out);
        out = mixed(&out, &self.inverse);
        self.round[1].process(&mut out);
        out
    }

    /// By conjugate gradients.
    fn solve(&self, right: &Bins) -> Bins {
        let (mut x, mut rest, mut near) = (vec![Complex::default(); self.taps], right.clone(), self.undone(right));
        let (mut way, mut size) = (near.clone(), dot(&rest, &near));
        let enough = size * 1e-12;
        for _ in 0..STEPS {
            let bent = self.times(&way);
            let curve = dot(&way, &bent);
            if size <= enough || curve <= 0.0 {
                break;
            }
            add(&mut x, &way, size / curve);
            add(&mut rest, &bent, -size / curve);
            near = self.undone(&rest);
            let next = dot(&rest, &near);
            way.iter_mut().zip(&near).for_each(|(way, near)| *way = near + *way * (next / size));
            size = next;
        }
        x
    }
}

/// Two sides through a square of filters: left to left, right to right, and the one that takes right to left turned around.
fn mixed(both: &Bins, [left, right, cross]: &[Bins; 3]) -> Bins {
    joined(both.len(), |k| {
        let (a, b) = apart(both, k);
        (a * left[k].re + b * cross[k].conj(), a * cross[k] + b * right[k].re)
    })
}
