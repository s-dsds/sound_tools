//! What every key has of its own: its pitch, and the small differences no workshop gets out.

/// Frequency of a key, fractions included.
pub fn hz(note: f64) -> f64 {
    440.0 * ((note - 69.0) / 12.0).exp2()
}

/// How far a key lies above middle C, as a power of its frequency.
pub fn along(hz: f64, power: f64) -> f64 {
    (hz / 261.63).powf(power)
}

/// A number within -1..=1 that belongs to `n` and `salt`, always the same one.
pub fn chance(n: u32, salt: u32) -> f64 {
    let mut x = (u64::from(n) << 32 | u64::from(salt)).wrapping_add(0x9e37_79b9_7f4a_7c15);
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    (x ^ (x >> 31)) as f64 / u64::MAX as f64 * 2.0 - 1.0
}

/// What may differ from key to key.
pub const TUNING: u32 = 1;
pub const DISTANCE: u32 = 2;
pub const HEIGHT: u32 = 3;
pub const RING: u32 = 4;
pub const HAMMER: u32 = 5;
pub const LEVEL: u32 = 6;

/// Cheap noise, -1..=1.
#[derive(Clone, Copy)]
pub struct Noise(u32);

impl Noise {
    pub fn new(seed: u32) -> Self {
        Self(seed | 1)
    }
    #[inline(always)]
    pub fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0 as i32 as f32 / 2_147_483_648.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_differ_evenly_and_always_the_same_way() {
        let all: Vec<f64> = (0..128).map(|k| chance(k, TUNING)).collect();
        assert_eq!(all[60], chance(60, TUNING));
        let mean = all.iter().sum::<f64>() / 128.0;
        assert!(mean.abs() < 0.15, "{mean}");
        assert!(all.iter().any(|v| *v > 0.8) && all.iter().any(|v| *v < -0.8));
        assert!((hz(60.0) - 261.626).abs() < 0.001 && (along(261.63, 0.5) - 1.0).abs() < 1e-9);
    }
}
