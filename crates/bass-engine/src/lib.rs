//! The Growl bass synth without the plugin: parameters, patches, voices, modulation, effects.
//!
//! * [`params`]: every parameter, its range, id and saved-state key.
//! * [`patch`]: a complete sound (parameter values, curves, patterns, modulation matrix).
//! * [`curve`]: how LFO curves, wobbles and bends are evaluated, for the engine and for drawing.
//! * [`lanes`]: the ready-made wobble lanes.
//! * [`file`]: patches as JSON.
//! * [`program`]: a patch compiled for the audio thread.
//! * [`engine`]: notes in, sound out.
//! * [`render`] and [`resample`]: whole sounds rendered offline.
//! * [`presets`]: the factory patches.

pub mod curve;
pub mod engine;
mod env;
mod fade;
pub mod file;
mod filters;
mod gen;
mod keys;
pub mod lanes;
mod lfo;
mod matrix;
pub mod params;
pub mod patch;
pub mod presets;
pub mod program;
mod rack;
pub mod render;
pub mod resample;
pub mod telemetry;
mod voice;
mod wobble;

pub use engine::Engine;
pub use file::PatchError;
pub use patch::{Patch, Source};
pub use presets::factory_patches;
pub use program::Program;
pub use render::{render, RenderNote};
pub use resample::{resample, resample_unless};
pub use telemetry::Telemetry;
pub use wobble::{rate_key_name, RATE_KEY, RATE_KEYS};
