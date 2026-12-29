//! Seeded chance: the same number gives the same sequence on every machine.

/// A number into an unrelated one.
pub fn scramble(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb_352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846c_a68b);
    x ^ x >> 16
}

#[derive(Clone, Copy, Debug)]
pub struct Rng(u32);

impl Rng {
    pub const ZERO: Self = Self(1);

    pub fn new(seed: u32) -> Self {
        Self(scramble(seed) | 1)
    }

    #[inline]
    pub fn draw(&mut self) -> u32 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.0 = x;
        x
    }

    /// Even in 0..1.
    #[inline]
    pub fn unit(&mut self) -> f32 {
        (self.draw() >> 8) as f32 * (1.0 / 16_777_216.0)
    }

    /// Even in -1..1.
    #[inline]
    pub fn both(&mut self) -> f32 {
        2.0 * self.unit() - 1.0
    }

    /// From `a` to `b`.
    pub fn between(&mut self, a: f32, b: f32) -> f32 {
        a + (b - a) * self.unit()
    }
}
