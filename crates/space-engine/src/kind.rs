//! What makes a room a room and a plate a plate.

use crate::GRID;

/// One kind of space.
pub struct Kind {
    /// How long the cloud of single reflections lasts, ms, and how far apart they are on average.
    pub spread: f64,
    pub cell: f64,
    /// Silence before it, ms.
    pub wait: f64,
    /// Level of the cloud against what the tail would have at the start, dB.
    pub early: f64,
    /// All-passes in front of the tail, ms.
    pub diffuse: [[f64; 4]; 2],
    /// The shortest line of the tail, ms.
    pub shortest: f64,
    pub seed: u64,
}

/// The longest line of the tail at a size of 1, ms.
pub const LONGEST: f64 = 127.0;
/// Sizes at 0 % and at 100 %.
pub const SIZES: [f64; 2] = [0.8, 1.25];
/// The first reflection comes this much after the direct sound, ms.
pub const FIRST: f64 = 2.0;
/// All-passes that smear the cloud, ms.
pub const SMEAR: [[f64; 4]; 2] = [[0.71, 1.27, 2.11, 3.43], [0.83, 1.13, 2.39, 3.19]];
pub const LONGEST_SPREAD: f64 = 160.0;
pub const LONGEST_DIFFUSER: f64 = 19.1;
/// Stretches of the cloud, each with less top than the one before.
pub const STRETCHES: usize = 8;

const SMALL: [[f64; 4]; 2] = [[1.9, 3.1, 5.3, 8.9], [2.3, 3.7, 4.9, 8.1]];
const LARGE: [[f64; 4]; 2] = [[4.7, 8.3, 12.7, 19.1], [5.3, 7.9, 13.9, 17.7]];

/// In the order of [`crate::params::KINDS`].
pub static KINDS: [Kind; 4] = [
    Kind { spread: 120.0, cell: 0.8, wait: 0.0, early: 0.0, diffuse: SMALL, shortest: 37.0, seed: 3 },
    Kind { spread: 130.0, cell: 0.8, wait: 0.0, early: -2.0, diffuse: SMALL, shortest: 37.0, seed: 5 },
    Kind { spread: 130.0, cell: 0.66, wait: 0.0, early: -3.0, diffuse: SMALL, shortest: 37.0, seed: 7 },
    Kind { spread: 160.0, cell: 0.8, wait: 12.0, early: -2.5, diffuse: LARGE, shortest: 41.0, seed: 11 },
];

/// The scale of all lengths for a size of 0 to 1.
pub fn scale(size: f64) -> f64 {
    SIZES[0] * (SIZES[1] / SIZES[0]).powf(size)
}

/// One reflection of the cloud.
#[derive(Clone, Copy, Debug)]
pub struct Tap {
    /// Seconds after the direct sound.
    pub at: f64,
    /// 1 at the start, falling to 0 over the spread, with its sign.
    pub shape: f64,
    /// It is heard on this side, and comes from that side of the input.
    pub from: usize,
    pub stretch: usize,
}

pub const MOST_TAPS: usize = 256;

impl Kind {
    /// The cloud on one side: one reflection at a place of its own in every cell.
    pub fn taps(&self, side: usize, size: f64) -> impl Iterator<Item = Tap> + '_ {
        let scale = scale(size) * 1e-3;
        let count = ((self.spread - FIRST) / self.cell) as usize;
        let mut seed = self.seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ (side as u64 + 1).wrapping_mul(0xd1b5_4a32_d192_ed03);
        let mut dice = move || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed.wrapping_mul(0x2545_f491_4f6c_dd1d) >> 11) as f64 / (1u64 << 53) as f64
        };
        (0..100).for_each(|_| _ = dice());
        (0..count.min(MOST_TAPS)).map(move |i| {
            let at = FIRST + self.cell * (i as f64 + dice());
            let part = at / (self.spread + self.cell);
            let sign = if dice() < 0.5 { -1.0 } else { 1.0 };
            // A wall sends most of a sound back to the side it came from.
            let from = if dice() < 0.3 { 1 - side } else { side };
            let shape = sign * (std::f64::consts::FRAC_PI_2 * part).cos();
            Tap { at: at * scale, shape, from, stretch: i * STRETCHES / count }
        })
    }

    /// Seconds that one stretch of the cloud lasts.
    pub fn stretch(&self, size: f64) -> f64 {
        self.spread * 1e-3 * scale(size) / STRETCHES as f64
    }
}

/// Frames in so many ms, one grid more.
pub fn frames(ms: f64, sr: f64) -> usize {
    (ms * 1e-3 * sr).ceil() as usize + GRID
}
