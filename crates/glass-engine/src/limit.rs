//! How far operators may bend each other before partials reach so high that they fold back into
//! what is heard.
//!
//! The rule is a bound, not an estimate. A signal that stays finite when time is given the
//! imaginary part `s` has nothing at the frequency `f` over `exp(-2 pi f s)` times its largest
//! size there. For a sine that size is `sinh`, a bent one adds the sizes of its benders, so a whole
//! stack is worked out from top to bottom for a few `s`, and the best of them counts.

use crate::algorithm::Algorithm;
use crate::params::OPS;

/// Partials that fold are held under this, against the operator that is heard: 90 dB.
const LEAST: f32 = -10.4;
/// What is tried for `2 pi f s`.
const TRIED: [f32; 9] = [11.0, 13.0, 16.0, 20.0, 26.0, 36.0, 52.0, 76.0, 105.0];
/// Sizes past this are past everything.
const HUGE: f32 = 40.0;

/// What a note is made of at some moment.
#[derive(Clone, Copy, Debug)]
pub struct Stack<'a> {
    pub algorithm: &'a Algorithm,
    /// Hz.
    pub hz: [f32; OPS],
    /// How far each operator bends others, in radians at the top of its envelope.
    pub index: [f32; OPS],
    /// How far the last one bends itself.
    pub feedback: f32,
}

impl Stack<'_> {
    /// The logarithm of the most there can be at `ceiling` Hz in operator `heard`, with all
    /// bending in its tree scaled by `scale`.
    fn worst(&self, heard: usize, tree: u8, scale: f32, ceiling: f32) -> f32 {
        let mut best = f32::INFINITY;
        for tried in TRIED {
            let s = tried / ceiling;
            let mut size = [0.0f32; OPS];
            for op in (heard..OPS).rev().filter(|op| tree >> op & 1 == 1) {
                let benders = self.algorithm.edges.iter().filter(|(from, to)| *to == op && scale * self.index[*from] > 0.0);
                let bent: f32 = benders.map(|(from, _)| scale * self.index[*from] * size[*from].sinh()).sum();
                let own = s * self.hz[op] + bent;
                size[op] = own;
                if op == OPS - 1 && self.feedback > 0.0 {
                    size[op] = looped(own, scale * self.feedback);
                }
            }
            best = best.min(size[heard] - tried);
        }
        best
    }

    /// The part of the bending of each operator that leaves nothing over `ceiling` Hz, and the
    /// feedback that does.
    pub fn allowed(mut self, ceiling: f32) -> ([f32; OPS], f32) {
        // A little under what the bound says for it alone: the stack under it needs some room too.
        self.feedback = self.feedback.min(0.97 * most_feedback(self.hz[OPS - 1] / ceiling));
        let mut allowed = [1.0f32; OPS];
        for heard in (0..OPS).filter(|op| !self.algorithm.bends(*op)) {
            let tree = self.algorithm.tree(heard);
            if self.worst(heard, tree, 1.0, ceiling) <= LEAST {
                continue;
            }
            let (mut good, mut bad) = (0.0f32, 1.0f32);
            for _ in 0..9 {
                let middle = 0.5 * (good + bad);
                if self.worst(heard, tree, middle, ceiling) <= LEAST {
                    good = middle;
                } else {
                    bad = middle;
                }
            }
            (0..OPS).filter(|op| tree >> op & 1 == 1).for_each(|op| allowed[op] = allowed[op].min(good));
        }
        (allowed, self.feedback * allowed[OPS - 1])
    }
}

/// The most a sine may bend itself if it stands at `part` of the ceiling. The bound of `looped` has a
/// closed form: with `1 / cosh(x)` radians the partials fall by `x - tanh(x)` each, in natural logarithms.
fn most_feedback(part: f32) -> f32 {
    let wanted = -LEAST * part;
    let (mut low, mut high) = (0.0f32, wanted + 1.0);
    for _ in 0..14 {
        let x = 0.5 * (low + high);
        if x - x.tanh() < wanted {
            low = x;
        } else {
            high = x;
        }
    }
    1.0 / high.cosh()
}

/// The size of a sine that bends itself: the least `x` with `x = own + by * sinh(x)`.
fn looped(own: f32, by: f32) -> f32 {
    let mut x = own;
    for _ in 0..40 {
        let next = own + by * x.sinh();
        if next > HUGE {
            return f32::INFINITY;
        }
        if next - x < 1e-3 * x {
            return next;
        }
        x = next;
    }
    f32::INFINITY
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::algorithm::ALL;

    fn pair(hz: f32, ratio: f32, index: f32) -> Stack<'static> {
        let mut stack = Stack { algorithm: &ALL[7], hz: [1.0; OPS], index: [0.0; OPS], feedback: 0.0 };
        (stack.hz[0], stack.hz[1], stack.index[1]) = (hz, ratio * hz, index);
        stack
    }

    #[test]
    fn low_notes_are_left_alone_and_the_highest_are_held() {
        assert_eq!(pair(262.0, 14.0, 0.55).allowed(75_500.0).0, [1.0; OPS]);
        assert_eq!(pair(523.0, 1.0, 4.0).allowed(75_500.0).0, [1.0; OPS]);
        let held = pair(2093.0, 14.0, 0.55).allowed(75_500.0).0;
        assert!(held[0] < 0.2 && held[0] > 0.0 && held[2] == 1.0, "{held:?}");
    }

    #[test]
    fn what_is_allowed_keeps_the_true_partials_down() {
        // The partials of a single pair are Bessel functions, here from their integral.
        let bessel = |n: f64, x: f64| {
            const STEPS: usize = 4000;
            (0..STEPS).map(|i| (i as f64 + 0.5) * std::f64::consts::PI / STEPS as f64).map(|t| (n * t - x * t.sin()).cos()).sum::<f64>() / STEPS as f64
        };
        for (hz, ratio) in [(1046.0, 14.0), (2093.0, 7.0), (2093.0, 14.0), (3000.0, 3.0), (4186.0, 2.0)] {
            let index = 4.0 * f64::from(pair(hz, ratio, 4.0).allowed(75_500.0).0[0]);
            let folding = (f64::from(75_500.0 - hz) / f64::from(ratio * hz)).ceil();
            let level = 20.0 * bessel(folding, index).abs().max(1e-12).log10();
            assert!(level < -88.0, "{hz} x {ratio}: {level:.1} dB");
        }
    }

    #[test]
    fn an_operator_that_bends_itself_is_held_more_the_higher_it_is() {
        let alone = |hz: f32| {
            let stack = Stack { algorithm: &ALL[6], hz: [hz; OPS], index: [0.0; OPS], feedback: 1.0 };
            stack.allowed(75_500.0).1
        };
        let all = [110.0, 440.0, 1760.0, 4000.0].map(alone);
        assert!(all.windows(2).all(|w| w[1] < w[0]) && all[0] > 0.85 && all[3] > 0.1, "{all:?}");
    }
}
