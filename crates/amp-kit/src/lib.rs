//! Pedals, amps, speakers, echo and springs for plucked strings, all from formulas: no samples
//! and no recorded impulse responses. Contract: docs/design/strings.md, "amp-kit".
//!
//! Every unit works like those of bass-fx: `set` what it should be, then `process` a block of at
//! most [`MAX_BLOCK`] frames, over which it glides there (longer blocks work, the glide then takes
//! the first `MAX_BLOCK` frames). `reset` clears the sound and makes the next `set` a jump. `idle`
//! is true once nothing is left to ring (below -100 dB): with silent input the caller may then
//! stop calling. Nothing allocates after `new`.
//!
//! Pedals and amps have one channel and work in place. [`Cab`] takes one in and gives two. [`Echo`]
//! and [`Spring`] are sends: they give only what they add.

mod amp;
mod cab;
mod circuit;
mod comp;
mod console;
mod desk;
mod device;
mod early;
mod echo;
mod fuzz;
mod grid;
mod isolator;
mod late;
mod mono;
mod phaser;
mod plate;
mod resample;
mod room;
mod section;
mod settings;
mod spring;
mod stack;
mod swirl;
mod table;
mod tape;
mod tapebox;
mod trem;
mod wah;
mod weight;

pub use amp::Amp;
pub use cab::Cab;
pub use comp::Comp;
pub use console::Console;
pub use desk::Desk;
pub use device::Device;
pub use echo::Echo;
pub use fuzz::Fuzz;
pub use isolator::Isolator;
pub use mono::Switch;
pub use phaser::Phaser;
pub use plate::Plate;
pub use room::Room;
pub use settings::*;
pub use spring::Spring;
pub use swirl::Swirl;
pub use table::*;
pub use tape::Tape;
pub use tapebox::TapeBox;
pub use trem::Trem;
pub use wah::Wah;
pub use weight::Weight;

/// The longest block a glide is spread over.
pub const MAX_BLOCK: usize = bass_fx::MAX_BLOCK;
