//! The two innermost steps, written the way the compiler turns into short vector code.

/// Mixes two runs of four samples, then reads the mix at `t` (0..=1, between the middle two)
/// through a cubic B-spline.
#[inline(always)]
pub fn spline(a: &[f32; 4], b: &[f32; 4], mix: f32, t: f32) -> f32 {
    let mut p = [0.0f32; 4];
    for (k, p) in p.iter_mut().enumerate() {
        *p = (a[k] + (b[k] - a[k]) * mix) * (((W[3][k] * t + W[2][k]) * t + W[1][k]) * t + W[0][k]);
    }
    (p[0] + p[2]) + (p[1] + p[3])
}

/// The spline's four weights as polynomials: `W[n][k]` is what `t^n` adds to weight `k`.
const W: [[f32; 4]; 4] = [
    [1.0 / 6.0, 4.0 / 6.0, 1.0 / 6.0, 0.0],
    [-0.5, 0.0, 0.5, 0.0],
    [0.5, -1.0, 0.5, 0.0],
    [-1.0 / 6.0, 0.5, -0.5, 1.0 / 6.0],
];

/// The largest whole number not above `x`, as a number and as an index; for whole `x` it may be
/// one less, so the rest `x - floor` is 0..=1. Only for sizes below a few million.
///
/// `f32::floor` is a library call on plain x86-64, and casts check for values that do not fit;
/// adding a big number whose last bit is worth 1 rounds just as well.
#[inline(always)]
pub fn floor(x: f32) -> (f32, i32) {
    const BIG: f32 = 12_582_912.0;
    let y = (x - 0.5) + BIG;
    (y - BIG, (y.to_bits() as i32).wrapping_sub(BIG.to_bits() as i32))
}
