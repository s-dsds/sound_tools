//! Drummer without the plugin: an acoustic kit that stands in a room and is played by somebody.
//!
//! * [`params`]: every parameter, its range, id and saved-state key.
//! * [`patch`]: a complete kit (a name and the parameter values) and its JSON form.
//! * [`keys`]: which key plays what.
//! * [`hands`]: two hands that take turns, and strokes that wait for their moment.
//! * [`pieces`]: what the parameters make of the eleven pieces, and how a blow changes with its force.
//! * [`mics`]: where everything stands, and what each microphone hears of it.
//! * [`engine`]: notes in, sound out.
//! * [`render`]: whole phrases rendered offline.
//! * [`presets`]: the factory kits.
//! * [`telemetry`]: what the engine reports to an editor.
//!
//! The drums themselves are [`drum_synth::stand`].

pub mod engine;
pub mod hands;
pub mod keys;
pub mod mics;
pub mod params;
pub mod patch;
pub mod pieces;
pub mod presets;
pub mod render;
pub mod telemetry;

pub use engine::{Engine, Note, Who, OUTPUTS, OUTPUT_NAMES};
pub use params::Values;
pub use patch::{Patch, PatchError};
pub use presets::factory_patches;
pub use render::{render, RenderNote};
pub use telemetry::Telemetry;
