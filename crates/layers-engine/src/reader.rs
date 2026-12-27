//! Reading a sample between its frames, in four qualities, across the seam of a loop.
//!
//! The band-limited one is a Kaiser-windowed sinc, tabulated for a number of phases, 16 taps wide at
//! speeds up to 1 and wider in steps of a third of an octave above that, so that what would alias
//! is filtered out. The tables are built once per process and shared.

use crate::instrument::Quality;
use sample_kit::SampleData;
use std::sync::OnceLock;

/// Taps on each side at speeds up to 1.
const HALF: f64 = 8.0;
/// Positions between two frames that have weights of their own; between two of them they are mixed.
const PHASES: usize = 128;
/// Widths per octave, and how many of them there are: up to 32 times.
const STEPS: f64 = 3.0;
const WIDTHS: usize = 16;
/// Where the kernel lets through half, as a fraction of the highest frequency there can be.
const CUTOFF: f64 = 0.92;
const KAISER_BETA: f64 = 7.0;

struct Kernel {
    taps: usize,
    /// `PHASES + 1` rows of weights, each row adding up to 1.
    weights: Vec<f32>,
}

fn kernels() -> &'static [Kernel] {
    static TABLES: OnceLock<Vec<Kernel>> = OnceLock::new();
    TABLES.get_or_init(|| (0..WIDTHS).map(|w| build((w as f64 / STEPS).exp2())).collect())
}

fn build(stretch: f64) -> Kernel {
    let half = HALF * stretch;
    let taps = (2.0 * half).ceil() as usize;
    let taps = taps.next_multiple_of(4);
    let cutoff = CUTOFF / stretch;
    let mut weights = Vec::with_capacity((PHASES + 1) * taps);
    for phase in 0..=PHASES {
        let at = (taps / 2 - 1) as f64 + phase as f64 / PHASES as f64;
        let row: Vec<f64> = (0..taps)
            .map(|i| {
                let d = i as f64 - at;
                sinc(cutoff * d) * kaiser(d / half, KAISER_BETA)
            })
            .collect();
        let sum: f64 = row.iter().sum();
        weights.extend(row.iter().map(|w| (w / sum) as f32));
    }
    Kernel { taps, weights }
}

pub(crate) fn sinc(x: f64) -> f64 {
    let x = std::f64::consts::PI * x;
    if x.abs() < 1e-9 {
        1.0
    } else {
        x.sin() / x
    }
}

/// The Kaiser window at `r` from its middle (0) to its edges (-1 and 1).
pub(crate) fn kaiser(r: f64, beta: f64) -> f64 {
    let bessel = |x: f64| {
        let (mut sum, mut term) = (1.0, 1.0);
        for k in 1..40 {
            term *= x * x / 4.0 / f64::from(k * k);
            sum += term;
            if term < 1e-12 * sum {
                break;
            }
        }
        sum
    };
    if r.abs() >= 1.0 {
        0.0
    } else {
        bessel(beta * (1.0 - r * r).sqrt()) / bessel(beta)
    }
}

/// The loop a position is in, as its neighbours see it: past a seam they are not the frames that
/// follow in the file, but those the loop goes on with.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Seam {
    /// First frame of the loop and the one after its last.
    pub from: i64,
    pub to: i64,
    pub ping_pong: bool,
    /// Whether the frames before the first and after the last are the loop's. (The way in is not:
    /// before the first round, what comes before the loop is the file's.)
    pub before: bool,
    pub after: bool,
}

impl Seam {
    /// The frame of the file that stands for frame `i`.
    #[inline]
    fn map(&self, i: i64) -> i64 {
        let length = self.to - self.from;
        let outside = (i < self.from && self.before) || (i >= self.to && self.after);
        if !outside || length <= 0 {
            return i;
        }
        let k = i - self.from;
        if !self.ping_pong {
            return self.from + k.rem_euclid(length);
        }
        if length == 1 {
            return self.from;
        }
        // The frames at both ends are passed once each.
        let round = 2 * (length - 1);
        let k = k.rem_euclid(round);
        self.from + k.min(round - k)
    }

    /// Whether the frames `first..=last` are all where they are in the file.
    #[inline]
    fn is_plain(&self, first: i64, last: i64) -> bool {
        (first >= self.from || !self.before) && (last < self.to || !self.after)
    }
}

