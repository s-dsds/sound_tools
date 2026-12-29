//! Sweep without the plugin: risers, falls and impacts that last a musical time.
//!
//! A note is a journey: from its start to its end, so many beats later, noise opens, a tone climbs
//! and everything gets louder. Where it is on that way is read from the beats of the song, so it is
//! there on the beat, whatever the tempo does meanwhile. A hit goes by seconds instead, from full to
//! nothing.
//!
//! * [`params`]: every parameter, its range, id and saved-state key.
//! * [`patch`]: a complete sound (a name and the parameter values) and its JSON form.
//! * [`shape`]: how things move along the way.
//! * [`engine`]: notes and the song's beats in, sound out.
//! * [`render`]: whole phrases rendered offline, also through a change of tempo.
//! * [`picture`]: the way of a sound as a window draws it.
//! * [`presets`]: the factory sounds, each with a phrase that suits it.
//! * [`telemetry`]: what the engine reports to an editor.

mod bus;
mod clock;
mod config;
pub mod engine;
mod filter;
mod impact;
mod noise;
pub mod osc;
pub mod params;
pub mod patch;
pub mod picture;
pub mod presets;
pub mod render;
pub mod shape;
pub mod telemetry;
mod voice;

pub use clock::Song;
pub use engine::{Engine, Expression, Note, Who};
pub use params::Values;
pub use patch::{Patch, PatchError};
pub use presets::factory_patches;
pub use render::{render, RenderNote};
pub use telemetry::Telemetry;
