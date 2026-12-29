//! Spectra of what comes out.
#![allow(dead_code)] // Each test file uses its own part.

use super::SR;
use std::f64::consts::TAU;

/// In place; the length is a power of two.
fn fft(x: &mut [(f64, f64)]) {
    let n = x.len();
    let mut j = 0;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j |= bit;
        if i < j {
            x.swap(i, j);
        }
    }
    let mut len = 2;
    while len <= n {
        for k in 0..len / 2 {
            let (s, c) = (-TAU * k as f64 / len as f64).sin_cos();
            for i in (k..n).step_by(len) {
                let ((ar, ai), (br, bi)) = (x[i], x[i + len / 2]);
                let (br, bi) = (br * c - bi * s, br * s + bi * c);
                x[i] = (ar + br, ai + bi);
                x[i + len / 2] = (ar - br, ai - bi);
            }
        }
        len *= 2;
    }
}

/// Power per bin of `n` samples at a time (a power of two), half overlapping, with a window whose skirts are 92 dB down.
pub fn power(x: &[f32], n: usize) -> Vec<f64> {
    let window: Vec<f64> = (0..n)
        .map(|i| TAU * i as f64 / n as f64)
        .map(|t| 0.35875 - 0.48829 * t.cos() + 0.14128 * (2.0 * t).cos() - 0.01168 * (3.0 * t).cos())
        .collect();
    let mut sum = vec![0.0; n / 2];
    for start in (0..=x.len().saturating_sub(n)).step_by(n / 2) {
        let mut part: Vec<(f64, f64)> = x[start..start + n].iter().zip(&window).map(|(x, w)| (f64::from(*x) * w, 0.0)).collect();
        fft(&mut part);
        sum.iter_mut().zip(&part).for_each(|(s, (re, im))| *s += re * re + im * im);
    }
    sum
}

/// Sum over the bins from `from` to `to` Hz.
pub fn band(power: &[f64], from: f64, to: f64) -> f64 {
    let bin = |hz: f64| ((hz * 2.0 * power.len() as f64 / SR) as usize).min(power.len());
    power[bin(from)..bin(to)].iter().sum()
}

pub fn ratio_db(a: f64, b: f64) -> f64 {
    10.0 * (a.max(1e-30) / b.max(1e-30)).log10()
}

/// What lies between 20 Hz and 20 kHz and on no multiple of `hz`, against what does, dB.
pub fn not_of_the_note(x: &[f32], hz: f64) -> f64 {
    let n = 1 << (usize::BITS - 1 - x.len().leading_zeros());
    let power = power(x, n);
    let width = SR / n as f64;
    let (mut of, mut not) = (0.0, 0.0);
    for (k, p) in power.iter().enumerate() {
        let at = k as f64 * width;
        if (20.0..20_000.0).contains(&at) {
            let near = (at / hz).round().max(1.0) * hz;
            *(if (at - near).abs() < 7.0 * width { &mut of } else { &mut not }) += p;
        }
    }
    ratio_db(not, of)
}
