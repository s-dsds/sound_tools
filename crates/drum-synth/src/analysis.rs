//! Offline measurements of drum hits, for the tests and the tuning tools: levels, decay times,
//! band energies, spectral centroid, pitch, onsets, and a distance between two hits' band-energy
//! envelopes. Allocates freely; never use it on the audio thread.

use dsp_kit::filter::{Svf, SvfCoefs};
use std::f64::consts::PI;

/// Floor for levels in dB, so silence stays a number.
pub const FLOOR_DB: f32 = -150.0;

pub fn to_db(gain: f32) -> f32 {
    if gain > 0.0 {
        (20.0 * gain.log10()).max(FLOOR_DB)
    } else {
        FLOOR_DB
    }
}

pub fn peak(x: &[f32]) -> f32 {
    x.iter().fold(0.0f32, |m, v| m.max(v.abs()))
}

pub fn rms(x: &[f32]) -> f32 {
    if x.is_empty() {
        return 0.0;
    }
    (x.iter().map(|v| f64::from(*v) * f64::from(*v)).sum::<f64>() / x.len() as f64).sqrt() as f32
}

/// Mean of the signal (its DC).
pub fn mean(x: &[f32]) -> f32 {
    if x.is_empty() {
        return 0.0;
    }
    (x.iter().map(|v| f64::from(*v)).sum::<f64>() / x.len() as f64) as f32
}

/// RMS level in dB of consecutive frames `hop` seconds long.
pub fn envelope_db(x: &[f32], sample_rate: f64, hop: f64) -> Vec<f32> {
    let n = ((hop * sample_rate).round() as usize).max(1);
    x.chunks(n).map(|c| to_db(rms(c))).collect()
}

/// Where a hit starts: the first frame within 30 dB of its peak, moved back to where the sound
/// first rises out of the noise just before it.
pub fn onset(x: &[f32]) -> usize {
    let p = peak(x);
    let first = x.iter().position(|v| v.abs() >= p * 0.03).unwrap_or(0);
    let quiet = p * 0.003;
    let mut i = first;
    while i > 0 && first - i < 2000 && x[i - 1].abs() > quiet {
        i -= 1;
    }
    i
}

/// Seconds from the start until the level (in 5 ms frames) last falls `drop` dB below its
/// peak, without counting anything after it has stayed below for `hold` seconds. `None` if it
/// never falls that far.
pub fn time_to_drop(x: &[f32], sample_rate: f64, drop: f32) -> Option<f64> {
    let hop = 0.005;
    let env = envelope_db(x, sample_rate, hop);
    let top = env.iter().cloned().fold(FLOOR_DB, f32::max);
    let last = env.iter().rposition(|&v| v > top - drop)?;
    (last + 1 < env.len()).then_some((last + 1) as f64 * hop)
}

/// Decay rate of an envelope in dB (frames `hop` seconds apart) as a T60: measured between 5
/// and 35 dB below its peak (25 if the noise floor is closer), extrapolated to 60 dB. Robust to
/// recordings with a noise floor and to two-stage decays (it measures the first stage).
pub fn t60_of(env: &[f32], hop: f64) -> Option<f64> {
    let (p, &top) = env.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1))?;
    let floor = env[p..].iter().cloned().fold(top, f32::min);
    let depth = if top - floor > 45.0 { 35.0 } else if top - floor > 32.0 { 25.0 } else { return None };
    let a = p + env[p..].iter().position(|&v| v < top - 5.0)?;
    let b = p + env[p..].iter().position(|&v| v < top - depth)?;
    let seconds = (b - a).max(1) as f64 * hop;
    Some(seconds * 60.0 / f64::from(depth - 5.0))
}

/// Six named bands for reports: (name, low Hz, high Hz).
pub const NAMED_BANDS: [(&str, f64, f64); 6] = [
    ("sub", 0.0, 80.0),
    ("low", 80.0, 250.0),
    ("low-mid", 250.0, 800.0),
    ("mid", 800.0, 3000.0),
    ("high", 3000.0, 8000.0),
    ("air", 8000.0, f64::INFINITY),
];

