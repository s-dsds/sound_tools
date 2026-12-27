//! Three electric keyboards, modelled from what moves in them: no samples.
//!
//! * a tine piano: a steel tine struck by a neoprene tip, heard by a magnetic pickup ([`tine`]);
//! * a reed piano: a steel reed swinging through a charged plate ([`reed`]);
//! * a struck-string keyboard: a rubber tip that hits a string and holds it, two pickups ([`strings`]).
//!
//! The rest is the same for all: a small preamp with drive, a speaker and a tremolo, each of which
//! can be switched off, and [`engine`], which turns notes into sound. A sound is a [`Patch`]:
//! parameter values with a name, stored as JSON ([`file`]); [`presets`] has the factory's.

pub mod engine;
pub mod file;
mod hammer;
mod keybed;
mod knobs;
mod modes;
mod output;
pub mod params;
pub mod patch;
pub mod presets;
pub mod reed;
pub mod render;
pub mod strings;
mod struck;
pub mod telemetry;
pub mod tine;
mod voice;

pub use engine::Engine;
pub use file::PatchError;
pub use output::drive_curve;
pub use patch::Patch;
pub use presets::factory_patches;
pub use render::{render, RenderNote};
pub use telemetry::Telemetry;
