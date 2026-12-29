//! An acoustic piano, from an upright to a small grand, modelled from what moves in it: no samples.
//!
//! * [`keybed`]: what every key is made of: pitch, stiffness, masses, decay, hammer.
//! * [`hammer`]: a small mass with felt that gets harder the further it is pressed.
//! * [`strings`]: the strings of one key, coupled by the bridge they share.
//! * [`board`]: the soundboard and the wood of the keys.
//! * [`halo`]: all the other strings, which ring along while no damper is on them.
//! * [`engine`]: notes in, sound out. [`render`] plays whole phrases offline.
//! * [`params`], [`patch`], [`presets`]: a sound is a name and a few values.
//!
//! Everything after the felt is linear, so nothing can fold back: no sound has a frequency the strings and the
//! wood do not have.

pub mod board;
pub mod engine;
pub mod halo;
pub mod hammer;
pub mod keybed;
mod lanes;
pub mod params;
pub mod patch;
pub mod presets;
pub mod render;
pub mod strings;
pub mod telemetry;
mod voice;

pub use engine::{Engine, Expression, Note, Who};
pub use params::Values;
pub use patch::{Patch, PatchError};
pub use presets::factory_patches;
pub use render::{render, RenderNote};
pub use telemetry::Telemetry;
