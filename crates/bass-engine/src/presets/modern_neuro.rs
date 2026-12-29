//! Neuro Clean: the basses of modern drum'n'bass. A still, clean sub below, one moving middle
//! above it, and hardly anything between the partials.

use super::modern::{new, Fit};
use crate::patch::{Curve, Patch, Source::*};

pub fn all() -> Vec<Patch> {
    vec![
        pressure_reese(), zap_reese(), split_jaw(), clean_growl(), hollow_drill(), steel_stab(), low_slide(), wide_air_reese(),
    ]
}

fn neuro(name: &str) -> Patch {
    new(name, "Neuro Clean")
}

/// Three still saws under a row of gaps that takes two bars to go up and down.
fn pressure_reese() -> Patch {
    neuro("Pressure Reese")
        .osc(1, "reese_still", &[("level", 0.9), ("unison", 3.0), ("detune", 0.08), ("spread", 0.7)])
        .filter(1, "Notch row", 400.0, 0.35, &[("morph", 0.5)])
        .filter(2, "Ladder 12", 3600.0, 0.1, &[("drive", 0.2)])
        .serial()
        .pick("wobble_lane", "Two Halves")
        .song_lfo(1, "2 bars", Curve::sine())
        .song_lfo(2, "1/1", Curve::saw_up())
        .band(1, "Tube", 0.4, "Low mid")
        .band(2, "Soft clip", 0.35, "Mid")
        .mods(&[(Lfo2, "osc1_pos", 1.0)])
        .scaled(Macro1, Lfo1, &[("filter1_cutoff", 0.3)])
        .scaled(Macro1, Wobble, &[("filter2_cutoff", 0.16)])
        .knob(1, "Move", 0.9, &[])
        .knob(2, "Talk", 0.0, &[("filter1_reso", 0.5), ("filter1_morph", -0.3)])
        .modern(&[("filter2_cutoff", 0.2)])
        .wheel(&[("filter1_cutoff", 0.25)])
        .fit(Fit { sub: 0.40, mid: 1.6, high: 4.4, volume: 0.0, width: 0.65 })
}

/// A row of allpasses instead of a filter: every pulse of the saw becomes a chirp, longer and
/// shorter with the lane.
fn zap_reese() -> Patch {
    neuro("Zap Reese")
        .osc(1, "reese_still", &[("level", 0.9), ("unison", 3.0), ("detune", 0.07), ("spread", 0.6)])
        .filter(1, "Zap", 180.0, 0.25, &[("morph", 0.6)])
        .filter(2, "Ladder 12", 1500.0, 0.15, &[("drive", 0.25)])
        .serial()
        .pick("wobble_lane", "Dotted")
        .song_lfo(1, "1/1", Curve::saw_up())
        .band(1, "Tube", 0.35, "Low mid")
        .band(2, "Soft clip", 0.3, "Mid")
        .mods(&[(Lfo1, "osc1_pos", 1.0)])
        .scaled(Macro1, Wobble, &[("filter1_cutoff", 0.3), ("filter2_cutoff", 0.24)])
        .knob(1, "Move", 0.9, &[])
        .knob(2, "Talk", 0.0, &[("filter1_reso", 0.45), ("filter1_morph", 0.4)])
        .modern(&[("filter2_cutoff", 0.22)])
        .wheel(&[("filter1_cutoff", 0.3)])
        .fit(Fit { sub: 0.40, mid: -0.5, high: 5.0, volume: 0.8, width: 0.84 })
}

/// Metal between the teeth of a mouth; only the middle band breaks up.
fn split_jaw() -> Patch {
    neuro("Split Jaw")
        .osc(1, "metal_plate", &[("level", 0.85), ("unison", 2.0), ("detune", 0.06), ("spread", 0.7)])
        .osc(2, "sine_saw", &[("level", 0.0), ("octave", 1.0)])
        .fm(1, "Phase", "Osc 2", 0.15)
        .filter(1, "Vowel", 620.0, 0.4, &[("mix", 0.75), ("drive", 0.15)])
        .filter(2, "Ladder 12", 3200.0, 0.1, &[("drive", 0.15)])
        .serial()
        .pick("wobble_lane", "Call")
        .band(1, "Diode", 0.45, "Mid")
        .scaled(Macro1, Wobble, &[("filter1_morph", 0.6), ("osc1_pos", 0.7), ("filter2_cutoff", 0.12)])
        .knob(1, "Move", 1.0, &[])
        .knob(2, "Talk", 0.0, &[("filter1_cutoff", 0.16), ("osc1_fm", 0.25)])
        .modern_one(&[("filter2_cutoff", 0.25), ("eq_high", 0.15)])
        .wheel(&[("osc1_fm", 0.25)])
        .fit(Fit { sub: 0.35, mid: -7.1, high: 3.0, volume: 3.7, width: 0.54 })
}

/// The plain one: a wide "yoi" and a warm filter.
fn clean_growl() -> Patch {
    neuro("Clean Growl")
        .osc(1, "yoi_wide", &[("level", 0.9), ("unison", 3.0), ("detune", 0.06), ("spread", 1.0)])
        .filter(1, "Ladder 12", 1900.0, 0.15, &[("drive", 0.25)])
        .pick("wobble_lane", "Two Halves")
        .band(1, "Soft clip", 0.3, "Mid")
        .scaled(Macro1, Wobble, &[("osc1_pos", 0.85), ("filter1_cutoff", 0.22)])
        .knob(1, "Move", 1.0, &[])
        .knob(2, "Talk", 0.0, &[("osc1_pos", 0.35), ("filter1_reso", 0.35)])
        .modern_one(&[("filter1_cutoff", 0.25)])
        .wheel(&[("osc1_pos", 0.4)])
        .fit(Fit { sub: 0.34, mid: -5.0, high: 2.8, volume: 4.8, width: 0.36 })
}

