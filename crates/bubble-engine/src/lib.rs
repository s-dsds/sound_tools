//! The Bubble organ without the plugin: the organ of reggae, ska, dub and funk.
//!
//! * [`params`]: every parameter, its range, id and saved-state key.
//! * [`patch`]: a complete sound, and sounds as JSON.
//! * [`wheels`]: the tone generator of the tonewheel organ: gears, foldback.
//! * [`combo`]: the twelve oscillators and the dividers of the transistor organ.
//! * [`engine`]: notes in, sound out.
//! * [`render`]: whole phrases rendered offline.
//! * [`presets`]: the factory's sounds.

pub mod combo;
pub mod engine;
mod glide;
mod halfband;
mod keys;
pub mod params;
pub mod patch;
mod preamp;
pub mod presets;
pub mod render;
mod rotary;
mod scanner;
mod steer;
pub mod telemetry;
pub mod wheels;

pub use engine::Engine;
pub use params::Values;
pub use patch::{Patch, PatchError};
pub use presets::{factory, factory_patches, Phrase, Preset};
pub use render::{render, RenderNote};
pub use telemetry::Telemetry;

/// Everything that is worked out now and then instead of for every frame is worked out every this
/// many frames, counted from the reset: so what comes out does not depend on the host's blocks.
pub const GRID: usize = 32;
