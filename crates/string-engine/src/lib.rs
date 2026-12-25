//! Four plucked instruments without the plugin: Upright, Offbeat, Wacka and Roots. No samples.
//!
//! * [`kind`]: the instruments: strings, ranges, key zones, playing styles.
//! * [`params`]: every parameter, its range, id and saved-state key.
//! * [`patch`]: a complete sound (parameter values and patterns).
//! * [`file`]: patches as JSON.
//! * [`player`]: keys and patterns in, movements of two hands out.
//! * [`engine`]: notes in, sound out.
//! * [`telemetry`]: what the editor shows of it.
//!
//! See docs/design/strings.md.

pub mod engine;
pub mod file;
pub mod kind;
pub mod params;
pub mod patch;
pub mod player;
pub mod telemetry;

pub use engine::Engine;
pub use file::PatchError;
pub use kind::Kind;
pub use patch::{Grooves, Patch};
pub use telemetry::Telemetry;

/// The factory sounds of an instrument, best first. (Only the starting point for now.)
pub fn factory_patches(kind: Kind) -> &'static [Patch] {
    static PATCHES: std::sync::LazyLock<[Vec<Patch>; Kind::ALL.len()]> = std::sync::LazyLock::new(|| Kind::ALL.map(|k| vec![Patch::init(k)]));
    &PATCHES[kind as usize]
}
