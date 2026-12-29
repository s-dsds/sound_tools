//! The factory patches, and a phrase to try each with.
//!
//! Each is named by what it is for. `level` at the end is measured, not guessed: the test in
//! `tests/presets.rs` holds all of them to one loudness and prints how far each is off.

mod clean;
mod phrases;
mod reeds;
mod strings;
mod tines;

use crate::patch::Patch;
use std::sync::LazyLock;

pub use phrases::{phrase, Phrase, Use};

struct Preset {
    patch: Patch,
    made_for: Use,
}

static PRESETS: LazyLock<Vec<Preset>> = LazyLock::new(|| {
    let init = Preset { patch: Patch::init(), made_for: Use::Ballad };
    std::iter::once(init).chain(tines::all()).chain(reeds::all()).chain(strings::all()).chain(clean::all()).collect()
});
static PATCHES: LazyLock<Vec<Patch>> = LazyLock::new(|| PRESETS.iter().map(|p| p.patch.clone()).collect());

/// Every factory patch, the init patch first. Built on first use, not for the audio thread.
pub fn factory_patches() -> &'static [Patch] {
    &PATCHES
}

/// What a patch is for.
fn use_of(patch: &Patch) -> Use {
    PRESETS.iter().find(|p| p.patch.name == patch.name).map_or(Use::Stab, |p| p.made_for)
}

/// A patch of an instrument with some values (plain) by key, and its volume in dB.
fn preset(name: &str, category: &str, made_for: Use, model: &str, level: f32, values: &[(&str, f32)]) -> Preset {
    let patch = Patch::named(name, category).pick("keys_model", model).with("master_volume", level);
    Preset { patch: values.iter().fold(patch, |p, &(key, v)| p.with(key, v)), made_for }
}

/// The speakers by number, as the parameter counts them.
const SMALL: f32 = 1.0;
const TWELVES: f32 = 2.0;
const TENS: f32 = 3.0;
