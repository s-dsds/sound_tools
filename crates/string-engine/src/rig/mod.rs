//! Everything after the strings that can be plugged together: boxes and cables, in any way one likes.
//!
//! * [`graph`]: a rig as plain data, and what its cables mean.
//! * [`board`]: a rig with its knobs. [`shelf`]: the devices there are, and one of them running.
//! * [`run`]: a rig at work. [`place`]: one box of it. [`change`]: another rig while it plays.
//! * [`cut`](self::cut): what of it is the dry sound, for the pad that drops that.
//! * [`ring`](self::ring): how long it goes on after the last sound.
//! * [`names`]: what a parameter of a box is called, given the rig.
//! * [`words`]: the short words of the presets ("amp_drive"), and the rig they stand for.
//! * [`file`](self::file): whole rigs as small files. [`tidy`](self::tidy): where the boxes are drawn.
//!
//! It works in steps of [`STEP`] frames on a grid of the engine's own: devices look at their knobs once
//! a step and glide to the next, so steps cut anywhere else would sound different.

pub mod board;
pub mod change;
mod cut;
mod direct;
pub mod file;
pub mod graph;
mod mixer;
pub mod names;
mod pedal;
mod place;
mod ring;
pub mod run;
pub mod shelf;
mod sweep;
#[cfg(test)]
mod tests;
pub mod tidy;
pub mod view;
pub mod words;

pub use amp_kit::{Category, Gesture};
pub use board::Board;
pub use change::RigChange;
pub use cut::Dropped;
pub use graph::{Cable, DeviceBox, End, Grip, Handle, Name, Plan, Rig, BOXES, CABLES, HANDS, INPUTS, KNOBS};
pub use run::{Moment, Runner};
pub use shelf::{model, models, row, Model, Unit};
pub use view::{BoxView, RigView};

/// Frames made at once.
pub const STEP: usize = 32;
/// One channel of a step.
pub type Mono = [f32; STEP];
pub const SILENCE: Mono = [0.0; STEP];
/// Both sides of a step.
pub type Stereo = [Mono; 2];
/// Below this a step is silence (-120 dB).
const QUIET: f32 = 1e-6;
/// Seconds one thing takes to become another: cables, switches, devices.
const FADE: f64 = 0.01;

/// Switch and knobs of every place, 0..=1, as the parameters have them.
pub type Knobs = [[f32; KNOBS + 1]; BOXES];

pub fn quiet(x: &Mono) -> bool {
    x.iter().all(|x| x.abs() < QUIET)
}

fn peak(x: &Stereo) -> f32 {
    x.iter().flatten().fold(0.0, |p, x| p.max(x.abs()))
}

/// Values from `from` to `to` over a step.
pub(crate) fn line((from, to): (f32, f32)) -> impl Iterator<Item = f32> {
    let step = (to - from) / STEP as f32;
    (1..=STEP).map(move |i| from + step * i as f32)
}

/// Adds `x`, louder or softer from the start of the step to its end.
fn add(y: &mut Stereo, x: &Stereo, gain: (f32, f32)) {
    if gain == (1.0, 1.0) {
        y.iter_mut().flatten().zip(x.iter().flatten()).for_each(|(y, x)| *y += x);
    } else if gain != (0.0, 0.0) {
        for (y, x) in y.iter_mut().zip(x) {
            y.iter_mut().zip(x).zip(line(gain)).for_each(|((y, x), gain)| *y += x * gain);
        }
    }
}

/// `now` on its way to `to`, at most `most` further.
pub(crate) fn near(now: f32, to: f32, most: f32) -> f32 {
    now + (to - now).clamp(-most, most)
}

/// Which wah the player's foot stands on, and where its knob says it rests: the first that is on.
pub fn wah(rig: &Rig, knobs: &Knobs) -> Option<f32> {
    let foot = |i: usize| rig.device(i).filter(|m| m.wants(amp_kit::Gesture::Foot)).and_then(|m| m.knob("pedal"));
    (0..BOXES).find_map(|i| foot(i).filter(|_| knobs[i][0] >= 0.5).map(|k| knobs[i][k + 1].clamp(0.0, 1.0)))
}
