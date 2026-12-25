//! Two numbers that are always treated alike: the string's two directions of motion.

use std::ops::{Add, AddAssign, Mul, Neg, Sub, SubAssign};

/// `[away from the fingerboard, across the fingerboard]`. Kept side by side so the compiler can
/// work on both at once.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Pair(pub [f64; 2]);

impl Pair {
    pub const ZERO: Pair = Pair([0.0; 2]);

    #[inline(always)]
    pub fn both(v: f64) -> Pair {
        Pair([v, v])
    }
    /// Length 1, `angle` from across the board towards away from it.
    pub fn towards(angle: f64) -> Pair {
        let (away, across) = angle.sin_cos();
        Pair([away, across])
    }
    #[inline(always)]
    pub fn clamp(self, low: f64, high: f64) -> Self {
        Pair([self.0[0].clamp(low, high), self.0[1].clamp(low, high)])
    }
    #[inline(always)]
    pub fn dot(self, o: Pair) -> f64 {
        self.0[0] * o.0[0] + self.0[1] * o.0[1]
    }
    #[inline(always)]
    pub fn squared(self) -> Pair {
        self * self
    }
    #[inline(always)]
    pub fn sum(self) -> f64 {
        self.0[0] + self.0[1]
    }
    pub fn is_finite(self) -> bool {
        self.0[0].is_finite() && self.0[1].is_finite()
    }
}

impl Add for Pair {
    type Output = Pair;
    #[inline(always)]
    fn add(self, o: Pair) -> Pair {
        Pair([self.0[0] + o.0[0], self.0[1] + o.0[1]])
    }
}
impl Sub for Pair {
    type Output = Pair;
    #[inline(always)]
    fn sub(self, o: Pair) -> Pair {
        Pair([self.0[0] - o.0[0], self.0[1] - o.0[1]])
    }
}
impl Mul for Pair {
    type Output = Pair;
    #[inline(always)]
    fn mul(self, o: Pair) -> Pair {
        Pair([self.0[0] * o.0[0], self.0[1] * o.0[1]])
    }
}
impl Mul<f64> for Pair {
    type Output = Pair;
    #[inline(always)]
    fn mul(self, k: f64) -> Pair {
        Pair([self.0[0] * k, self.0[1] * k])
    }
}
impl Neg for Pair {
    type Output = Pair;
    #[inline(always)]
    fn neg(self) -> Pair {
        Pair([-self.0[0], -self.0[1]])
    }
}
impl AddAssign for Pair {
    #[inline(always)]
    fn add_assign(&mut self, o: Pair) {
        *self = *self + o;
    }
}
impl SubAssign for Pair {
    #[inline(always)]
    fn sub_assign(&mut self, o: Pair) {
        *self = *self - o;
    }
}
