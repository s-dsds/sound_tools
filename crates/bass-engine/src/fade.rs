//! Changing over to something else inside a note without a click: the old and the new play side by
//! side for a few milliseconds.

use crate::wobble::soft;
use wavetable::Osc;

/// Host frames of a control step, and the same at the voices' doubled rate.
pub const STEP: usize = 32;
pub const OVER: usize = 2 * STEP;

pub type Block = [f32; OVER];
pub type Pair = [Block; 2];
pub const SILENCE: Pair = [[0.0; OVER]; 2];

/// How long it takes.
const FADE: f64 = 0.004;
/// What reaches each filter from a source sent to both.
const BOTH: f32 = 0.707;

/// Where a source goes and what modulates it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Wiring {
    pub route: usize,
    pub fm: Option<usize>,
}

impl Wiring {
    /// The bus of the route, if there is just one.
    pub fn only_bus(&self) -> Option<usize> {
        (self.route != 2).then(|| bus_of(self.route))
    }
}

/// An oscillator as it was before a change.
pub struct Ghost {
    pub osc: Osc,
    pub wiring: Wiring,
    /// It plays the table of the program before.
    pub old_table: bool,
    pub fade: Fade,
}

/// How far a change has come, 0..=1.
#[derive(Clone, Copy, Debug, Default)]
pub struct Fade(f32);

impl Fade {
    /// Goes on by a control step.
    pub fn step(&mut self, seconds: f64) -> Weights {
        let from = self.0;
        self.0 = (from + (seconds / FADE) as f32).min(1.0);
        Weights { from, to: self.0, turned: false }
    }
}

/// The share of one side of a change along a step.
#[derive(Clone, Copy, Debug)]
pub struct Weights {
    from: f32,
    to: f32,
    turned: bool,
}

impl Weights {
    /// Of what comes in.
    pub fn arriving(self) -> Self {
        Self { turned: false, ..self }
    }
    /// Of what goes: the rest.
    pub fn leaving(self) -> Self {
        Self { turned: true, ..self }
    }
    pub fn done(&self) -> bool {
        self.to >= 1.0
    }
    fn at(&self, i: usize) -> f32 {
        let w = soft(self.from + (self.to - self.from) * (i + 1) as f32 / OVER as f32);
        if self.turned { 1.0 - w } else { w }
    }
    /// `new` becomes the mix of both.
    pub fn blend(&self, new: &mut Block, old: &Block) {
        let w = self.arriving();
        for (i, (x, y)) in new.iter_mut().zip(old).enumerate() {
            *x = y + (*x - y) * w.at(i);
        }
    }
}

/// A setting that was replaced and is fading out.
#[derive(Clone, Copy, Debug)]
pub struct Leaving<T> {
    old: T,
    fade: Fade,
}

impl<T: Copy + PartialEq> Leaving<T> {
    /// Brings `now` to `wanted`, unless a change is still going on: that one ends first. Returns
    /// the setting on its way out and how far it is.
    pub fn follow(now: &mut T, wanted: T, state: &mut Option<Self>, seconds: f64) -> Option<(T, Weights)> {
        if state.is_none() && *now != wanted {
            *state = Some(Self { old: *now, fade: Fade::default() });
            *now = wanted;
        }
        let leaving = state.as_mut()?;
        let result = (leaving.old, leaving.fade.step(seconds));
        if result.1.done() {
            *state = None;
        }
        Some(result)
    }
}

/// Which of the four buses a route leads to; "Both" leads to two.
fn bus_of(route: usize) -> usize {
    match route {
        0 => 0,
        1 => 1,
        3 => 2,
        _ => 3,
    }
}

/// Adds a sound to the buses of `route`, its gains gliding from the first pair to the second.
pub fn deposit(left: &Block, right: &Block, gains: [[f32; 2]; 2], route: usize, share: Option<Weights>, bus: &mut [Pair; 4], used: &mut [bool; 4]) {
    let (buses, scale) = if route == 2 { (0..2, BOTH) } else { (bus_of(route)..bus_of(route) + 1, 1.0) };
    for b in buses {
        used[b] = true;
        for (side, (out, x)) in bus[b].iter_mut().zip([left, right]).enumerate() {
            let from = gains[0][side];
            let step = (gains[1][side] - from) / OVER as f32;
            for (i, (x, y)) in x.iter().zip(out).enumerate() {
                let w = share.map_or(1.0, |w| w.at(i));
                *y += x * scale * w * (from + step * (i + 1) as f32);
            }
        }
    }
}

/// Gains of the sides, equally loud all the way and 1 in the middle.
pub fn pan(p: f32) -> [f32; 2] {
    let (s, c) = ((p + 1.0) * std::f32::consts::FRAC_PI_4).sin_cos();
    [c * std::f32::consts::SQRT_2, s * std::f32::consts::SQRT_2]
}
