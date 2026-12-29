//! Stomp without the plugin: hard kicks and the basses made of their tails.
//!
//! One falling sine goes three ways: through a drive of its own while the punch lasts, through three
//! stages of equaliser and drive for the tail, and past everything as a clean sub. A click goes on
//! top. All of it is made at eight times the rate with the clipper of `dsp_kit::clip`.
//!
//! * [`params`]: every parameter, its range, id and saved-state key.
//! * [`patch`]: a complete sound (a name and the parameter values) and its JSON form.
//! * [`shape`]: how pitch and levels move from the start of a note.
//! * [`filter`]: low cut, high cut, bell and shelf, and their responses for drawing.
//! * [`engine`]: notes in, sound out.
//! * [`render`]: whole phrases rendered offline.
//! * [`picture`]: one hit as a window draws it.
//! * [`presets`]: the factory sounds, each with a phrase that suits it.
//! * [`telemetry`]: what the engine reports to an editor.

mod bus;
mod config;
pub mod engine;
pub mod filter;
mod middle;
pub mod params;
pub mod patch;
pub mod picture;
pub mod presets;
pub mod render;
pub mod shape;
pub mod telemetry;
mod voice;
#[cfg(test)]
mod work;

pub use config::Cut;
pub use engine::{Engine, Expression, Note, Who};
pub use params::Values;
pub use patch::{Patch, PatchError};
pub use presets::factory_patches;
pub use render::{render, RenderNote};
pub use telemetry::Telemetry;
