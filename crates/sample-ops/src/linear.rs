//! Linear prediction: every sample as a weighted sum of its neighbours, and what follows from it.

use std::ops::Range;

/// The weights `a` (`a[0]` is 1) for which the sum of `a[k] · x[n - k]` stays smallest over all of
/// `parts` together, forwards and backwards (J. P. Burg, "Maximum Entropy Spectral Analysis", 1975).
/// At most `order` weights follow the first; fewer when the signal is already told exactly.
pub fn weights(parts: &[&[f64]], order: usize) -> Vec<f64> {
    let mut ahead: Vec<Vec<f64>> = parts.iter().map(|p| p.to_vec()).collect();
    // The error at n looking back is kept at n - m, which saves moving them all at every step.
    let mut back = ahead.clone();
    let mut a = vec![1.0];
    let power: f64 = parts.iter().flat_map(|p| p.iter()).map(|v| v * v).sum();
    for m in 1..=order {
        // Error m at n needs m samples before it.
        let (mut cross, mut both) = (0.0, 0.0);
        for (f, b) in ahead.iter().zip(&back) {
            // What is paired: the error at n ahead with the one at n - 1 back, which lies m - 1 earlier.
            if let Some(count) = f.len().checked_sub(m) {
                let (f, b) = (&f[m..], &b[..count]);
                cross += dot(f, b);
                both += dot(f, f) + dot(b, b);
            }
        }
        if both <= power * 1e-14 || !(both > 0.0) {
            break;
        }
        let turn = -2.0 * cross / both;
        a.push(0.0);
        let mirrored: Vec<f64> = a.iter().rev().copied().collect();
        a.iter_mut().zip(&mirrored).for_each(|(a, r)| *a += turn * r);
        for (f, b) in ahead.iter_mut().zip(&mut back) {
            for (f, b) in f.iter_mut().skip(m).zip(b.iter_mut()) {
                (*f, *b) = (*f + turn * *b, *b + turn * *f);
            }
        }
    }
    a
}

/// The sum of the products, in lanes the compiler can turn into vector instructions.
pub fn dot(a: &[f64], b: &[f64]) -> f64 {
    let mut lanes = [0.0f64; 8];
    let (a8, b8) = (a.chunks_exact(8), b.chunks_exact(8));
    let rest: f64 = a8.remainder().iter().zip(b8.remainder()).map(|(a, b)| a * b).sum();
    for (a, b) in a8.zip(b8) {
        for j in 0..8 {
            lanes[j] += a[j] * b[j];
        }
    }
    lanes.iter().sum::<f64>() + rest
}

/// Fills `gap` of `x` with the values that fit its surroundings best: the ones for which the
/// prediction errors are smallest in sum of squares (A. Janssen, R. Veldhuis and L. Vries, "Adaptive
/// interpolation of discrete-time signals that can be modeled as autoregressive processes", IEEE Trans.
/// ASSP 34, 1986). They alternate between the weights and the values; here the weights come from the
/// two sides alone, which the gap cannot spoil, so once is enough. False, and nothing changed, if
/// there is no answer.
pub fn fill_gap(x: &mut [f64], gap: Range<usize>, order: usize) -> bool {
    let a = weights(&[&x[..gap.start], &x[gap.end..]], order);
    let (p, m) = (a.len() - 1, gap.len());
    let width = p.min(m.saturating_sub(1)) + 1;
    // The normal equations: a band matrix of which row i holds columns i, i - 1, ... and the right side.
    let mut band = vec![0.0f64; m * width];
    let mut right = vec![0.0f64; m];
    // Errors looking forwards and backwards, so that a gap at either end is held as well.
    for backwards in [false, true] {
        let errors = if backwards { gap.start.saturating_sub(p)..gap.end } else { gap.start..(gap.end + p).min(x.len()) };
        for n in errors {
            let place = |k: usize| if backwards { Some(n + k).filter(|i| *i < x.len()) } else { n.checked_sub(k) };
            if place(p).is_none() {
                continue;
            }
            // The unknown samples in this error, first to last, and what the known ones add up to.
            let mut known = 0.0;
            let (mut low, mut high) = (usize::MAX, 0);
            for (k, weight) in a.iter().enumerate() {
                let i = place(k).unwrap_or(0);
                if gap.contains(&i) {
                    low = low.min(i - gap.start);
                    high = high.max(i - gap.start);
                } else {
                    known += weight * x[i];
                }
            }
            if low > high {
                continue;
            }
            let weight = |j: usize| a[(gap.start + j).abs_diff(n)];
            for i in low..=high {
                let w = weight(i);
                right[i] -= w * known;
                for j in low..=i {
                    band[i * width + (i - j)] += w * weight(j);
                }
            }
        }
    }
    if !solve_band(&mut band, width, &mut right) {
        return false;
    }
    let loudest = x[..gap.start].iter().chain(&x[gap.end..]).fold(0.0f64, |l, v| l.max(v.abs()));
    if right.iter().any(|v| !v.is_finite() || v.abs() > 4.0 * loudest) {
        return false;
    }
    x[gap].copy_from_slice(&right);
    true
}

