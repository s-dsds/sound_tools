//! What every key is made of. Numbers between the keys given here are drawn straight (most of them in
//! their logarithms). They are of the size textbooks on the acoustics of the piano give, not measured on
//! any one instrument.

/// Lowest and highest key of the instrument; those beyond are made as these are, at their own pitch.
pub const LOWEST: f64 = 21.0;
pub const HIGHEST: f64 = 108.0;
/// From here up there are no dampers: these strings are gone soon enough by themselves.
pub const UNDAMPED: u8 = 90;

/// The value at `x` of straight lines through points given in order.
fn lines(points: &[(f64, f64)], x: f64) -> f64 {
    let after = points.partition_point(|p| p.0 <= x);
    if after == 0 {
        return points[0].1;
    }
    let Some(b) = points.get(after) else { return points[points.len() - 1].1 };
    let a = points[after - 1];
    a.1 + (b.1 - a.1) * (x - a.0) / (b.0 - a.0)
}

/// The same for what goes by factors.
fn curve<const N: usize>(points: [(f64, f64); N], x: f64) -> f64 {
    lines(&points.map(|(k, v)| (k, v.ln())), x).exp()
}

/// Stiffness: partial n is at n f sqrt(1 + B n^2).
pub fn stiffness(key: f64, size: f64) -> f64 {
    let upright = curve([(21.0, 3e-4), (36.0, 1.5e-4), (48.0, 2e-4), (60.0, 4.5e-4), (72.0, 1.1e-3), (84.0, 3e-3), (96.0, 8e-3), (108.0, 1.8e-2)], key);
    upright * 0.6f64.powf(size)
}

/// Which partials a tuner compares over an octave: low down the sixth of one note with the third of the
/// other, high up nearly the second with the first. Stiff strings make every octave a little too wide for it.
fn stretch_per_octave(key: f64, size: f64) -> f64 {
    let low = lines(&[(33.0, 3.0), (57.0, 2.0), (76.0, 1.0), (100.0, 0.85)], key);
    1200.0 * 0.5 * (3.0 * low * low * stiffness(key, size)).ln_1p() / std::f64::consts::LN_2
}

/// How far a key is tuned from equal steps, in cents; none at the A above middle C.
pub fn stretch(key: f64, size: f64) -> f64 {
    let (from, to) = (key.min(69.0), key.max(69.0));
    let mut sum = 0.0;
    let mut k = from;
    while k < to - 1e-9 {
        let step = (to - k).min(3.0);
        sum += step / 12.0 * stretch_per_octave(k + 0.5 * step, size);
        k += step;
    }
    if key < 69.0 { -sum } else { sum }
}

/// Where partial 1 of a key is.
pub fn hz(key: f64, size: f64) -> f64 {
    440.0 * ((key - 69.0) / 12.0 + stretch(key.clamp(LOWEST, HIGHEST), size) / 1200.0).exp2()
}

/// Seconds partial 1 takes to fall by 60 dB at first.
pub fn ring(key: f64, size: f64) -> f64 {
    curve([(21.0, 12.0), (48.0, 7.0), (60.0, 5.0), (72.0, 3.0), (84.0, 1.4), (96.0, 0.5), (108.0, 0.25)], key) * 1.25f64.powf(size)
}

/// How much sooner than partial 1 partial `n` is gone.
pub fn sooner(n: f64) -> f64 {
    (1.0 + 0.12 * n + 0.006 * n * n) / 1.126
}

/// Seconds partial 1 takes under the damper.
pub fn damped(key: f64) -> f64 {
    curve([(24.0, 0.18), (40.0, 0.14), (60.0, 0.09), (84.0, 0.07)], key)
}

/// Strings per key.
pub fn strings(key: f64) -> usize {
    match key {
        k if k < 27.5 => 1,
        k if k < 40.5 => 2,
        _ => 3,
    }
}

/// Mass of all strings of a key, kg.
pub fn string_mass(key: f64, size: f64) -> f64 {
    curve([(21.0, 0.11), (36.0, 0.055), (48.0, 0.026), (60.0, 0.012), (72.0, 0.006), (84.0, 0.0028), (96.0, 0.00135), (108.0, 0.0007)], key)
        * 1.2f64.powf(size)
}

/// Mass of the hammer, kg.
pub fn hammer_mass(key: f64) -> f64 {
    curve([(21.0, 0.0105), (60.0, 0.0085), (108.0, 0.0048)], key)
}

/// Where the hammer meets the string, as a part of its length.
pub fn struck_at(key: f64) -> f64 {
    lines(&[(72.0, 0.125), (88.0, 1.0 / 12.0), (108.0, 1.0 / 16.0)], key)
}

/// Width of the felt that touches, as a part of the length.
pub fn felt_width(key: f64) -> f64 {
    curve([(21.0, 0.012), (60.0, 0.014), (108.0, 0.08)], key)
}

/// Seconds the hammer would stay on a wall when it comes at [`FIRM`].
pub fn stay(key: f64) -> f64 {
    2.1e-3 * (-(key - 40.0) / 20.0).exp2()
}

/// Speed of the hammer at a firm touch, m/s.
pub const FIRM: f64 = 2.0;

/// What evens the keys out, as whoever regulates a piano does; measured on this one. Towards the top they
/// are let become softer.
pub fn even(key: f64) -> f64 {
    let db = lines(&[(21.0, 11.0), (27.0, 9.4), (36.0, 5.5), (48.0, 2.0), (60.0, -2.0), (72.0, -4.5), (80.0, -7.0), (87.0, -8.5), (96.0, -8.0), (108.0, -6.0)], key);
    10f64.powf(0.05 * db)
}

/// A number within -1..=1 that belongs to `n` and `salt`, always the same one.
pub fn chance(n: u32, salt: u32) -> f64 {
    let mut x = (u64::from(n) << 32 | u64::from(salt)).wrapping_add(0x9e37_79b9_7f4a_7c15);
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    (x ^ (x >> 31)) as f64 / u64::MAX as f64 * 2.0 - 1.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_curves_go_through_their_points_and_stay_level_beyond() {
        assert!((stiffness(60.0, 0.0) / 4.5e-4 - 1.0).abs() < 1e-9 && (stiffness(60.0, 1.0) / 2.7e-4 - 1.0).abs() < 1e-9);
        assert!(stiffness(54.0, 0.0) > 2e-4 && stiffness(54.0, 0.0) < 4.5e-4);
        assert_eq!(ring(120.0, 0.0), ring(108.0, 0.0));
        assert_eq!([strings(27.0), strings(28.0), strings(40.0), strings(41.0)], [1, 2, 2, 3]);
    }

    #[test]
    fn the_octaves_are_stretched_as_a_tuner_does_it() {
        assert_eq!(hz(69.0, 0.0), 440.0);
        let all: Vec<f64> = (21..=108).map(|k| stretch(f64::from(k), 0.0)).collect();
        println!("A0 {:.1}, C3 {:.1}, C4 {:.1}, C6 {:.1}, C8 {:.1} cents", all[0], all[27], all[39], all[63], all[87]);
        assert!(all.windows(2).all(|w| w[1] > w[0]));
        assert!((-20.0..-6.0).contains(&all[0]) && (15.0..45.0).contains(&all[87]));
        // The second partial of a high key is the first of the key an octave above.
        let second = |key: f64| 2.0 * hz(key, 0.0) * ((1.0 + 4.0 * stiffness(key, 0.0)) / (1.0 + stiffness(key, 0.0))).sqrt();
        assert!((1200.0 * (second(84.0) / hz(96.0, 0.0)).log2()).abs() < 12.0);
    }
}
