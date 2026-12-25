//! Offline measurements of rendered strings, for the tests and the tuning tools: pitch, partials,
//! decay times, brightness, attack. Allocates freely; never use it on the audio thread.

use std::f64::consts::{PI, TAU};

/// Floor for levels in dB, so silence stays a number.
pub const FLOOR_DB: f64 = -180.0;

pub fn to_db(gain: f64) -> f64 {
    if gain > 1e-9 {
        20.0 * gain.log10()
    } else {
        FLOOR_DB
    }
}
pub fn cents(a: f64, b: f64) -> f64 {
    1200.0 * (a / b).log2()
}
pub fn peak(x: &[f32]) -> f64 {
    x.iter().fold(0.0, |m, v| m.max(f64::from(v.abs())))
}
pub fn rms(x: &[f32]) -> f64 {
    (x.iter().map(|v| f64::from(*v).powi(2)).sum::<f64>() / x.len().max(1) as f64).sqrt()
}

/// Amplitude and phase of the sine at `hz` in a Hann window of `len` frames from `start`. Frames
/// past the end count as silence.
pub fn tone(x: &[f32], rate: f64, hz: f64, start: usize, len: usize) -> (f64, f64) {
    let w = TAU * hz / rate;
    let (mut re, mut im, mut sum) = (0.0, 0.0, 0.0);
    for i in 0..len {
        let window = 0.5 - 0.5 * (TAU * (i as f64 + 0.5) / len as f64).cos();
        let v = f64::from(x.get(start + i).copied().unwrap_or(0.0)) * window;
        let (sin, cos) = (w * (start + i) as f64).sin_cos();
        re += v * cos;
        im -= v * sin;
        sum += window;
    }
    (2.0 * (re * re + im * im).sqrt() / sum, im.atan2(re))
}

/// The frequency of the partial near `hz`, from how its phase moves between two windows of `len`
/// frames. The partial has to be the strongest thing within about 2 * rate / len of `hz`.
pub fn frequency(x: &[f32], rate: f64, hz: f64, start: usize, len: usize) -> f64 {
    let mut f = hz;
    // Coarse first (a short hop cannot be off by a whole turn), then finer.
    for hop in [len / 8, len / 3, len] {
        let (a, b) = (tone(x, rate, f, start, len).1, tone(x, rate, f, start + hop, len).1);
        let turn = (b - a + PI).rem_euclid(TAU) - PI;
        f += turn / TAU * rate / hop as f64;
    }
    f
}

/// Seconds for the partial at `hz` to fall 60 dB, from a line through its level between `from` and
/// `to` seconds, in windows of `window` seconds. Levels more than 70 dB under the first are left
/// out. Infinite if it does not fall.
pub fn t60(x: &[f32], rate: f64, hz: f64, from: f64, to: f64, window: f64) -> f64 {
    let len = (window * rate) as usize;
    let steps = 24;
    let mut points: Vec<(f64, f64)> = vec![];
    for i in 0..steps {
        let t = from + (to - from) * i as f64 / (steps - 1) as f64;
        let db = to_db(tone(x, rate, hz, (t * rate) as usize, len).0);
        if points.first().is_none_or(|p| db > p.1 - 70.0) && db > -150.0 {
            points.push((t, db));
        }
    }
    let n = points.len() as f64;
    let (mt, md) = (points.iter().map(|p| p.0).sum::<f64>() / n, points.iter().map(|p| p.1).sum::<f64>() / n);
    let along = points.iter().map(|p| (p.0 - mt).powi(2)).sum::<f64>();
    let slope = points.iter().map(|p| (p.0 - mt) * (p.1 - md)).sum::<f64>() / along;
    if slope < 0.0 {
        -60.0 / slope
    } else {
        f64::INFINITY
    }
}

/// In-place radix-2 FFT of (re, im) pairs; the length must be a power of two.
pub fn fft(data: &mut [(f64, f64)]) {
    let n = data.len();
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
        for k in 0..len / 2 {
            let (s, c) = (-TAU * k as f64 / len as f64).sin_cos();
            for start in (0..n).step_by(len) {
                let (a, b) = (data[start + k], data[start + k + len / 2]);
                let t = (b.0 * c - b.1 * s, b.0 * s + b.1 * c);
                data[start + k] = (a.0 + t.0, a.1 + t.1);
                data[start + k + len / 2] = (a.0 - t.0, a.1 - t.1);
            }
        }
        len <<= 1;
    }
}

/// Magnitudes of a Hann window of `len` frames (a power of two) from `start`; bin k is at
/// k * rate / len Hz, a full scale sine reads 1.
pub fn spectrum(x: &[f32], start: usize, len: usize) -> Vec<f64> {
    let mut data: Vec<(f64, f64)> = (0..len)
        .map(|i| {
            let w = 0.5 - 0.5 * (TAU * i as f64 / len as f64).cos();
            (f64::from(x.get(start + i).copied().unwrap_or(0.0)) * w, 0.0)
        })
        .collect();
    fft(&mut data);
    data[..len / 2].iter().map(|(re, im)| (re * re + im * im).sqrt() * 4.0 / len as f64).collect()
}

/// Middle of the power spectrum in Hz.
pub fn centroid(x: &[f32], rate: f64, start: usize, len: usize) -> f64 {
    let (mut num, mut den) = (0.0, 1e-30);
    for (k, m) in spectrum(x, start, len).iter().enumerate() {
        num += m * m * k as f64 * rate / len as f64;
        den += m * m;
    }
    num / den
}

/// Power between two frequencies over the whole of a window, as a level in dB (a full scale sine
/// is at -3).
pub fn band_db(x: &[f32], rate: f64, start: usize, len: usize, low: f64, high: f64) -> f64 {
    let bin = rate / len as f64;
    // A Hann window spreads a sine's power over 1.5 bins.
    let within = |k: usize| (low..high).contains(&(k as f64 * bin));
    let lines = spectrum(x, start, len);
    let power: f64 = lines.iter().enumerate().filter(|(k, _)| within(*k)).map(|(_, m)| m * m * 0.5 / 1.5).sum();
    to_db(power.sqrt())
}

/// Seconds until the signal first reaches `share` of the highest peak of its first `within`
/// seconds.
pub fn attack(x: &[f32], rate: f64, share: f64, within: f64) -> f64 {
    let head = &x[..((within * rate) as usize).min(x.len())];
    let top = peak(head) * share;
    head.iter().position(|v| f64::from(v.abs()) >= top).unwrap_or(0) as f64 / rate
}

/// The largest jump between two frames, against the largest value nearby (2 ms either way), over a
/// stretch: a click is above what the sound itself does.
pub fn roughest(x: &[f32], from: usize, to: usize) -> f64 {
    let mut worst = 0.0f64;
    for i in from.max(2)..to.min(x.len()) {
        let bend = f64::from(x[i]) - 2.0 * f64::from(x[i - 1]) + f64::from(x[i - 2]);
        worst = worst.max(bend.abs());
    }
    worst
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_decaying_sine_is_measured_as_what_it_is() {
        let rate = 48_000.0;
        let x: Vec<f32> = (0..96_000)
            .map(|i| {
                let t = i as f64 / rate;
                (0.5 * 10f64.powf(-3.0 * t / 1.7) * (TAU * 97.31 * t).sin()) as f32
            })
            .collect();
        assert!(cents(frequency(&x, rate, 96.0, 0, 16_384), 97.31).abs() < 0.05);
        let t = t60(&x, rate, 97.31, 0.0, 1.0, 0.1);
        assert!((t - 1.7).abs() < 0.01, "{t}");
    }
}
