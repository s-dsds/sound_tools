//! Filters and effects for heavy bass. Contract: docs/design/growl.md, "bass-fx".
//!
//! Every unit is stereo and works in place: `set` what it should be, then `process` a block of at
//! most [`MAX_BLOCK`] frames, over which it glides there (longer blocks work, the glide then takes
//! the first `MAX_BLOCK` frames). `reset` clears the sound and makes the next `set` a jump.
//! `idle` is true once nothing is left to ring (below -100 dB): with silent input the caller may
//! then stop calling. Nothing allocates after `new`.

mod average;
mod bands;
mod bent;
mod climb;
mod delay;
mod dist;
mod eq;
mod filter;
mod half;
mod hyper;
mod line;
mod output;
mod phaser;
mod reverb;
mod settings;
mod shifter;
mod split;
mod squash;
mod tools;

pub use bands::DistBand;
pub use climb::Down;
pub use delay::Delay;
pub use dist::Dist;
pub use eq::Eq;
pub use filter::{Filter, OverFilter};
pub use half::{Down2, Up2};
pub use hyper::Hyper;
pub use output::Output;
pub use phaser::Phaser;
pub use reverb::Reverb;
pub use settings::*;
pub use shifter::Shifter;
pub use split::Split;
pub use squash::Squash;

/// The small pieces the units are made of, for crates that build more units in the same way.
pub mod parts {
    pub use crate::half::{design, Half, STEEP, STEEP_WIDTH};
    pub use crate::line::Line;
    pub use crate::tools::*;
}

/// The longest block a glide is spread over.
pub const MAX_BLOCK: usize = 64;