/// Solves a symmetric band system by Cholesky's method, in place. `band` holds rows of `width`:
/// column i, i - 1, ... of row i.
fn solve_band(band: &mut [f64], width: usize, right: &mut [f64]) -> bool {
    let n = right.len();
    let largest = (0..n).fold(0.0f64, |l, i| l.max(band[i * width]));
    for i in 0..n {
        let first = (i + 1).saturating_sub(width);
        for j in first..=i {
            let from = first.max((j + 1).saturating_sub(width));
            let sum: f64 = (from..j).map(|k| band[i * width + (i - k)] * band[j * width + (j - k)]).sum();
            let rest = band[i * width + (i - j)] - sum;
            if j < i {
                band[i * width + (i - j)] = rest / band[j * width];
            } else if rest > largest * 1e-15 {
                band[i * width] = rest.sqrt();
            } else {
                return false;
            }
        }
        let sum: f64 = (first..i).map(|k| band[i * width + (i - k)] * right[k]).sum();
        right[i] = (right[i] - sum) / band[i * width];
    }
    for i in (0..n).rev() {
        let sum: f64 = (i + 1..n.min(i + width)).map(|k| band[k * width + (k - i)] * right[k]).sum();
        right[i] = (right[i] - sum) / band[i * width];
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::signals::Noise;

    #[test]
    fn the_weights_of_a_known_process_are_found() {
        // x[n] = 1.5 x[n-1] - 0.8 x[n-2] + noise.
        let mut noise = Noise(3);
        let mut x = vec![0.0f64; 40_000];
        for n in 2..x.len() {
            x[n] = 1.5 * x[n - 1] - 0.8 * x[n - 2] + noise.next();
        }
        let a = weights(&[&x[..15_000], &x[20_000..]], 2);
        assert!((a[1] + 1.5).abs() < 0.02 && (a[2] - 0.8).abs() < 0.02, "{a:?}");
        assert_eq!(weights(&[&[0.0; 50]], 8), [1.0]);
    }

    #[test]
    fn a_band_system_is_solved() {
        // Against the matrix written out: 4 on the diagonal, 1 and 0.5 beside it.
        let (n, width) = (30usize, 3);
        let mut band: Vec<f64> = (0..n).flat_map(|i| [4.0, if i >= 1 { 1.0 } else { 0.0 }, if i >= 2 { 0.5 } else { 0.0 }]).collect();
        let want: Vec<f64> = (0..n).map(|i| (i as f64 * 1.7).sin()).collect();
        let mut right: Vec<f64> = (0..n)
            .map(|i| {
                (0..n).map(|j| [4.0, 1.0, 0.5].get(j.abs_diff(i)).copied().unwrap_or(0.0) * want[j]).sum()
            })
            .collect();
        assert!(solve_band(&mut band, width, &mut right));
        assert!(right.iter().zip(&want).all(|(a, b)| (a - b).abs() < 1e-12));
        assert!(!solve_band(&mut [0.0], 1, &mut [1.0]));
    }
}
