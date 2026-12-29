//! Growl Clean: mouths, machines and guns for modern dubstep, made to be cut into phrases. What
//! moves them is the wobble lane, so a pattern can give every half bar another word.

use super::modern::{new, Fit};
use crate::patch::{Patch, Source::*};

pub fn all() -> Vec<Patch> {
    vec![
        yoi_wide(), yah_tight(), talking_plate(), machine_talk(), metal_screech(), laser_chop(), riddim_square(), tear_wide(),
        gun(), half_time_sub(),
    ]
}

fn growl(name: &str) -> Patch {
    new(name, "Growl Clean")
}

/// One slow "yoi" per half bar, mouth wide open in the middle.
fn yoi_wide() -> Patch {
    growl("Yoi Wide")
        .osc(1, "yoi_wide", &[("level", 0.95), ("unison", 3.0), ("detune", 0.07), ("spread", 0.8)])
        .filter(1, "Ladder 12", 1700.0, 0.1, &[("drive", 0.3)])
        .pick("wobble_lane", "Two Halves")
        .band(1, "Tube", 0.4, "Mid")
        .band(2, "Soft clip", 0.25, "High")
        .scaled(Macro1, Wobble, &[("osc1_pos", 0.95), ("filter1_cutoff", 0.25)])
        .knob(1, "Move", 1.0, &[])
        .knob(2, "Talk", 0.0, &[("osc1_pos", 0.4), ("filter1_reso", 0.4)])
        .modern(&[("filter1_cutoff", 0.2)])
        .wheel(&[("osc1_pos", 0.5)])
        .fit(Fit { sub: 0.35, mid: -5.5, high: 4.0, volume: 3.4, width: 0.61 })
}

/// "Yah" on every beat, short and through the teeth.
fn yah_tight() -> Patch {
    growl("Yah Tight")
        .osc(1, "yah_tight", &[("level", 0.95), ("unison", 2.0), ("detune", 0.06), ("spread", 0.8)])
        .filter(1, "Ladder 12", 1100.0, 0.2, &[("drive", 0.3)])
        .pick("wobble_lane", "Quarters")
        .band(1, "Tube", 0.4, "Mid")
        .scaled(Macro1, Wobble, &[("osc1_pos", 1.0), ("filter1_cutoff", 0.3)])
        .knob(1, "Move", 1.0, &[])
        .knob(2, "Talk", 0.0, &[("osc1_pos", 0.4), ("osc1_warp", 0.3)])
        .warp(1, "Bend +", 0.0)
        .modern_one(&[("filter1_cutoff", 0.2)])
        .wheel(&[("filter1_reso", 0.4)])
        .fit(Fit { sub: 0.32, mid: -6.9, high: 2.1, volume: 4.7, width: 0.59 })
}

/// Vowels behind a comb, with a second mouth in front of them.
fn talking_plate() -> Patch {
    growl("Talking Plate")
        .osc(1, "talk_robot", &[("level", 0.95), ("unison", 2.0), ("detune", 0.05), ("spread", 0.8)])
        .filter(1, "Vowel", 760.0, 0.35, &[("mix", 0.6), ("drive", 0.2)])
        .filter(2, "Ladder 12", 4500.0, 0.1, &[("drive", 0.2)])
        .serial()
        .pick("wobble_lane", "Dotted")
        .band(1, "Soft clip", 0.4, "Mid")
        .scaled(Macro1, Wobble, &[("osc1_pos", 0.9), ("filter1_morph", 0.55), ("filter2_cutoff", 0.12)])
        .knob(1, "Move", 1.0, &[])
        .knob(2, "Talk", 0.0, &[("filter1_cutoff", 0.18), ("filter1_reso", 0.35)])
        .modern_one(&[("filter2_cutoff", 0.18)])
        .wheel(&[("filter1_cutoff", 0.2)])
        .fit(Fit { sub: 0.40, mid: -3.3, high: 9.5, volume: 0.9, width: 0.43 })
}