/// The signal through a 4th-order band between `low` and `high` Hz (either may be open: 0 or
/// infinite).
pub fn band(x: &[f32], sample_rate: f64, low: f64, high: f64) -> Vec<f32> {
    let q = std::f64::consts::FRAC_1_SQRT_2;
    let hp = (low > 0.0).then(|| SvfCoefs::new(low, q, sample_rate));
    let lp = (high.is_finite() && high < 0.49 * sample_rate).then(|| SvfCoefs::new(high, q, sample_rate));
    let mut f = [Svf::default(); 4];
    x.iter()
        .map(|&v| {
            let mut y = v;
            if let Some(c) = &hp {
                y = f[0].tick(c, y).high;
                y = f[1].tick(c, y).high;
            }
            if let Some(c) = &lp {
                y = f[2].tick(c, y).low;
                y = f[3].tick(c, y).low;
            }
            y
        })
        .collect()
}

/// Per named band: share of the hit's energy (0..1) and T60 (see [`t60_of`]).
pub fn named_bands(x: &[f32], sample_rate: f64) -> Vec<(&'static str, f32, Option<f64>)> {
    let bands: Vec<Vec<f32>> = NAMED_BANDS.iter().map(|&(_, lo, hi)| band(x, sample_rate, lo, hi)).collect();
    let energy: Vec<f64> = bands.iter().map(|b| b.iter().map(|v| f64::from(*v).powi(2)).sum()).collect();
    let total: f64 = energy.iter().sum::<f64>().max(1e-30);
    NAMED_BANDS
        .iter()
        .zip(bands.iter().zip(&energy))
        .map(|(&(name, ..), (b, e))| (name, (e / total) as f32, t60_of(&envelope_db(b, sample_rate, 0.005), 0.005)))
        .collect()
}

/// In-place radix-2 FFT of (re, im) pairs; the length must be a power of two.
pub fn fft(data: &mut [(f64, f64)]) {
    let n = data.len();
    if n < 2 {
        return;
    }
    let mut j = 0;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j |= bit;
        if i < j {
            data.swap(i, j);
        }
    }
    let mut len = 2;
    while len <= n {
        let w = -2.0 * PI / len as f64;
        for start in (0..n).step_by(len) {
            for k in 0..len / 2 {
                let (s, c) = (w * k as f64).sin_cos();
                let (a, b) = (data[start + k], data[start + k + len / 2]);
                let t = (b.0 * c - b.1 * s, b.0 * s + b.1 * c);
                data[start + k] = (a.0 + t.0, a.1 + t.1);
                data[start + k + len / 2] = (a.0 - t.0, a.1 - t.1);
            }
        }
        len <<= 1;
    }
}

/// Magnitude spectrum of `len` frames (a power of two) from `start`, Hann-windowed; bin k is at
/// k · sample_rate / len Hz. Frames past the end count as silence.
pub fn spectrum(x: &[f32], start: usize, len: usize) -> Vec<f64> {
    let mut data: Vec<(f64, f64)> = (0..len)
        .map(|i| {
            let w = 0.5 - 0.5 * (2.0 * PI * i as f64 / len as f64).cos();
            (f64::from(x.get(start + i).copied().unwrap_or(0.0)) * w, 0.0)
        })
        .collect();
    fft(&mut data);
    data[..len / 2].iter().map(|(re, im)| (re * re + im * im).sqrt()).collect()
}

/// Spectral centroid in Hz of a Hann window `len` frames long starting at `start`.
pub fn centroid(x: &[f32], sample_rate: f64, start: usize, len: usize) -> f64 {
    let s = spectrum(x, start, len);
    let (mut num, mut den) = (0.0, 0.0);
    for (k, m) in s.iter().enumerate() {
        let p = m * m;
        num += p * k as f64 * sample_rate / len as f64;
        den += p;
    }
    if den > 0.0 {
        num / den
    } else {
        0.0
    }
}

