//! Four plucked instruments without the plugin: Upright, Offbeat, Wacka and Roots. No samples.
//!
//! * [`kind`]: the instruments: strings, ranges, key zones, playing styles.
//! * [`params`]: every parameter, its range, id and saved-state key.
//! * [`patch`]: a complete sound (parameter values and patterns).
//! * [`file`]: patches as JSON.
//! * [`player`]: keys and patterns in, movements of two hands out.
//! * [`voices`]: what the hands do, played on modelled strings.
//! * [`rack`]: pedals, amp, echo, springs and all else after the strings.
//! * [`engine`]: notes in, sound out. [`mod@render`]: the same offline.
//! * [`presets`]: the factory sounds.
//! * [`telemetry`]: what the editor shows of it.
//!
//! See docs/design/strings.md.

pub mod engine;
pub mod file;
pub mod kind;
pub mod params;
pub mod patch;
pub mod player;
pub mod presets;
pub mod rack;
pub mod render;
mod scope;
pub mod telemetry;
pub mod voices;

pub use engine::Engine;
pub use file::PatchError;
pub use kind::Kind;
pub use patch::{Grooves, Patch};
pub use presets::factory_patches;
pub use render::{render, RenderNote};
pub use telemetry::Telemetry;
