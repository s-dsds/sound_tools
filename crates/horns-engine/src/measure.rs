//! Measuring a recording: used to calibrate the instruments and to test them. Not for the audio
//! thread.

use std::f64::consts::TAU;

/// How alike `x` is to itself `lag` samples later, -1..=1.
fn likeness(x: &[f32], lag: usize) -> f64 {
    let n = x.len().saturating_sub(lag);
    let (mut ab, mut aa, mut bb) = (0.0f64, 0.0f64, 0.0f64);
    for (a, b) in x[..n].iter().zip(&x[lag..]) {
        let (a, b) = (f64::from(*a), f64::from(*b));
        ab += a * b;
        aa += a * a;
        bb += b * b;
    }
    ab / (aa * bb).sqrt().max(1e-30)
}

/// The best lag in a range, between samples by a parabola, and how good it is.
fn best(x: &[f32], from: usize, to: usize) -> (f64, f64) {
    let from = from.max(1);
    let all: Vec<f64> = (from - 1..=to + 1).map(|lag| likeness(x, lag)).collect();
    let i = (1..all.len() - 1).max_by(|a, b| all[*a].total_cmp(&all[*b])).unwrap_or(1);
    let (l, m, r) = (all[i - 1], all[i], all[i + 1]);
    let curve = l - 2.0 * m + r;
    let shift = if curve.abs() > 1e-15 { (0.5 * (l - r) / curve).clamp(-0.5, 0.5) } else { 0.0 };
    ((from - 1 + i) as f64 + shift, m)
}

/// Pitch of a steady sound expected near `hz` (within a third or so), or None when there is no
/// clear one, or when it is an octave off. Good to a fraction of a cent for a steady note of a
/// tenth of a second.
pub fn pitch(x: &[f32], hz: f64, rate: f64) -> Option<f64> {
    let period = rate / hz;
    let window = |periods: f64| &x[..x.len().min((period * periods) as usize)];
    let (one, clear) = best(window(6.0), (period * 0.78) as usize, (period * 1.27) as usize);
    if clear < 0.8 {
        return None;
    }
    // Sounding an octave up, it would repeat after half the time already.
    if likeness(window(6.0), (one * 0.5).round() as usize) > 0.985 {
        return None;
    }
    // Over several periods the error is divided by their number.
    let mut lag = one;
    for periods in [3.0, 9.0] {
        if (x.len() as f64) < 2.2 * periods * one {
            break;
        }
        let at = lag * periods;
        let (many, good) = best(window(2.2 * periods + 1.0), (at * (1.0 - 0.1 / periods)) as usize, (at * (1.0 + 0.1 / periods)) as usize + 1);
        if good < 0.7 {
            break;
        }
        lag = many / periods;
    }
    Some(rate / lag)
}

/// Cents from `hz` to `to`.
pub fn cents(hz: f64, to: f64) -> f64 {
    1200.0 * (to / hz).log2()
}

pub fn rms(x: &[f32]) -> f64 {
    (x.iter().map(|v| f64::from(*v).powi(2)).sum::<f64>() / x.len().max(1) as f64).sqrt()
}

pub fn db(x: f64) -> f64 {
    20.0 * x.max(1e-9).log10()
}

/// Amplitudes of the first `count` partials of `hz`, as peaks of sines.
pub fn partials(x: &[f32], hz: f64, rate: f64, count: usize) -> Vec<f64> {
    let n = x.len() as f64;
    (1..=count)
        .map(|k| {
            let w = TAU * hz * k as f64 / rate;
            let (mut re, mut im) = (0.0, 0.0);
            for (i, v) in x.iter().enumerate() {
                let hann = 0.5 - 0.5 * (TAU * (i as f64 + 0.5) / n).cos();
                let (s, c) = (w * i as f64).sin_cos();
                re += f64::from(*v) * hann * c;
                im += f64::from(*v) * hann * s;
            }
            4.0 / n * re.hypot(im)
        })
        .collect()
}

/// Where the middle of a harmonic sound's spectrum lies, in Hz (its centroid by amplitude, up to
/// 12 kHz or half the sample rate).
pub fn centroid(x: &[f32], hz: f64, rate: f64) -> f64 {
    let count = (12_000.0f64.min(0.47 * rate) / hz) as usize;
    let p = partials(x, hz, rate, count.max(1));
    let sum: f64 = p.iter().sum();
    p.iter().enumerate().map(|(i, a)| (i + 1) as f64 * hz * a).sum::<f64>() / sum.max(1e-30)
}

/// A Fourier transform of the points of `x` in place, as (real, imaginary). Their number is a power of two.
fn fft(x: &mut [(f64, f64)]) {
    let n = x.len();
    assert!(n.is_power_of_two());
    let mut j = 0;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j ^= bit;
        if i < j {
            x.swap(i, j);
        }
    }
    let mut len = 2;
    while len <= n {
        let turns: Vec<(f64, f64)> = (0..len / 2).map(|k| (-TAU * k as f64 / len as f64).sin_cos()).map(|(s, c)| (c, s)).collect();
        for part in x.chunks_exact_mut(len) {
            let (low, high) = part.split_at_mut(len / 2);
            for ((a, b), t) in low.iter_mut().zip(high).zip(&turns) {
                let turned = (b.0 * t.0 - b.1 * t.1, b.0 * t.1 + b.1 * t.0);
                (*a, *b) = ((a.0 + turned.0, a.1 + turned.1), (a.0 - turned.0, a.1 - turned.1));
            }
        }
        len *= 2;
    }
}

