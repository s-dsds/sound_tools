//! Struck metal: partials that are no multiples of each other, each with its own decay.

use crate::noise::Turning;
use crate::shape;

const PARTIALS: usize = 12;
/// Against the key.
const RATIOS: [f64; PARTIALS] = [1.0, 1.483, 1.932, 2.546, 2.63, 3.271, 3.897, 4.73, 5.418, 6.63, 7.92, 9.37];
const LEVELS: [f64; PARTIALS] = [0.8, 0.55, 0.9, 0.7, 0.6, 0.75, 0.55, 0.6, 0.45, 0.4, 0.3, 0.25];

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Metal {
    sines: [Turning; PARTIALS],
    now: [f64; PARTIALS],
    step: [f64; PARTIALS],
}

impl Metal {
    pub fn start(&mut self, mut phase: impl FnMut() -> f64) {
        *self = Self::default();
        self.sines.iter_mut().for_each(|s| s.phase = phase());
    }

    /// Where the levels are to be `frames` frames from now: `t` seconds after the stroke.
    pub fn aim(&mut self, level: f64, time: f64, t: f64, hz: f64, rate: f64, frames: f64) {
        for (i, ratio) in RATIOS.iter().enumerate() {
            // The high ones die first; those that cannot be heard are left out.
            let own = time / (1.0 + 0.22 * i as f64);
            let audible = if ratio * hz < 16_000.0f64.min(0.4 * rate) { 1.0 } else { 0.0 };
            let to = audible * level * LEVELS[i] * shape::dying(t / own);
            self.step[i] = (to - self.now[i]) / frames;
        }
    }

    pub fn place(&mut self) {
        // Called after an aim over one frame.
        (0..PARTIALS).for_each(|i| self.now[i] += self.step[i]);
        self.step = [0.0; PARTIALS];
    }

    /// One frame at `turn` turns of the key: middle and side.
    #[inline]
    pub fn tick(&mut self, turn: f64) -> (f64, f64) {
        let (mut mid, mut side) = (0.0, 0.0);
        for i in 0..PARTIALS {
            self.now[i] += self.step[i];
            if self.now[i].abs() < 1e-7 {
                continue;
            }
            let y = self.now[i] * self.sines[i].tick(turn * RATIOS[i]);
            mid += y;
            side += if i % 2 == 0 { y } else { -y };
        }
        (mid, side)
    }
}
