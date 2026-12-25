//! The Growl bass synth without the plugin: parameters, patches, voices, modulation, effects.
//!
//! * [`params`]: every parameter, its range, id and saved-state key.
//! * [`patch`]: a complete sound (parameter values, curves, patterns, modulation matrix).
//! * [`curve`]: how LFO curves, wobbles and bends are evaluated, for the engine and for drawing.
//! * [`file`]: patches as JSON.
//! * [`program`]: a patch compiled for the audio thread.
//! * [`engine`]: notes in, sound out.
//! * [`render`] and [`resample`]: whole sounds rendered offline.
//! * [`presets`]: the factory patches.

pub mod curve;
pub mod engine;
pub mod file;
pub mod params;
pub mod patch;
pub mod presets;
pub mod program;
pub mod render;
pub mod resample;
pub mod telemetry;

pub use engine::Engine;
pub use file::PatchError;
pub use patch::{Patch, Source};
pub use presets::factory_patches;
pub use program::Program;
pub use render::{render, RenderNote};
pub use resample::resample;
pub use telemetry::Telemetry;