/// How a voice reads its sample now.
#[derive(Clone, Copy)]
pub struct Reader {
    quality: Quality,
    kernel: &'static Kernel,
    /// At the speed of the file every frame is given as it is.
    as_is: bool,
}

impl Reader {
    /// `speed`: frames of the sample per frame of the output. Builds the tables the first time, so call
    /// it once before the audio thread does.
    pub fn new(quality: Quality, speed: f64) -> Self {
        let width = if speed > 1.0 { ((speed.log2() * STEPS).round() as usize).min(WIDTHS - 1) } else { 0 };
        Self { quality, kernel: &kernels()[width], as_is: speed == 1.0 }
    }

    /// The sound at `pos`, on both sides (the same for a mono file). Outside the file there is silence.
    #[inline]
    pub fn read(&self, data: &SampleData, pos: f64, seam: Option<&Seam>) -> [f32; 2] {
        let channels = data.channels();
        let Some(left) = channels.first() else { return [0.0; 2] };
        let right = channels.get(1);
        let base = pos.floor();
        let t = (pos - base) as f32;
        let base = base as i64;
        if self.quality == Quality::Stepped || (t == 0.0 && self.as_is) {
            let i = seam.map_or(base, |s| s.map(base));
            let at = |c: &[f32]| usize::try_from(i).ok().and_then(|i| c.get(i)).copied().unwrap_or(0.0);
            let l = at(left);
            return [l, right.map_or(l, |r| at(r))];
        }
        match self.quality {
            Quality::Stepped => [0.0; 2],
            Quality::Linear => sum(left, right, base, &[1.0 - t, t], seam),
            Quality::Cubic => {
                // Through the two frames around it, with the slopes of their neighbours.
                let (t2, t3) = (t * t, t * t * t);
                let w = [0.5 * (2.0 * t2 - t - t3), 0.5 * (3.0 * t3 - 5.0 * t2 + 2.0), 0.5 * (4.0 * t2 - 3.0 * t3 + t), 0.5 * (t3 - t2)];
                sum(left, right, base - 1, &w, seam)
            }
            Quality::Sinc => self.banded(left, right, base, pos - pos.floor(), seam),
        }
    }

    fn banded(&self, left: &[f32], right: Option<&Vec<f32>>, base: i64, t: f64, seam: Option<&Seam>) -> [f32; 2] {
        let taps = self.kernel.taps;
        let x = t * PHASES as f64;
        let phase = (x as usize).min(PHASES - 1);
        let f = (x - phase as f64) as f32;
        let (a, b) = self.kernel.weights[phase * taps..(phase + 2) * taps].split_at(taps);
        let first = base - (taps / 2 - 1) as i64;
        let last = first + taps as i64 - 1;
        if first >= 0 && last < left.len() as i64 && seam.is_none_or(|s| s.is_plain(first, last)) {
            let range = first as usize..=last as usize;
            let l = dot(a, b, f, &left[range.clone()]);
            return [l, right.map_or(l, |r| dot(a, b, f, &r[range]))];
        }
        let mut out = [0.0f32; 2];
        for (k, (a, b)) in a.iter().zip(b).enumerate() {
            let i = first + k as i64;
            let Ok(i) = usize::try_from(seam.map_or(i, |s| s.map(i))) else { continue };
            let Some(l) = left.get(i) else { continue };
            let w = a + f * (b - a);
            out[0] += w * l;
            out[1] += w * right.map_or(*l, |r| r[i]);
        }
        out
    }
}

/// The frames from `first` on, weighted by `w`.
#[inline]
fn sum(left: &[f32], right: Option<&Vec<f32>>, first: i64, w: &[f32], seam: Option<&Seam>) -> [f32; 2] {
    let mut out = [0.0f32; 2];
    for (k, w) in w.iter().enumerate() {
        let i = first + k as i64;
        let Ok(i) = usize::try_from(seam.map_or(i, |s| s.map(i))) else { continue };
        let Some(l) = left.get(i) else { continue };
        out[0] += w * l;
        out[1] += w * right.map_or(*l, |r| r[i]);
    }
    out
}

