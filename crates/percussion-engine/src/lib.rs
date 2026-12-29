//! Percussion without the plugin: things that stand, lie in a hand or belong to somebody, and are struck and shaken.
//!
//! * [`params`]: every parameter, its range, id and saved-state key.
//! * [`patch`]: a complete set-up (a name and the parameter values) and its JSON form.
//! * [`keys`]: which key plays what.
//! * [`bank`]: modes that ring on when they are struck again and sleep when nothing is left of them, and blows.
//! * [`shapes`], [`skin`]: congas, bongos, timbales, and the ways a hand strikes them.
//! * [`things`]: cowbell, timbale shell, triangle, woodblock, clave.
//! * [`tambourine`], [`shaker`], [`people`]: jingles that meet, grains that follow a hand, claps and a snap.
//! * [`hands`]: two hands that take turns, and strokes that wait for their moment.
//! * [`engine`]: notes in, sound out.
//! * [`render`]: whole phrases rendered offline.
//! * [`presets`]: the factory sounds.
//! * [`telemetry`]: what the engine reports to an editor.
//!
//! Nothing in here drives, clips or compresses: the loudest things are as loud as they are.

pub mod bank;
pub mod engine;
pub mod hands;
pub mod keys;
pub mod params;
pub mod patch;
pub mod people;
pub mod presets;
pub mod render;
pub mod rng;
pub mod shaker;
pub mod shapes;
pub mod skin;
pub mod tambourine;
pub mod telemetry;
pub mod things;

pub use engine::{Engine, Note, Who};
pub use params::Values;
pub use patch::{Patch, PatchError};
pub use presets::factory_patches;
pub use render::{render, RenderNote};
pub use telemetry::Telemetry;
