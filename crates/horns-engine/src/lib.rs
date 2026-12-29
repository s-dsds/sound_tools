//! A horn section for ska, rocksteady, dub and funk, without the plugin: trumpet, trombone and
//! tenor saxophone, each a physical model with a player who breathes, tongues and bends.
//!
//! * [`params`]: every parameter, its range, id and saved-state key.
//! * [`patch`]: a complete sound, and patches as JSON.
//! * [`presets`]: the factory patches.
//! * [`engine`]: notes in, sound out.
//! * [`render`]: whole phrases rendered offline.
//! * [`brass`], [`reed`], [`valve`]: the models; [`instrument`]: the three instruments built on
//!   them; [`tuning`]: what was measured on those.
//! * [`gesture`]: how a note is played; [`player`]: one player with an instrument.
//! * [`measure`]: pitch, partials and level of a recording, to calibrate and test.
//! * [`voicing`]: who plays what; [`bell`]: mutes and tone.
//! * [`air`]: breath one hears; [`habit`]: what a player does untold.

pub mod air;
pub mod bell;
pub mod brass;
pub mod engine;
pub mod gesture;
pub mod habit;
mod halve;
pub mod horn;
pub mod instrument;
pub mod measure;
pub mod params;
pub mod patch;
pub mod player;
pub mod presets;
pub mod reed;
pub mod render;
pub mod telemetry;
pub mod tuning;
pub mod valve;
pub mod voicing;

pub use engine::{Engine, Expression};
pub use params::Articulation;
pub use patch::{Patch, PatchError};
pub use presets::factory_patches;
pub use render::{render, RenderNote};
pub use telemetry::Telemetry;