/// The sum of `x` under weights mixed from `a` and `b`, four at a time for the compiler to do at once.
#[inline(always)]
fn dot(a: &[f32], b: &[f32], f: f32, x: &[f32]) -> f32 {
    let mut lanes = [0.0f32; 4];
    for ((a, b), x) in a.chunks_exact(4).zip(b.chunks_exact(4)).zip(x.chunks_exact(4)) {
        for k in 0..4 {
            lanes[k] += (a[k] + f * (b[k] - a[k])) * x[k];
        }
    }
    (lanes[0] + lanes[1]) + (lanes[2] + lanes[3])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sine(cycle: f64, n: usize) -> SampleData {
        SampleData::new(vec![(0..n).map(|i| (std::f64::consts::TAU * i as f64 / cycle).sin() as f32).collect()], 48_000.0)
    }

    /// Largest error of `quality` reading a sine of `cycle` frames.
    fn error(quality: Quality, cycle: f64) -> f64 {
        let data = sine(cycle, 4000);
        let reader = Reader::new(quality, 1.0);
        (0..999).fold(0.0, |worst: f64, i| {
            let pos = 1000.0 + f64::from(i) * 0.7371;
            let want = (std::f64::consts::TAU * pos / cycle).sin();
            worst.max((f64::from(reader.read(&data, pos, None)[0]) - want).abs())
        })
    }

    #[test]
    fn each_quality_is_closer_to_the_sound_than_the_one_before() {
        let errors = [Quality::Stepped, Quality::Linear, Quality::Cubic, Quality::Sinc].map(|q| error(q, 9.0));
        assert!(errors[0] > 0.4 && errors.windows(2).all(|e| e[1] < 0.5 * e[0]), "{errors:?}");
        assert!(errors[3] < 2e-3, "{errors:?}");
    }

    #[test]
    fn reading_fast_filters_what_would_alias() {
        // 12 kHz at three times the speed would fold down to 12 kHz.
        let data = sine(4.0, 20_000);
        let peak = |q: Quality| (0..500).fold(0.0f32, |m, i| m.max(Reader::new(q, 3.0).read(&data, 2000.3 + f64::from(i) * 3.0, None)[0].abs()));
        assert!(peak(Quality::Sinc) < 0.02 && peak(Quality::Stepped) > 0.9, "{}", peak(Quality::Sinc));
    }

    #[test]
    fn over_a_seam_the_loop_is_what_follows() {
        let data = SampleData::new(vec![vec![9.0, 1.0, 2.0, 3.0, 9.0]], 48_000.0);
        let read = |pos: f64, seam: Seam| Reader::new(Quality::Linear, 1.0).read(&data, pos, Some(&seam))[0];
        let forward = Seam { from: 1, to: 4, ping_pong: false, before: false, after: true };
        assert_eq!(read(3.5, forward), 2.0, "from 3 back to 1");
        assert_eq!(read(0.5, forward), 5.0, "the way in is the file");
        assert_eq!(read(0.5, Seam { before: true, ..forward }), 2.0);
        let ping_pong = Seam { ping_pong: true, ..forward };
        assert_eq!(read(3.5, ping_pong), 2.5, "from 3 back to 2");
        assert_eq!((-3..9).map(|i| Seam { before: true, ..ping_pong }.map(i)).collect::<Vec<_>>(), [1, 2, 3, 2, 1, 2, 3, 2, 1, 2, 3, 2]);
    }

    #[test]
    fn a_wave_of_one_cycle_loops_without_a_seam_to_be_heard() {
        let cycle = sine(64.0, 64);
        let seam = Seam { from: 0, to: 64, ping_pong: false, before: true, after: true };
        for i in 0..640 {
            let pos = f64::from(i) * 0.1;
            let got = f64::from(Reader::new(Quality::Sinc, 1.0).read(&cycle, pos, Some(&seam))[0]);
            assert!((got - (std::f64::consts::TAU * pos / 64.0).sin()).abs() < 1e-3, "at {pos}: {got}");
        }
    }

    #[test]
    fn outside_the_file_there_is_silence_and_stereo_stays_apart() {
        let data = SampleData::new(vec![vec![1.0; 64], vec![-0.5; 64]], 48_000.0);
        for quality in [Quality::Stepped, Quality::Linear, Quality::Cubic, Quality::Sinc] {
            let reader = Reader::new(quality, 1.0);
            assert_eq!(reader.read(&data, -90.5, None), [0.0; 2]);
            assert_eq!(reader.read(&data, 200.5, None), [0.0; 2]);
            let [l, r] = reader.read(&data, 31.4, None);
            assert!((l - 1.0).abs() < 1e-5 && (r + 0.5).abs() < 1e-5, "{quality:?}: {l} {r}");
        }
    }
}