/// The strongest spectral peaks between `low` and `high` Hz in a window, as (Hz, dB below the
/// strongest), strongest first, at most `count`. Peak positions are interpolated.
pub fn peaks(x: &[f32], sample_rate: f64, start: usize, len: usize, low: f64, high: f64, count: usize) -> Vec<(f64, f32)> {
    let s = spectrum(x, start, len);
    let bin = sample_rate / len as f64;
    let mut found: Vec<(f64, f64)> = (1..s.len() - 1)
        .filter(|&k| {
            let hz = k as f64 * bin;
            hz >= low && hz <= high && s[k] > s[k - 1] && s[k] >= s[k + 1] && s[k] > 0.0
        })
        .map(|k| {
            let (a, b, c) = (s[k - 1].max(1e-30).ln(), s[k].ln(), s[k + 1].max(1e-30).ln());
            let d = a - 2.0 * b + c;
            let offset = if d.abs() > 1e-12 { 0.5 * (a - c) / d } else { 0.0 };
            ((k as f64 + offset.clamp(-0.5, 0.5)) * bin, s[k])
        })
        .collect();
    found.sort_by(|a, b| b.1.total_cmp(&a.1));
    let top = found.first().map_or(1.0, |p| p.1);
    found.into_iter().take(count).map(|(hz, m)| (hz, to_db((m / top) as f32))).collect()
}

/// Rough fundamental of a pitched drum: the strongest spectral peak between `low` and `high`
/// Hz from 20 to 200 ms after the start (after the bend, while the note rings).
pub fn fundamental(x: &[f32], sample_rate: f64, low: f64, high: f64) -> Option<f64> {
    let start = (0.02 * sample_rate) as usize;
    let len = (0.18 * sample_rate) as usize;
    let size = len.next_power_of_two() * 2;
    let window: Vec<f32> = x.iter().skip(start).take(len).copied().collect();
    if window.is_empty() {
        return None;
    }
    peaks(&window, sample_rate, 0, size, low, high, 1).first().map(|p| p.0)
}

/// Pitch of the mode near `near` Hz at `time` seconds: the signal is band-passed around it
/// (about half an octave either side), and the period is measured between the rising zero crossings around
/// that time. Follows bends.
pub fn pitch_at(x: &[f32], sample_rate: f64, near: f64, time: f64) -> Option<f64> {
    // Narrow enough to keep out the next mode up (about 1.5 times higher on a drum).
    let filtered = band(x, sample_rate, near / 1.4, near * 1.35);
    let mut crossings = vec![];
    for i in 1..filtered.len() {
        let (a, b) = (filtered[i - 1], filtered[i]);
        if a < 0.0 && b >= 0.0 {
            crossings.push((i - 1) as f64 + f64::from(a / (a - b)));
        }
    }
    let at = time * sample_rate;
    let k = crossings.iter().position(|&c| c > at)?;
    // The period around `at`: a pair of periods if they are there, for a steadier reading.
    let (a, b) = match k {
        0 => (crossings[0], *crossings.get(1)?),
        _ => (crossings[k - 1], crossings[k]),
    };
    let hz = sample_rate / (b - a);
    (hz > near / 1.6 && hz < near * 1.6).then_some(hz)
}

/// Times (seconds) where the level jumps up by at least `rise` dB within a couple of
/// milliseconds, at least `gap` seconds apart, ignoring anything more than 40 dB under the peak.
pub fn onsets(x: &[f32], sample_rate: f64, rise: f32, gap: f64) -> Vec<f64> {
    let hop = 0.001;
    let env = envelope_db(x, sample_rate, hop);
    let top = env.iter().cloned().fold(FLOOR_DB, f32::max);
    let mut out: Vec<f64> = vec![];
    for i in 0..env.len() {
        let before = if i >= 2 { env[i - 2] } else { FLOOR_DB };
        let before = before.max(if i >= 3 { env[i - 3] } else { FLOOR_DB });
        if env[i] > top - 40.0 && env[i] - before >= rise {
            let t = i as f64 * hop;
            if out.last().is_none_or(|&last| t - last >= gap) {
                out.push(t);
            }
        }
    }
    out
}

