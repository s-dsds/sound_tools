//! Melodic Clean: chords, plucks and leads that stand over the basses without fighting them.

use super::modern::{new, Fit};
use super::shape;
use crate::patch::{Curve, Patch, Source::*};

pub fn all() -> Vec<Patch> {
    vec![big_saw_chord(), saw_pluck(), glass_pluck(), vowel_chop(), soft_lead(), noise_air()]
}

fn melodic(name: &str) -> Patch {
    new(name, "Melodic Clean").with("sub_on", 0.0).with("squash_on", 0.0).with("squash_catch", 0.0).with("master_sub_only", 0.0)
}

fn poly(name: &str) -> Patch {
    melodic(name).pick("voice_mode", "Poly")
}

/// Eighteen saws a note, and nothing where the bass is.
fn big_saw_chord() -> Patch {
    poly("Big Saw Chord")
        .osc(1, "saw_square", &[("level", 0.7), ("octave", 1.0), ("unison", 9.0), ("detune", 0.28), ("spread", 0.9)])
        .osc(2, "saw_square", &[("level", 0.6), ("octave", 2.0), ("unison", 9.0), ("detune", 0.28), ("spread", 0.9)])
        .filter(1, "Ladder 12", 5200.0, 0.0, &[("drive", 0.1), ("key", 0.3)])
        .send("osc2", "Filter 1")
        .filter(2, "High 12", 180.0, 0.0, &[])
        .serial()
        .env(1, 2.0, 400.0, 0.85, 220.0)
        .env(2, 1.0, 900.0, 0.3, 300.0)
        .unit("reverb", &[("size", 0.5), ("decay", 1.8), ("mix", 0.16), ("lowcut", 400.0), ("duck", 0.4)])
        .scaled(Macro1, Env2, &[("filter1_cutoff", 0.16)])
        .knob(1, "Move", 0.8, &[])
        .knob(2, "Talk", 0.0, &[("osc1_pos", 0.7), ("osc2_pos", 0.7)])
        .band(1, "Soft clip", 0.1, "Mid")
        .modern_one(&[("filter1_cutoff", 0.2)])
        .wheel(&[("filter1_cutoff", -0.35)])
        .fit(Fit { sub: 0.00, mid: 0.0, high: 0.0, volume: -3.5, width: 0.50 })
}

/// The same saws, plucked.
fn saw_pluck() -> Patch {
    poly("Saw Pluck Clean")
        .osc(1, "saw_square", &[("level", 0.85), ("octave", 1.0), ("unison", 7.0), ("detune", 0.2), ("spread", 0.8)])
        .osc(2, "saw_square", &[("level", 0.4), ("octave", 2.0), ("unison", 5.0), ("detune", 0.2), ("spread", 0.8)])
        .filter(1, "Ladder 12", 900.0, 0.12, &[("drive", 0.1), ("key", 0.6)])
        .send("osc2", "Filter 1")
        .filter(2, "High 12", 150.0, 0.0, &[])
        .serial()
        .env(1, 0.5, 420.0, 0.15, 180.0)
        .env(2, 0.5, 180.0, 0.0, 160.0)
        .unit("reverb", &[("size", 0.45), ("decay", 1.4), ("mix", 0.14), ("lowcut", 400.0)])
        .mods(&[(Velocity, "filter1_cutoff", 0.08)])
        .scaled(Macro1, Env2, &[("filter1_cutoff", 0.5)])
        .knob(1, "Move", 1.0, &[])
        .knob(2, "Talk", 0.0, &[("filter1_reso", 0.55)])
        .band(1, "Soft clip", 0.5, "All")
        .modern_one(&[("filter1_cutoff", 0.25), ("env2_decay", 0.12)])
        .wheel(&[("filter1_cutoff", 0.3)])
        .fit(Fit { sub: 0.00, mid: 0.0, high: 0.0, volume: 3.8, width: 0.50 })
}

/// Two sines, one ringing the other an octave above.
fn glass_pluck() -> Patch {
    poly("Glass Pluck")
        .osc(1, "sine_saw", &[("level", 0.95), ("octave", 2.0), ("unison", 2.0), ("detune", 0.06), ("spread", 0.8)])
        .osc(2, "sine_saw", &[("level", 0.0), ("octave", 3.0)])
        .fm(1, "Phase", "Osc 2", 0.08)
        .filter(1, "Clean low 12", 6500.0, 0.0, &[])
        .env(1, 0.5, 700.0, 0.12, 350.0)
        .env(2, 0.5, 260.0, 0.0, 250.0)
        .unit("reverb", &[("size", 0.5), ("decay", 2.0), ("mix", 0.18), ("lowcut", 400.0)])
        .mods(&[(Velocity, "osc1_fm", 0.08)])
        .scaled(Macro1, Env2, &[("osc1_fm", 0.25)])
        .knob(1, "Move", 1.0, &[])
        .knob(2, "Talk", 0.0, &[("osc1_fm", 0.2)])
        .band(1, "Tube", 0.05, "All")
        .modern_one(&[("osc1_pos", 0.45)])
        .wheel(&[("osc1_fm", 0.25)])
        .fit(Fit { sub: 0.00, mid: 0.0, high: 0.0, volume: -5.3, width: 0.50 })
}