/// Another frame of the table every sixteenth: a machine that reads something out.
fn machine_talk() -> Patch {
    growl("Machine Talk")
        .osc(1, "talk_robot", &[("level", 0.95), ("unison", 2.0), ("detune", 0.05), ("spread", 0.8)])
        .filter(1, "Ladder 12", 2000.0, 0.15, &[("drive", 0.25)])
        .pick("wobble_lane", "Eighths")
        .steps("1/16", 0.08, &[0.0, 0.7, 0.25, 1.0, 0.45, 0.1, 0.85, 0.3, 0.6, 0.0, 1.0, 0.5, 0.2, 0.9, 0.35, 0.75])
        .band(1, "Tube", 0.4, "Mid")
        .scaled(Macro1, Steps, &[("osc1_pos", 1.0)])
        .scaled(Macro1, Wobble, &[("filter1_cutoff", 0.24)])
        .knob(1, "Move", 1.0, &[])
        .knob(2, "Talk", 0.0, &[("osc1_warp", 0.35), ("filter1_reso", 0.35)])
        .warp(1, "Formant", 0.0)
        .modern_one(&[("filter1_cutoff", 0.2)])
        .wheel(&[("filter1_reso", 0.4)])
        .fit(Fit { sub: 0.38, mid: -2.9, high: 5.2, volume: 0.8, width: 0.46 })
}

/// For high notes, F-4 to C-6: a ringing sweep down through the metal.
fn metal_screech() -> Patch {
    growl("Metal Screech")
        .osc(1, "metal_plate", &[("level", 0.95), ("unison", 3.0), ("detune", 0.06), ("spread", 0.7)])
        .warp(1, "Sync", 0.3)
        .filter(1, "Peak", 1800.0, 0.55, &[("mix", 0.85)])
        .filter(2, "Ladder 12", 3600.0, 0.1, &[("drive", 0.2)])
        .serial()
        .pick("wobble_lane", "Quarters")
        .band(1, "Soft clip", 0.35, "Mid")
        .scaled(Macro1, Wobble, &[("filter1_cutoff", 0.25), ("osc1_warp", 0.35), ("osc1_pos", 0.6)])
        .knob(1, "Move", 0.9, &[])
        .knob(2, "Talk", 0.0, &[("osc1_warp", 0.3), ("filter1_reso", 0.3)])
        .modern_one(&[("filter2_cutoff", 0.16)])
        .wheel(&[("osc1_warp", 0.4)])
        .fit(Fit { sub: 0.44, mid: -2.8, high: -3.0, volume: -2.4, width: 0.74 })
}

/// Every note falls two octaves in the first 60 ms.
fn laser_chop() -> Patch {
    growl("Laser Chop")
        .osc(1, "yah_tight", &[("level", 0.9), ("unison", 2.0), ("detune", 0.05), ("spread", 0.8)])
        .osc(2, "sine_saw", &[("level", 0.0)])
        .fm(1, "Phase", "Osc 2", 0.1)
        .filter(1, "Ladder 12", 1600.0, 0.15, &[("drive", 0.25)])
        .env(2, 0.5, 60.0, 0.0, 40.0)
        .pick("wobble_lane", "Quarters")
        .band(1, "Tube", 0.35, "Mid")
        .mods(&[(Env2, "osc1_pitch", 0.5), (Env2, "osc2_pitch", 0.5)])
        .scaled(Macro1, Wobble, &[("osc1_pos", 0.9), ("filter1_cutoff", 0.25)])
        .knob(1, "Move", 0.9, &[])
        .knob(2, "Talk", 0.0, &[("osc1_fm", 0.3), ("osc1_pos", 0.3)])
        .modern_one(&[("filter1_cutoff", 0.2)])
        .wheel(&[("osc1_fm", 0.35)])
        .fit(Fit { sub: 0.32, mid: -7.0, high: 3.4, volume: 4.6, width: 0.52 })
}

