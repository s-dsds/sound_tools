//! The factory sounds, each with a phrase that shows what it is for.
//!
//! The groups are files; a sound is written down as what differs from one plain saw. How loud each
//! one is comes from the table in `levels.rs`, which `cargo run --example raver-levels` measures
//! and prints: so the sounds can be compared, and changing one does not mean guessing its level.

mod basses;
mod brass;
mod hoovers;
mod keys;
mod kicks;
mod levels;
pub mod phrases;
mod saws;
mod sirens;
mod stabs;
mod wide;

use crate::matrix::pitch_amount;
use crate::params::{self, slot, SLOTS};
use crate::patch::Patch;
use phrases::Phrase;
use std::sync::OnceLock;

/// A sound of the factory and what to play on it.
#[derive(Clone, Debug, PartialEq)]
pub struct Preset {
    pub patch: Patch,
    pub phrase: Phrase,
}

pub const GROUPS: [&str; 9] =
    ["Hoovers", "Stabs", "Saws", "Basses", "Kicks", "Screeches & Sirens", "Brass & Strings", "Keys", "Hard & Wide"];

/// All of them, group by group.
pub fn factory() -> &'static [Preset] {
    static ALL: OnceLock<Vec<Preset>> = OnceLock::new();
    ALL.get_or_init(|| {
        let groups =
            [hoovers::all(), stabs::all(), saws::all(), basses::all(), kicks::all(), sirens::all(), brass::all(), keys::all(), wide::all()];
        groups
            .into_iter()
            .zip(GROUPS)
            .flat_map(|(presets, group)| presets.into_iter().map(move |p| (p, group)))
            .map(|(mut p, group)| {
                p.patch.group = group.to_owned();
                p.patch = p.patch.levelled();
                p
            })
            .collect()
    })
}

/// Their sounds alone.
pub fn factory_patches() -> Vec<Patch> {
    factory().iter().map(|p| p.patch.clone()).collect()
}

/// A new sound: nothing but one oscillator at a time, and quiet until told otherwise.
fn new(name: &str) -> Patch {
    let mut patch = Patch::init().with("osc1_level", 0.0);
    patch.name = name.to_owned();
    patch
}

/// What the sounds are written in.
impl Patch {
    /// At its level from the table; a sound that is not in it yet stays at 0 dB.
    fn levelled(self) -> Self {
        let db = levels::LEVELS.iter().find(|(name, _)| *name == self.name).map_or(0.0, |l| l.1);
        self.with("volume", db)
    }

    fn plays(self, phrase: Phrase) -> Preset {
        Preset { patch: self, phrase }
    }

    fn set(self, values: &[(&str, f32)]) -> Self {
        values.iter().fold(self, |p, (key, value)| p.with(key, *value))
    }

    /// Oscillator `n`: wave, level, octave.
    fn osc(self, n: usize, wave: &str, level: f32, octave: i32) -> Self {
        self.pick(&format!("osc{n}_wave"), wave).with(&format!("osc{n}_level"), level).with(&format!("osc{n}_octave"), octave as f32)
    }

    /// Semitones and cents of oscillator `n`.
    fn tuned(self, n: usize, semi: f32, fine: f32) -> Self {
        self.with(&format!("osc{n}_semi"), semi).with(&format!("osc{n}_fine"), fine)
    }

    fn width(self, n: usize, width: f32) -> Self {
        self.with(&format!("osc{n}_width"), width)
    }

    fn sub(self, wave: &str, level: f32, octave: &str) -> Self {
        self.pick("sub_wave", wave).with("sub_level", level).pick("sub_octave", octave)
    }

    fn unison(self, copies: usize, detune: f32, spread: f32) -> Self {
        self.set(&[("unison", copies as f32), ("detune", detune), ("spread", spread)])
    }

    fn chord(self, name: &str) -> Self {
        self.pick("chord", name)
    }

    fn mono(self, mode: &str, glide: f32) -> Self {
        self.pick("mode", mode).with("glide", glide)
    }

    /// The pitch: start, time to the turning point, that point, time back, curve.
    fn path(self, start: f32, time: f32, turn: f32, back: f32, curve: f32) -> Self {
        self.set(&[("pitch_start", start), ("pitch_time", time), ("pitch_turn", turn), ("pitch_back", back), ("pitch_curve", curve)])
    }

    fn fall(self, semitones: f32, ms: f32) -> Self {
        self.set(&[("pitch_fall", semitones), ("pitch_fall_time", ms)])
    }

    /// Kind, cutoff, resonance, drive, octaves of the envelope.
    fn filter(self, kind: &str, cutoff: f32, reso: f32, drive: f32, env: f32) -> Self {
        self.pick("filter", kind).set(&[("cutoff", cutoff), ("reso", reso), ("filter_drive", drive), ("filter_env", env)])
    }

    /// Attack, decay, sustain, release of envelope `n`.
    fn env(self, n: usize, attack: f32, decay: f32, sustain: f32, release: f32) -> Self {
        let key = |s: &str| format!("env{n}_{s}");
        self.with(&key("attack"), attack).with(&key("decay"), decay).with(&key("sustain"), sustain).with(&key("release"), release)
    }

    fn lfo(self, n: usize, shape: &str, hz: f32) -> Self {
        self.pick(&format!("lfo{n}_shape"), shape).with(&format!("lfo{n}_hz"), hz)
    }

    fn synced(self, n: usize, shape: &str, rate: &str, mode: &str) -> Self {
        self.pick(&format!("lfo{n}_shape"), shape)
            .with(&format!("lfo{n}_sync"), 1.0)
            .pick(&format!("lfo{n}_rate"), rate)
            .pick(&format!("lfo{n}_mode"), mode)
    }

    /// A connection in the next free slot of the matrix.
    fn route(self, source: &str, target: &str, amount: f32) -> Self {
        let n = (0..SLOTS).find(|n| self.values[params::slot(*n) + slot::SOURCE] == 0.0).expect("a free slot") + 1;
        self.pick(&format!("mod{n}_source"), source).pick(&format!("mod{n}_target"), target).with(&format!("mod{n}_amount"), amount)
    }

    /// The same to a pitch, in semitones.
    fn bends(self, source: &str, target: &str, semitones: f32) -> Self {
        self.route(source, target, pitch_amount(semitones))
    }

    /// The wheel brings in LFO `n` as a vibrato.
    fn wheel_vibrato(self, n: usize) -> Self {
        let patch = self.bends(&format!("LFO {n}"), "Pitch", 0.5);
        let slot = (0..SLOTS).rev().find(|n| patch.values[params::slot(*n) + slot::SOURCE] != 0.0).expect("the slot just taken") + 1;
        patch.pick(&format!("mod{slot}_via"), "Wheel")
    }

    fn dist(self, kind: &str, drive: f32, tone: f32) -> Self {
        self.pick("dist", kind).set(&[("dist_drive", drive), ("dist_tone", tone)])
    }

    /// Chords bent as a whole.
    fn together(self) -> Self {
        self.pick("dist_place", "Together")
    }

    /// The low cut in Hz and how much air.
    fn finish(self, low_cut: f32, air: f32) -> Self {
        self.set(&[("low_cut", low_cut), ("air", air)])
    }

    fn ensemble(self, kind: &str, depth: f32, mix: f32) -> Self {
        self.pick("ensemble", kind).set(&[("ensemble_depth", depth), ("ensemble_mix", mix)])
    }
}
