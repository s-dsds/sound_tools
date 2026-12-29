//! Eight numbers worked on at once, asked for by name where the processor has it: the compiler does not
//! find it by itself in loops over this many arrays. The plain way gives the same numbers.

pub const LANES: usize = 8;

#[derive(Clone, Copy, Debug, Default)]
#[repr(C, align(32))]
pub struct V(pub [f32; LANES]);

macro_rules! wide {
    ($trait:ident, $f:ident, $sse:ident, $one:expr) => {
        impl std::ops::$trait for V {
            type Output = V;
            #[inline(always)]
            fn $f(self, b: V) -> V {
                #[cfg(target_arch = "x86_64")]
                {
                    use std::arch::x86_64::*;
                    let mut out = V([0.0; LANES]);
                    // SAFETY: SSE is part of x86-64, and each half of a V is four floats at a multiple of 16 bytes.
                    unsafe {
                        for half in [0, 4] {
                            let (x, y) = (_mm_load_ps(self.0.as_ptr().add(half)), _mm_load_ps(b.0.as_ptr().add(half)));
                            _mm_store_ps(out.0.as_mut_ptr().add(half), $sse(x, y));
                        }
                    }
                    out
                }
                #[cfg(not(target_arch = "x86_64"))]
                {
                    let one: fn(f32, f32) -> f32 = $one;
                    V(std::array::from_fn(|l| one(self.0[l], b.0[l])))
                }
            }
        }
    };
}
wide!(Add, add, _mm_add_ps, |a, b| a + b);
wide!(Sub, sub, _mm_sub_ps, |a, b| a - b);
wide!(Mul, mul, _mm_mul_ps, |a, b| a * b);

impl V {
    pub const ZERO: V = V([0.0; LANES]);

    #[inline(always)]
    pub fn all(x: f32) -> V {
        V([x; LANES])
    }

    #[inline(always)]
    pub fn sum(self) -> f32 {
        let a = self.0;
        (a[0] + a[4]) + (a[1] + a[5]) + ((a[2] + a[6]) + (a[3] + a[7]))
    }
}

/// Eight modes: each a point that turns in a circle and falls inward.
#[derive(Clone, Copy, Debug, Default)]
pub struct Ring {
    pub re: V,
    pub im: V,
    /// Turn and loss of a frame.
    pub cos: V,
    pub sin: V,
}

impl Ring {
    #[inline(always)]
    pub fn turn(&mut self) {
        let re = self.re * self.cos - self.im * self.sin;
        self.im = self.re * self.sin + self.im * self.cos;
        self.re = re;
    }

    /// The furthest any of them swings, squared, each times its weight.
    pub fn most(&self, weight: &V) -> f32 {
        (0..LANES).fold(0.0, |m, l| m.max((self.re.0[l] * self.re.0[l] + self.im.0[l] * self.im.0[l]) * weight.0[l] * weight.0[l]))
    }

    pub fn still(&mut self) {
        (self.re, self.im) = (V::ZERO, V::ZERO);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn eight_at_once_are_the_same_as_one_by_one() {
        let a = V(std::array::from_fn(|l| 0.37 * l as f32 - 1.1));
        let b = V(std::array::from_fn(|l| 1.0 / (l as f32 + 0.3)));
        let (add, sub, mul) = (a + b, a - b, a * b);
        for l in 0..LANES {
            assert_eq!((add.0[l], sub.0[l], mul.0[l]), (a.0[l] + b.0[l], a.0[l] - b.0[l], a.0[l] * b.0[l]));
        }
        assert!((a.sum() - a.0.iter().sum::<f32>()).abs() < 1e-6);
    }
}