/// Opens from "ah" to "oh" while it is held: short notes say one thing, long ones another.
fn vowel_chop() -> Patch {
    poly("Vowel Chop")
        .osc(1, "ah_oh", &[("level", 0.9), ("octave", 1.0), ("unison", 5.0), ("detune", 0.14), ("spread", 0.8)])
        .filter(1, "Vowel", 800.0, 0.3, &[("mix", 0.45)])
        .filter(2, "High 12", 170.0, 0.0, &[])
        .serial()
        .fx_filter("Clean low 24", 6500.0, 0.0, &[])
        .env(1, 3.0, 300.0, 0.8, 90.0)
        .note_lfo(1, "1/2", shape(&[(0.0, 0.0, 0.2), (0.6, 1.0, 0.0), (1.0, 1.0, 0.0)]))
        .pick("lfo1_mode", "One shot")
        .unit("reverb", &[("size", 0.4), ("decay", 1.2), ("mix", 0.12), ("lowcut", 400.0)])
        .scaled(Macro1, Lfo1, &[("osc1_pos", 1.0), ("filter1_morph", 0.7)])
        .knob(1, "Move", 1.0, &[])
        .knob(2, "Talk", 0.0, &[("filter1_cutoff", 0.2), ("filter1_reso", 0.4)])
        .band(1, "Soft clip", 0.15, "Mid")
        .modern_one(&[("eq_high", 0.3), ("filter1_mix", -0.3)])
        .wheel(&[("filter1_morph", 0.4)])
        .fit(Fit { sub: 0.00, mid: 0.0, high: 0.0, volume: -0.1, width: 0.50 })
}

/// Hardly more than a sine, for tunes that glide.
fn soft_lead() -> Patch {
    melodic("Soft Sine Lead")
        .osc(1, "sine_saw", &[("level", 0.95), ("octave", 2.0), ("pos", 0.12), ("unison", 2.0), ("detune", 0.05), ("spread", 0.8)])
        .legato(60.0)
        .env(1, 6.0, 300.0, 0.9, 140.0)
        .free_lfo(1, 5.2, Curve::sine())
        .filter(1, "Clean low 12", 5000.0, 0.0, &[])
        .unit("reverb", &[("size", 0.45), ("decay", 1.6), ("mix", 0.14), ("lowcut", 400.0)])
        .scaled(Macro1, Lfo1, &[("osc1_pos", 0.12), ("master_volume", 0.03)])
        .knob(1, "Move", 0.6, &[])
        .knob(2, "Talk", 0.0, &[("osc1_warp", 0.4)])
        .warp(1, "Bend +/-", 0.0)
        .band(1, "Tube", 0.15, "All")
        .modern_one(&[("osc1_pos", 0.4)])
        .wheel(&[("osc1_pos", 0.3)])
        .fit(Fit { sub: 0.00, mid: 0.0, high: 0.0, volume: -7.3, width: 0.50 })
}

/// Breath with a chord in it: the one sound here that wants its noise.
fn noise_air() -> Patch {
    poly("Noise Air Pad")
        .osc(1, "choir", &[("level", 0.8), ("octave", 1.0), ("unison", 7.0), ("detune", 0.2), ("spread", 1.0)])
        .noise("Pink", "Filter 2", &[("level", 0.3)])
        .filter(1, "Clean low 12", 2600.0, 0.0, &[])
        .filter(2, "Band 12", 5200.0, 0.1, &[])
        .env(1, 260.0, 600.0, 0.85, 900.0)
        .free_lfo(1, 0.21, Curve::sine())
        .unit("reverb", &[("size", 0.75), ("decay", 4.0), ("mix", 0.3), ("lowcut", 400.0)])
        .scaled(Macro1, Lfo1, &[("osc1_pos", 0.7), ("filter2_cutoff", 0.14)])
        .knob(1, "Move", 0.8, &[])
        .knob(2, "Talk", 0.0, &[("osc1_pos", 0.4), ("filter1_reso", 0.4)])
        .band(1, "Soft clip", 0.1, "Mid")
        .modern_one(&[("filter1_cutoff", 0.25), ("noise_level", 0.35)])
        .wheel(&[("noise_level", 0.4)])
        .fit(Fit { sub: 0.00, mid: 0.0, high: 0.0, volume: 1.2, width: 0.50 })
}