/// Hollow, dry and always the same: leaves all the room to the drums.
fn riddim_square() -> Patch {
    growl("Riddim Square")
        .osc(1, "square_hollow", &[("level", 0.95), ("unison", 2.0), ("detune", 0.06), ("spread", 0.8)])
        .filter(1, "Ladder 24", 900.0, 0.25, &[("drive", 0.3)])
        .pick("wobble_lane", "Triplets")
        .band(1, "Tube", 0.35, "Mid")
        .scaled(Macro1, Wobble, &[("osc1_pos", 0.65), ("filter1_cutoff", 0.32)])
        .knob(1, "Move", 1.0, &[])
        .knob(2, "Talk", 0.0, &[("osc1_pos", 0.35), ("filter1_reso", 0.3)])
        .modern_one(&[("filter1_cutoff", 0.2)])
        .wheel(&[("osc1_pos", 0.4)])
        .fit(Fit { sub: 0.36, mid: -3.9, high: 3.3, volume: 2.0, width: 0.63 })
}

/// The middle torn, the bottom and the top left alone.
fn tear_wide() -> Patch {
    growl("Tear Wide")
        .osc(1, "yoi_wide", &[("level", 0.9), ("unison", 3.0), ("detune", 0.1), ("spread", 0.9)])
        .osc(2, "square_hollow", &[("level", 0.45), ("unison", 2.0), ("detune", 0.08), ("spread", 0.8)])
        .filter(1, "Ladder 12", 2000.0, 0.15, &[("drive", 0.3)])
        .send("osc2", "Filter 1")
        .pick("wobble_lane", "Speeding up")
        .band(1, "Hard clip", 0.55, "Mid")
        .scaled(Macro1, Wobble, &[("osc1_pos", 0.8), ("osc2_pos", 0.7), ("filter1_cutoff", 0.22)])
        .knob(1, "Move", 1.0, &[])
        .knob(2, "Talk", 0.0, &[("osc1_pos", 0.4), ("filter1_reso", 0.4)])
        .modern_one(&[("filter1_cutoff", 0.2)])
        .wheel(&[("osc2_pos", 0.5)])
        .fit(Fit { sub: 0.34, mid: -4.6, high: -0.8, volume: 3.0, width: 0.48 })
}

/// A burst of thirty-seconds: one held note is a salvo.
fn gun() -> Patch {
    growl("Gun")
        .osc(1, "metal_plate", &[("level", 0.9), ("unison", 2.0), ("detune", 0.06), ("spread", 0.8)])
        .osc(2, "yah_tight", &[("level", 0.6)])
        .filter(1, "Ladder 12", 1000.0, 0.2, &[("drive", 0.3)])
        .send("osc2", "Filter 1")
        .pick("wobble_lane", "Machine")
        .with("wobble_smooth", 0.1)
        .band(1, "Tube", 0.45, "Mid")
        .scaled(Macro1, Wobble, &[("filter1_cutoff", 0.35), ("osc1_pos", 0.4), ("osc2_pos", 0.7)])
        .knob(1, "Move", 0.9, &[])
        .knob(2, "Talk", 0.0, &[("osc1_pos", 0.5), ("filter1_reso", 0.35)])
        .modern_one(&[("filter1_cutoff", 0.2)])
        .wheel(&[("osc1_pos", 0.4)])
        .fit(Fit { sub: 0.33, mid: -7.1, high: 3.5, volume: 3.9, width: 0.46 })
}

/// The wobble everybody knows, round and without teeth.
fn half_time_sub() -> Patch {
    growl("Half-Time Growl")
        .osc(1, "saw_square", &[("level", 0.85), ("unison", 3.0), ("detune", 0.09), ("spread", 0.7)])
        .filter(1, "Ladder 24", 320.0, 0.25, &[("drive", 0.2)])
        .pick("wobble_lane", "Quarters")
        .band(1, "Tube", 0.25, "Low mid")
        .scaled(Macro1, Wobble, &[("filter1_cutoff", 0.38)])
        .knob(1, "Move", 1.0, &[])
        .knob(2, "Talk", 0.0, &[("filter1_reso", 0.45), ("osc1_pos", 0.7)])
        .modern_one(&[("filter1_cutoff", 0.25)])
        .wheel(&[("filter1_cutoff", 0.3)])
        .fit(Fit { sub: 0.33, mid: 0.8, high: 0.0, volume: 4.8, width: 0.75 })
}
