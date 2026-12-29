//! The Glass synthesiser without the plugin: six sine operators that bend each other's phase.
//!
//! * [`params`]: every parameter, its range, id and saved-state key.
//! * [`patch`]: a complete sound (a name and the parameter values) and its JSON form.
//! * [`algorithm`]: who bends whom.
//! * [`envelope`]: an operator's level over time.
//! * [`limit`]: how far an operator may be bent before something folds back into what is heard.
//! * [`engine`]: notes in, sound out.
//! * [`render`]: whole phrases rendered offline.
//! * [`presets`]: the factory sounds, each with a phrase that suits it.
//! * [`telemetry`]: what the engine reports to an editor.

pub mod algorithm;
pub mod engine;
pub mod envelope;
mod filter;
mod halve;
pub mod limit;
pub mod params;
pub mod patch;
pub mod presets;
pub mod render;
mod sine;
pub mod telemetry;
mod voice;

pub use engine::{Engine, Expression, Note, Who};
pub use params::Values;
pub use patch::{Patch, PatchError};
pub use presets::factory_patches;
pub use render::{render, RenderNote};
pub use telemetry::Telemetry;
