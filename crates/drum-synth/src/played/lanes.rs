//! Eight numbers worked on at once. The compiler does not find the vector instructions by itself in
//! loops over this many arrays, and without them a hi-hat costs three times as much; so they are
//! asked for by name where there are any, and give the same numbers as the plain way.

pub const LANES: usize = 8;
pub type Lanes = [f32; LANES];

#[derive(Clone, Copy, Default)]
#[repr(C, align(32))]
pub struct V(pub Lanes);

macro_rules! wide {
    ($f:ident, $sse:ident, $one:expr) => {
        #[inline(always)]
        fn $f(a: V, b: V) -> V {
            #[cfg(target_arch = "x86_64")]
            {
                use std::arch::x86_64::*;
                let mut out = V([0.0; LANES]);
                // SAFETY: SSE is part of x86-64, and each half of a V is four floats at a multiple
                // of 16 bytes.
                unsafe {
                    for half in [0, 4] {
                        let (x, y) = (_mm_load_ps(a.0.as_ptr().add(half)), _mm_load_ps(b.0.as_ptr().add(half)));
                        _mm_store_ps(out.0.as_mut_ptr().add(half), $sse(x, y));
                    }
                }
                out
            }
            #[cfg(not(target_arch = "x86_64"))]
            {
                let one: fn(f32, f32) -> f32 = $one;
                V(std::array::from_fn(|l| one(a.0[l], b.0[l])))
            }
        }
    };
}
wide!(plus, _mm_add_ps, |a, b| a + b);
wide!(less, _mm_sub_ps, |a, b| a - b);
wide!(times, _mm_mul_ps, |a, b| a * b);
wide!(larger, _mm_max_ps, |a, b| if a > b { a } else { b });
wide!(smaller, _mm_min_ps, |a, b| if a < b { a } else { b });

macro_rules! operator {
    ($name:ident, $f:ident, $go:ident) => {
        impl std::ops::$name for V {
            type Output = V;
            #[inline(always)]
            fn $f(self, b: V) -> V {
                $go(self, b)
            }
        }
    };
}
operator!(Add, add, plus);
operator!(Sub, sub, less);
operator!(Mul, mul, times);

impl V {
    pub const ZERO: V = V([0.0; LANES]);

    #[inline(always)]
    pub fn all(x: f32) -> V {
        V([x; LANES])
    }

    #[inline(always)]
    pub fn max(self, b: V) -> V {
        larger(self, b)
    }

    #[inline(always)]
    pub fn min(self, b: V) -> V {
        smaller(self, b)
    }

    #[inline(always)]
    pub fn sum(self) -> f32 {
        let a = self.0;
        (a[0] + a[4]) + (a[1] + a[5]) + ((a[2] + a[6]) + (a[3] + a[7]))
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
            assert_eq!((a.max(b).0[l], a.min(b).0[l]), (a.0[l].max(b.0[l]), a.0[l].min(b.0[l])));
            assert_eq!((add.0[l], sub.0[l], mul.0[l]), (a.0[l] + b.0[l], a.0[l] - b.0[l], a.0[l] * b.0[l]));
        }
        assert!((a.sum() - a.0.iter().sum::<f32>()).abs() < 1e-6);
    }
}
