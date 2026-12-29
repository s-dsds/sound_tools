//! The factory sounds, each with a phrase that shows what it is for.
//!
//! How loud each one is comes from the table in `levels.rs`, which
//! `cargo run --release -p sweep-engine --example sweep-levels` measures and prints.

mod levels;
mod sounds;

use crate::params::{index, LENGTH, LENGTH_BEATS};
use crate::patch::Patch;
use crate::picture;
use crate::render::RenderNote;
use std::sync::OnceLock;

/// What to play on a sound: one note, and time for all of it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Phrase {
    pub bpm: f64,
    pub key: u8,
    /// Length in beats, with the time to fade.
    pub beats: f64,
}

impl Phrase {
    pub fn seconds(&self) -> f64 {
        self.beats * 60.0 / self.bpm
    }

    pub fn notes(&self) -> Vec<RenderNote> {
        vec![RenderNote { beat: 0.0, beats: 1.0, key: self.key, velocity: 1.0 }]
    }
}

/// A sound of the factory and what to play on it.
#[derive(Clone, Debug, PartialEq)]
pub struct Preset {
    pub patch: Patch,
    pub phrase: Phrase,
}

pub const GROUPS: [&str; 3] = ["Risers", "Falls", "Impacts"];

/// All of them, group by group.
pub fn factory() -> &'static [Preset] {
    static ALL: OnceLock<Vec<Preset>> = OnceLock::new();
    ALL.get_or_init(|| {
        [sounds::risers(), sounds::falls(), sounds::impacts()]
            .into_iter()
            .zip(GROUPS)
            .flat_map(|(sounds, group)| sounds.into_iter().map(move |s| (s, group)))
            .map(|((mut patch, key), group)| {
                patch.group = group.to_owned();
                let db = levels::LEVELS.iter().find(|(name, _)| *name == patch.name).map_or(0.0, |l| l.1);
                let patch = patch.with("volume", db);
                let bpm = 150.0;
                let phrase = Phrase { bpm, key, beats: picture::seconds(&patch.values, bpm) * bpm / 60.0 + 1.0 };
                Preset { patch, phrase }
            })
            .collect()
    })
}

/// Their sounds alone.
pub fn factory_patches() -> Vec<Patch> {
    factory().iter().map(|p| p.patch.clone()).collect()
}

/// What the sounds are written in.
impl Patch {
    fn named(name: &str, direction: &str, length: &str) -> Self {
        let mut patch = Self::init().pick("direction", direction).pick("length", length);
        patch.name = name.to_owned();
        patch
    }

    fn set(self, values: &[(&str, f32)]) -> Self {
        values.iter().fold(self, |p, (key, value)| p.with(key, *value))
    }

    /// Level; low cut from and to; high cut from and to; resonance and smoothness.
    fn noise(self, level: f32, low: (f32, f32), high: (f32, f32), reso: f32, smooth: f32) -> Self {
        self.set(&[("noise_level", level), ("noise_low_from", low.0), ("noise_low_to", low.1), ("noise_high_from", high.0)])
            .set(&[("noise_high_to", high.1), ("noise_reso", reso), ("noise_smooth", smooth)])
    }

    /// Wave and level; voices and detune; rise; high cut from and to.
    fn tone(self, (wave, level): (&str, f32), (voices, detune): (f32, f32), rise: f32, high: (f32, f32)) -> Self {
        self.pick("tone_wave", wave)
            .set(&[("tone_level", level), ("tone_voices", voices), ("tone_detune", detune), ("tone_rise", rise)])
            .set(&[("tone_high_from", high.0), ("tone_high_to", high.1)])
    }

    fn alarm(self, semitones: f32, rate: &str, glide: f32) -> Self {
        self.with("alarm", semitones).pick("alarm_rate", rate).with("alarm_glide", glide)
    }

    fn pulse(self, depth: f32, rate: &str, rush: bool) -> Self {
        self.with("pulse_depth", depth).pick("pulse_rate", rate).with("rush", f32::from(u8::from(rush)))
    }

    /// Level; from and to; how long it falls.
    fn sub(self, level: f32, (from, to): (f32, f32), fall: f32) -> Self {
        self.set(&[("sub_level", level), ("sub_from", from), ("sub_to", to), ("sub_fall", fall)])
    }

    /// Level; dark and bright; how long; smear.
    fn body(self, level: f32, (dark, bright): (f32, f32), tail: f32, smear: f32) -> Self {
        self.set(&[("body_level", level), ("body_from", dark), ("body_to", bright), ("tail", tail), ("smear", smear)])
    }

    /// Length in beats as the engine takes it.
    pub fn beats(&self) -> f64 {
        LENGTH_BEATS[index(&self.values, LENGTH).min(LENGTH_BEATS.len() - 1)]
    }
}