/// Splits a recording of several hits into single hits: (start, end) frames of each hit that
/// rises within 30 dB of the loudest, ending where the next one starts.
pub fn split_hits(x: &[f32], sample_rate: f64) -> Vec<(usize, usize)> {
    let hop = 0.005;
    let n = (hop * sample_rate) as usize;
    let env = envelope_db(x, sample_rate, hop);
    let top = env.iter().cloned().fold(FLOOR_DB, f32::max);
    let mut starts = vec![];
    let mut i = 0;
    while i < env.len() {
        let before = env[i.saturating_sub(3)..i].iter().cloned().fold(FLOOR_DB, f32::max);
        if env[i] > top - 30.0 && env[i] - before > 12.0 {
            // Back to the first frame of the rise.
            let mut s = i;
            while s > 0 && env[s - 1] < env[s] - 3.0 && env[s - 1] > before - 1.0 {
                s -= 1;
            }
            starts.push(s * n);
            i += (0.08 / hop) as usize;
        } else {
            i += 1;
        }
    }
    let mut hits: Vec<(usize, usize)> = vec![];
    for (k, &s) in starts.iter().enumerate() {
        let end = starts.get(k + 1).copied().unwrap_or(x.len());
        // Start a little before the onset so the attack is whole.
        let s = s.saturating_sub((0.003 * sample_rate) as usize);
        hits.push((s, end.saturating_sub((0.002 * sample_rate) as usize).max(s + 1)));
    }
    hits
}

/// Bands and time spans for [`noisiness_grid`]: (low Hz, high Hz) and (from s, to s).
pub const NOISE_BANDS: [(f64, f64); 4] = [(500.0, 2000.0), (2000.0, 5000.0), (5000.0, 10_000.0), (10_000.0, 16_000.0)];
pub const NOISE_SPANS: [(f64, f64); 4] = [(0.0, 0.05), (0.05, 0.2), (0.2, 0.6), (0.6, 1.5)];

/// Spectral flatness of white noise (e^-γ): what [`noisiness`] divides by.
const NOISE_FLATNESS: f64 = 0.561_459_5;

/// How much a band of a hit is a noise continuum rather than a few clean partials: the spectral
/// flatness (geometric over arithmetic mean of the power of the FFT bins in the band) of
/// windows about 40 ms long, half overlapping, from `from` to `to` seconds, averaged and divided
/// by white noise's. About 1 for noise, towards 0 for separate lines with dark gaps between
/// them; a single decaying mode wider than a bin counts as a little noisy, as it sounds.
/// Windows where the band is more than 40 dB under its loudest window are left out (recording
/// hiss is flat too); `None` if none is left.
pub fn noisiness(x: &[f32], sample_rate: f64, low: f64, high: f64, from: f64, to: f64) -> Option<f32> {
    flatness(&power_windows(x, sample_rate), sample_rate, low, high, from, to)
}

/// [`noisiness`] of every band in [`NOISE_BANDS`] over every span in [`NOISE_SPANS`]: [span][band].
pub fn noisiness_grid(x: &[f32], sample_rate: f64) -> Vec<Vec<Option<f32>>> {
    let windows = power_windows(x, sample_rate);
    NOISE_SPANS
        .iter()
        .map(|&(from, to)| NOISE_BANDS.iter().map(|&(lo, hi)| flatness(&windows, sample_rate, lo, hi, from, to)).collect())
        .collect()
}

/// The windows [`noisiness`] looks at: their length, and the start and bin powers of each.
struct PowerWindows {
    len: usize,
    windows: Vec<(usize, Vec<f64>)>,
}

fn power_windows(x: &[f32], sample_rate: f64) -> PowerWindows {
    let len = ((0.04 * sample_rate) as usize).next_power_of_two();
    let mut windows = vec![];
    let mut start = 0;
    while start + len <= x.len() {
        windows.push((start, spectrum(x, start, len).iter().map(|m| m * m + 1e-30).collect()));
        start += len / 2;
    }
    PowerWindows { len, windows }
}

fn flatness(w: &PowerWindows, sample_rate: f64, low: f64, high: f64, from: f64, to: f64) -> Option<f32> {
    let len = w.len;
    let bin = sample_rate / len as f64;
    let (k0, k1) = (((low / bin).ceil() as usize).max(1), ((high / bin).floor() as usize).min(len / 2 - 1));
    if k1 <= k0 || w.windows.is_empty() {
        return None;
    }
    // (start of the window, band power, flatness) of every window over the whole hit, so the gate
    // knows the band's loudest.
    let windows: Vec<(usize, f64, f64)> = w
        .windows
        .iter()
        .map(|(start, power)| {
            let power = &power[k0..=k1];
            let mean = power.iter().sum::<f64>() / power.len() as f64;
            let geo = (power.iter().map(|p| p.ln()).sum::<f64>() / power.len() as f64).exp();
            (*start, mean, geo / mean)
        })
        .collect();
    let top = windows.iter().map(|w| w.1).fold(0.0, f64::max);
    let chosen: Vec<f64> = windows
        .iter()
        .filter(|(start, power, _)| {
            let centre = (*start + len / 2) as f64 / sample_rate;
            centre >= from && centre < to && *power > top * 1e-4
        })
        .map(|w| w.2)
        .collect();
    (!chosen.is_empty()).then(|| (chosen.iter().sum::<f64>() / chosen.len() as f64 / NOISE_FLATNESS) as f32)
}

