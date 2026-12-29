//! Which part of a sound a distortion gets. The rest goes past it, its phases turned as the
//! crossovers turn those of the part, so that the two add up to what came in.

use crate::split::{Corner, Crossover};
use crate::tools::{warp, Pair};

/// What a distortion works on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
#[repr(u8)]
pub enum DistBand {
    #[default]
    All,
    /// 90 to 450 Hz.
    LowMid,
    /// 450 to 2500 Hz.
    Mid,
    /// From 2500 Hz.
    High,
}

impl DistBand {
    pub const ALL: [DistBand; 4] = [DistBand::All, DistBand::LowMid, DistBand::Mid, DistBand::High];
    pub fn from_index(index: usize) -> Self {
        Self::ALL.get(index).copied().unwrap_or_default()
    }
}

const CROSS_HZ: [f64; 3] = [90.0, 450.0, 2500.0];
/// A part is quieter than the whole. It goes into the distortion this much louder and comes back
/// as much quieter, so that Drive does about as much to it.
const LIFT: [f64; 4] = [1.0, 2.0, 2.5, 4.0];
/// How long a change takes, in seconds.
const FADE: f64 = 0.006;

/// A frame, taken apart.
#[derive(Clone, Copy)]
pub(crate) struct Parts {
    /// Everything, with its phases turned.
    pub whole: Pair,
    /// What is to be distorted, lifted by `lift`.
    pub part: Pair,
    pub lift: f64,
}

pub(crate) struct Bands {
    corners: [Corner; 3],
    cross: [Crossover; 3],
    turns: [Crossover; 3],
    /// How much of each choice is in.
    share: [f64; 4],
    step: f64,
    pub choice: DistBand,
    fresh: bool,
}

impl Bands {
    pub fn new(sr: f64) -> Self {
        Self {
            corners: CROSS_HZ.map(|hz| Corner::of(warp(hz, sr))),
            cross: [Crossover::default(); 3],
            turns: [Crossover::default(); 3],
            share: [1.0, 0.0, 0.0, 0.0],
            step: 1.0 / (FADE * sr),
            choice: DistBand::All,
            fresh: true,
        }
    }

    pub fn reset(&mut self) {
        self.cross = [Crossover::default(); 3];
        self.turns = [Crossover::default(); 3];
        self.fresh = true;
    }

    /// Whether there is anything to take apart in the frames that come.
    pub fn at_work(&mut self) -> bool {
        if std::mem::take(&mut self.fresh) {
            self.share = std::array::from_fn(|i| if i == self.choice as usize { 1.0 } else { 0.0 });
        }
        let at_work = self.choice != DistBand::All || self.share[0] < 1.0;
        if !at_work {
            self.cross = [Crossover::default(); 3];
            self.turns = [Crossover::default(); 3];
        }
        at_work
    }

    #[inline(always)]
    pub fn tick(&mut self, x: Pair) -> Parts {
        let [c0, c1, c2] = self.corners;
        let (under, rest) = self.cross[0].tick(x, c0);
        let (low, rest) = self.cross[1].tick(rest, c1);
        let (mid, high) = self.cross[2].tick(rest, c2);
        let under = self.turns[0].turn(under, c1);
        let low_and_under = self.turns[1].turn(under + low, c2);
        let low = self.turns[2].turn(low, c2);
        for (i, share) in self.share.iter_mut().enumerate() {
            let to = if i == self.choice as usize { 1.0 } else { 0.0 };
            *share += (to - *share).clamp(-self.step, self.step);
        }
        let s = self.share;
        let lift = s[0] * LIFT[0] + s[1] * LIFT[1] + s[2] * LIFT[2] + s[3] * LIFT[3];
        let whole = low_and_under + mid + high;
        Parts {
            whole: whole + (x - whole) * s[0],
            part: (x * s[0] + low * s[1] + mid * s[2] + high * s[3]) * lift,
            lift,
        }
    }

    pub fn flush(&mut self) {
        self.cross.iter_mut().chain(&mut self.turns).for_each(Crossover::flush);
    }
}
