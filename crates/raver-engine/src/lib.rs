//! The Raver synthesiser without the plugin: stabs, hoovers, saws, basses, kicks and sirens.
//!
//! * [`params`]: every parameter, its range, id and saved-state key.
//! * [`patch`]: a complete sound (a name and the parameter values) and its JSON form.
//! * [`chord`]: the chord one key plays.
//! * [`osc`]: band-limited oscillators, and the waveforms for drawing.
//! * [`shape`]: envelopes, the pitch path and LFOs as curves, for the voices and for drawing.
//! * [`filter`]: the ladder and the state-variable filter, and their responses for drawing.
//! * [`drive`]: the distortion.
//! * [`matrix`]: modulation sources and targets.
//! * [`engine`]: notes in, sound out.
//! * [`render`]: whole phrases rendered offline.
//! * [`presets`]: the factory patches, each with a phrase that suits it.
//! * [`telemetry`]: what the engine reports to an editor.

pub mod chord;
pub mod drive;
pub mod engine;
mod ensemble;
pub mod filter;
mod finish;
mod half;
pub mod matrix;
pub mod osc;
pub mod params;
pub mod patch;
pub mod presets;
pub mod render;
pub mod shape;
pub mod telemetry;
mod voice;

pub use engine::{Engine, Expression, Note, Who};
pub use params::Values;
pub use patch::{Patch, PatchError};
pub use presets::factory_patches;
pub use render::{render, RenderNote};
pub use telemetry::Telemetry;