/// Band-energy envelopes for comparing hits: `bands` log-spaced bands from `low` to `high` Hz,
/// in frames of `hop` seconds, `frames` long, in dB relative to the loudest band-frame and
/// floored `range` dB below it.
pub struct Envelopes {
    pub centres: Vec<f64>,
    /// [frame][band], dB.
    pub db: Vec<Vec<f32>>,
}

pub fn envelopes(x: &[f32], sample_rate: f64, bands: usize, low: f64, high: f64, hop: f64, frames: usize, range: f32) -> Envelopes {
    let n = ((hop * sample_rate).round() as usize).max(1);
    let ratio = (high / low).powf(1.0 / (bands - 1) as f64);
    let centres: Vec<f64> = (0..bands).map(|b| low * ratio.powi(b as i32)).collect();
    // Bandwidth of one band, in octaves, sets the Q of the two band-passes in series.
    let width = ratio.log2();
    let q = 1.0 / (2f64.powf(width / 2.0) - 2f64.powf(-width / 2.0)) * 0.7;
    let mut db = vec![vec![FLOOR_DB; bands]; frames];
    for (b, &c) in centres.iter().enumerate() {
        if c >= 0.47 * sample_rate {
            continue;
        }
        let coefs = SvfCoefs::new(c, q, sample_rate);
        let (mut f1, mut f2) = (Svf::default(), Svf::default());
        let mut sum = 0.0f64;
        let mut count = 0;
        let mut frame = 0;
        for i in 0..frames * n {
            let v = x.get(i).copied().unwrap_or(0.0);
            let y = f2.tick(&coefs, f1.tick(&coefs, v).band_unity()).band_unity();
            sum += f64::from(y) * f64::from(y);
            count += 1;
            if count == n {
                db[frame][b] = to_db((sum / n as f64).sqrt() as f32);
                frame += 1;
                sum = 0.0;
                count = 0;
            }
        }
    }
    let top = db.iter().flatten().cloned().fold(FLOOR_DB, f32::max);
    for row in &mut db {
        for v in row.iter_mut() {
            *v = (*v - top).max(-range);
        }
    }
    Envelopes { centres, db }
}

/// Mean absolute difference in dB between two sets of envelopes over their common frames, in
/// total and per band.
pub fn distance(a: &Envelopes, b: &Envelopes) -> (f32, Vec<f32>) {
    let frames = a.db.len().min(b.db.len());
    let bands = a.centres.len().min(b.centres.len());
    let mut per_band = vec![0.0f32; bands];
    for f in 0..frames {
        for (k, d) in per_band.iter_mut().enumerate() {
            *d += (a.db[f][k] - b.db[f][k]).abs();
        }
    }
    for d in &mut per_band {
        *d /= frames.max(1) as f32;
    }
    let total = per_band.iter().sum::<f32>() / bands.max(1) as f32;
    (total, per_band)
}

/// Momentary loudness, the loudest 400 ms, in LUFS (ITU-R BS.1770 K-weighting, one channel).
pub fn loudness(x: &[f32], sample_rate: f64) -> f32 {
    let shelf = Biquad::high_shelf(1681.974_450_955_533, 3.999_843_853_973_347, 0.707_175_236_955_419_6, sample_rate);
    let high = Biquad::high_pass(38.135_470_876_024_44, 0.500_327_037_323_877_3, sample_rate);
    let (mut s1, mut s2) = ([0.0f64; 4], [0.0f64; 4]);
    let weighted: Vec<f64> = x.iter().map(|&v| high.tick(&mut s2, shelf.tick(&mut s1, f64::from(v)))).collect();
    let window = (0.4 * sample_rate) as usize;
    let hop = (0.01 * sample_rate) as usize;
    let mut best = 0.0f64;
    let mut start = 0;
    loop {
        let end = (start + window).min(weighted.len());
        let power = weighted[start..end].iter().map(|v| v * v).sum::<f64>() / window as f64;
        best = best.max(power);
        if end == weighted.len() {
            break;
        }
        start += hop;
    }
    if best > 0.0 {
        (-0.691 + 10.0 * best.log10()) as f32
    } else {
        FLOOR_DB
    }
}