/// A hollow square whose gap drills through it in fast steps.
fn hollow_drill() -> Patch {
    neuro("Hollow Drill")
        .osc(1, "square_hollow", &[("level", 0.9), ("unison", 2.0), ("detune", 0.08), ("spread", 0.7)])
        .filter(1, "High 24", 180.0, 0.1, &[])
        .filter(2, "Ladder 12", 2400.0, 0.2, &[("drive", 0.2)])
        .serial()
        .pick("wobble_lane", "Sixteenth burst")
        .band(1, "Tube", 0.35, "Mid")
        .scaled(Macro1, Wobble, &[("osc1_pos", 0.8), ("filter2_cutoff", 0.14)])
        .knob(1, "Move", 0.95, &[])
        .knob(2, "Talk", 0.0, &[("filter1_cutoff", 0.16), ("osc1_pos", 0.3)])
        .modern_one(&[("filter2_cutoff", 0.2)])
        .wheel(&[("osc1_pos", 0.4)])
        .fit(Fit { sub: 0.39, mid: -2.6, high: 4.2, volume: 0.1, width: 0.81 })
}

/// A short hit of metal, rung by a comb on the note and smeared by a zap.
fn steel_stab() -> Patch {
    neuro("Steel Stab")
        .osc(1, "metal_plate", &[("level", 0.9), ("unison", 2.0), ("detune", 0.05), ("spread", 0.7)])
        .filter(1, "Comb +", 65.4, 0.45, &[("key", 1.0), ("morph", 0.45), ("mix", 0.35)])
        .filter(2, "Zap", 320.0, 0.25, &[("morph", 0.35)])
        .osc(2, "metal_plate", &[("level", 0.6), ("octave", 2.0), ("pos", 0.3)])
        .send("osc2", "Filter 2")
        .serial()
        .env(1, 1.5, 170.0, 0.0, 60.0)
        .env(2, 0.5, 110.0, 0.0, 60.0)
        .pick("wobble_lane", "Open")
        .band(1, "Tube", 0.6, "Mid")
        .band(2, "Soft clip", 0.7, "All")
        .with("squash_depth", 0.75)
        .mods(&[(Env2, "osc1_pos", 0.5)])
        .scaled(Macro1, Env2, &[("filter2_cutoff", 0.3)])
        .knob(1, "Move", 0.8, &[])
        .knob(2, "Talk", 0.0, &[("osc1_pos", 0.4), ("filter1_reso", 0.35)])
        .modern(&[("eq_high", 0.2)])
        .wheel(&[("filter2_cutoff", 0.3)])
        .fit(Fit { sub: 0.93, mid: 0.6, high: 5.2, volume: -0.7, width: 0.50 })
}

/// For lines that slide: the sub and one dark saw.
fn low_slide() -> Patch {
    neuro("Low Slide")
        .osc(1, "saw_square", &[("level", 0.8), ("unison", 2.0), ("detune", 0.08), ("spread", 0.6)])
        .filter(1, "Clean low 24", 350.0, 0.15, &[("key", 0.5)])
        .legato(60.0)
        .pick("wobble_lane", "Long Yoi")
        .band(1, "Tube", 0.35, "Low mid")
        .scaled(Macro1, Wobble, &[("filter1_cutoff", 0.22)])
        .knob(1, "Move", 0.7, &[])
        .knob(2, "Talk", 0.0, &[("filter1_reso", 0.5), ("osc1_pos", 0.6)])
        .modern_one(&[("filter1_cutoff", 0.3)])
        .wheel(&[("filter1_cutoff", 0.3)])
        .fit(Fit { sub: 0.39, mid: 3.3, high: 0.0, volume: 2.5, width: 0.84 })
}

/// The air over another bass: nothing under 400 Hz but its own sub.
fn wide_air_reese() -> Patch {
    neuro("Wide Air Reese")
        .osc(1, "reese_still", &[("level", 0.9), ("unison", 7.0), ("detune", 0.16), ("spread", 0.9)])
        .filter(1, "High 24", 400.0, 0.05, &[])
        .filter(2, "Notch row", 1100.0, 0.25, &[("morph", 0.35)])
        .fx_filter("Clean low 12", 8000.0, 0.0, &[])
        .serial()
        .pick("wobble_lane", "Two Halves")
        .song_lfo(1, "1/1", Curve::saw_up())
        .band(1, "Soft clip", 0.3, "Mid")
        .mods(&[(Lfo1, "osc1_pos", 1.0)])
        .scaled(Macro1, Wobble, &[("filter2_cutoff", 0.25)])
        .knob(1, "Move", 0.8, &[])
        .knob(2, "Talk", 0.0, &[("filter2_reso", 0.5), ("filter2_morph", 0.4)])
        .modern_one(&[("eq_high", 0.25)])
        .wheel(&[("filter2_cutoff", 0.3)])
        .fit(Fit { sub: 0.31, mid: -6.0, high: -0.6, volume: 6.1, width: 0.56 })
}
