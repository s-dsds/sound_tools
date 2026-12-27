//! The factory's sounds, named by what they are for, each with a phrase that suits it.

mod house;
mod phrases;
mod reggae;
mod ska;
mod wheels;

use crate::params::{self as p};
use crate::Patch;
use std::sync::OnceLock;

pub use phrases::{Line, Phrase};

/// A sound of the factory.
pub struct Preset {
    pub patch: Patch,
    /// What it is played with when it is shown or measured.
    pub phrase: Phrase,
}

/// How presets are written down: name, phrase, drawbars or tabs, and what differs from the default.
type Entry = (&'static str, Phrase, &'static str, &'static [(usize, f32)]);

fn list(category: &'static str, entries: &[Entry]) -> Vec<Preset> {
    let make = |(name, phrase, bars, others): &Entry| {
        let mut patch = Patch { name: (*name).into(), category: category.into(), ..Patch::default() };
        // Four digits are the tabs of the combo, nine the drawbars of the other one.
        if bars.len() == p::TABS {
            patch = patch.with(p::MODEL, 1.0).with(p::ROTARY_ON, 0.0).with(p::DRIVE, 0.1);
            for (i, c) in bars.chars().enumerate() {
                patch = patch.with(p::TAB_16 + i, c.to_digit(10).unwrap_or(0) as f32);
            }
        } else {
            patch = patch.bars(bars);
        }
        for (index, value) in *others {
            patch = patch.with(*index, *value);
        }
        Preset { patch, phrase: *phrase }
    };
    entries.iter().map(make).collect()
}

/// Every factory sound, category by category.
pub fn factory() -> &'static [Preset] {
    static ALL: OnceLock<Vec<Preset>> = OnceLock::new();
    ALL.get_or_init(|| [reggae::presets(), ska::presets(), wheels::presets(), house::presets()].into_iter().flatten().collect())
}

/// The same without the phrases.
pub fn factory_patches() -> impl Iterator<Item = &'static Patch> {
    factory().iter().map(|p| &p.patch)
}
