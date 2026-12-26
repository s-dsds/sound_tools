//! Four plucked instruments without the plugin: Upright, Offbeat, Wacka and Roots. No samples. And Dubwise, their
//! rig as an effect of its own.
//!
//! * [`kind`]: the instruments: strings, ranges, key zones, playing styles.
//! * [`params`]: every parameter, its range, id and saved-state key.
//! * [`patch`]: a complete sound (parameter values and patterns).
//! * [`file`]: patches as JSON.
//! * [`player`]: keys and patterns in, movements of two hands out.
//! * [`voices`]: what the hands do, played on modelled strings.
//! * [`rig`]: pedals, amps, echoes and all else after the strings, plugged together in any way.
//!   [`rigs`]: whole ones to start from. [`master`]: what comes after the rig.
//! * [`effect`]: what an effect has instead of player, voices and master.
//! * [`engine`]: notes in, sound out. [`mod@render`]: the same offline.
//! * [`presets`]: the factory sounds. [`takes`]: each of them recorded in two or three ways.
//! * [`telemetry`]: what the editor shows of it. [`look`]: what it draws of a sound nobody plays yet.
//!
//! See docs/design/strings.md.

pub mod effect;
pub mod engine;
pub mod file;
pub mod kind;
pub mod look;
pub mod master;
pub mod params;
pub mod patch;
pub mod player;
pub mod presets;
pub mod render;
pub mod rig;
pub mod rigs;
mod scope;
pub mod takes;
pub mod telemetry;
pub mod voices;

pub use engine::Engine;
pub use file::PatchError;
pub use kind::Kind;
pub use patch::{Grooves, Patch};
pub use presets::{factory_patches, factory_takes};
pub use render::{render, RenderNote};
pub use rig::{Board, Rig, RigChange};
pub use takes::{factory_take, Take};
pub use telemetry::Telemetry;