/// Power by frequency through a window whose skirts lie 92 dB down (Blackman and Harris), such that
/// the sum of a stretch is the mean square of what lies in it; and the width of a step in Hz.
pub fn powers(x: &[f32], rate: f64) -> (Vec<f64>, f64) {
    let n = (2 * x.len()).next_power_of_two().max(4);
    let turn = |i: usize| TAU * (i as f64 + 0.5) / x.len() as f64;
    let window = |i: usize| 0.35875 - 0.48829 * turn(i).cos() + 0.14128 * (2.0 * turn(i)).cos() - 0.01168 * (3.0 * turn(i)).cos();
    let mut all = vec![(0.0, 0.0); n];
    let mut weight = 0.0;
    for (i, (v, slot)) in x.iter().zip(&mut all).enumerate() {
        slot.0 = f64::from(*v) * window(i);
        weight += window(i).powi(2);
    }
    fft(&mut all);
    let scale = 2.0 / (n as f64 * weight.max(1e-30));
    (all[..n / 2].iter().map(|(re, im)| (re * re + im * im) * scale).collect(), rate / n as f64)
}

/// Level between two frequencies, in dB of the mean square.
pub fn band(x: &[f32], from: f64, to: f64, rate: f64) -> f64 {
    let (p, step) = powers(x, rate);
    10.0 * p.iter().enumerate().filter(|(i, _)| (from..to).contains(&(*i as f64 * step))).map(|(_, v)| v).sum::<f64>().max(1e-18).log10()
}

/// How far everything between `from` and `to` Hz that is no partial of `hz` lies under the whole
/// sound, in dB. Half a second or more is wanted, and a note that does not move: the partials of
/// a vibrato would count as noise.
pub fn off_harmonic(x: &[f32], hz: f64, rate: f64, from: f64, to: f64) -> f64 {
    let (p, step) = powers(x, rate);
    // The window spreads a line over four steps of 1 / its length to each side.
    let near = 4.5 * rate / x.len() as f64;
    let (mut off, mut all) = (0.0, 0.0);
    for (i, v) in p.iter().enumerate() {
        let f = i as f64 * step;
        all += v;
        let partial = (f / hz).round().max(1.0) * hz;
        if (from..to).contains(&f) && f > 30.0 && (f - partial).abs() > near {
            off += v;
        }
    }
    10.0 * (off / f64::max(all, 1e-30)).max(1e-18).log10()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(hz: f64, rate: f64, of: &[f64]) -> Vec<f32> {
        let at = |i: usize| of.iter().enumerate().map(|(k, a)| a * (TAU * hz * (k + 1) as f64 * i as f64 / rate).sin()).sum::<f64>() as f32;
        (0..rate as usize / 4).map(at).collect()
    }

    #[test]
    fn a_known_pitch_is_found_to_a_tenth_of_a_cent_and_a_wrong_octave_refused() {
        for hz in [82.4, 233.1, 440.3, 1046.5, 1174.0] {
            for off in [-60.0, 0.0, 35.0f64] {
                let real = hz * (off / 1200.0).exp2();
                let found = pitch(&tone(real, 48_000.0, &[0.2, 1.0, 0.6]), hz, 48_000.0).unwrap();
                assert!(cents(real, found).abs() < 0.1, "{real}: {found}");
            }
        }
        assert_eq!(pitch(&tone(880.0, 48_000.0, &[1.0, 0.5]), 440.0, 48_000.0), None);
        assert_eq!(pitch(&tone(220.0, 48_000.0, &[1.0, 0.5]), 440.0, 48_000.0), None);
    }

    #[test]
    fn partials_and_their_centre_are_what_was_put_in() {
        let x = tone(300.0, 48_000.0, &[0.5, 0.25, 0.25]);
        let p = partials(&x, 300.0, 48_000.0, 4);
        assert!((p[0] - 0.5).abs() < 0.005 && (p[2] - 0.25).abs() < 0.005 && p[3] < 0.002, "{p:?}");
        assert!((centroid(&x, 300.0, 48_000.0) - 525.0).abs() < 8.0);
    }

    #[test]
    fn what_lies_between_the_partials_is_found_and_the_partials_are_not() {
        let rate = 48_000.0;
        let mut x = tone(300.0, rate, &[0.5, 0.25]);
        x.extend_from_within(..);
        assert!(off_harmonic(&x, 300.0, rate, 0.0, rate) < -85.0, "{}", off_harmonic(&x, 300.0, rate, 0.0, rate));
        assert!((band(&x, 200.0, 400.0, rate) - db(0.5 / 2f64.sqrt())).abs() < 0.05);
        for (i, v) in x.iter_mut().enumerate() {
            *v += (0.005 * (TAU * 4400.0 * i as f64 / rate).sin()) as f32;
        }
        let want = db(0.005 / (0.25f64 + 0.0625).sqrt());
        assert!((off_harmonic(&x, 300.0, rate, 0.0, rate) - want).abs() < 0.1, "{want}");
        assert!(off_harmonic(&x, 300.0, rate, 0.0, 4000.0) < -85.0);
    }
}