struct Biquad {
    b: [f64; 3],
    a: [f64; 2],
}

impl Biquad {
    fn high_shelf(f0: f64, gain_db: f64, q: f64, sr: f64) -> Self {
        let a = 10f64.powf(gain_db / 40.0);
        let w = 2.0 * PI * f0 / sr;
        let alpha = w.sin() / (2.0 * q);
        let c = w.cos();
        let sa = 2.0 * a.sqrt() * alpha;
        let a0 = (a + 1.0) - (a - 1.0) * c + sa;
        Self {
            b: [
                a * ((a + 1.0) + (a - 1.0) * c + sa) / a0,
                -2.0 * a * ((a - 1.0) + (a + 1.0) * c) / a0,
                a * ((a + 1.0) + (a - 1.0) * c - sa) / a0,
            ],
            a: [2.0 * ((a - 1.0) - (a + 1.0) * c) / a0, ((a + 1.0) - (a - 1.0) * c - sa) / a0],
        }
    }

    fn high_pass(f0: f64, q: f64, sr: f64) -> Self {
        let w = 2.0 * PI * f0 / sr;
        let alpha = w.sin() / (2.0 * q);
        let c = w.cos();
        let a0 = 1.0 + alpha;
        Self {
            b: [(1.0 + c) / 2.0 / a0, -(1.0 + c) / a0, (1.0 + c) / 2.0 / a0],
            a: [-2.0 * c / a0, (1.0 - alpha) / a0],
        }
    }

    /// Direct form I; state is (x1, x2, y1, y2).
    fn tick(&self, s: &mut [f64; 4], x: f64) -> f64 {
        let y = self.b[0] * x + self.b[1] * s[0] + self.b[2] * s[1] - self.a[0] * s[2] - self.a[1] * s[3];
        *s = [x, s[0], y, s[2]];
        y
    }
}

/// A coarse picture of a hit: level in dB (relative to the loudest cell) of `bands` log-spaced
/// bands from `low` to `high` Hz, in frames `hop` seconds long starting at each of `times`.
pub fn grid(x: &[f32], sample_rate: f64, times: &[f64], hop: f64, bands: usize, low: f64, high: f64) -> (Vec<f64>, Vec<Vec<f32>>) {
    let last = times.iter().cloned().fold(0.0, f64::max);
    let frames = ((last + 0.02) / hop).ceil() as usize;
    let env = envelopes(x, sample_rate, bands, low, high, hop, frames, 90.0);
    let rows = times
        .iter()
        .map(|&t| {
            let f = ((t / hop + 1e-6) as usize).min(frames - 1);
            env.db[f].clone()
        })
        .collect();
    (env.centres, rows)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn noisiness_is_about_1_for_noise_and_near_0_for_a_few_sines() {
        let sr = 48_000.0;
        let mut seed = 1u32;
        let noise: Vec<f32> = (0..48_000)
            .map(|_| {
                seed ^= seed << 13;
                seed ^= seed >> 17;
                seed ^= seed << 5;
                seed as f32 / u32::MAX as f32 - 0.5
            })
            .collect();
        let sines: Vec<f32> = (0..48_000)
            .map(|i| {
                let t = i as f64 / sr;
                [2500.0, 3100.0, 4200.0].iter().map(|f| (2.0 * PI * f * t).sin() as f32).sum::<f32>()
            })
            .collect();
        let n = noisiness(&noise, sr, 2000.0, 5000.0, 0.0, 1.0).unwrap();
        let s = noisiness(&sines, sr, 2000.0, 5000.0, 0.0, 1.0).unwrap();
        assert!((0.85..1.15).contains(&n), "noise: {n:.2}");
        assert!(s < 0.1, "sines: {s:.2}");
        assert!(noisiness(&noise, sr, 2000.0, 5000.0, 2.0, 3.0).is_none(), "nothing after the end");
    }
}
