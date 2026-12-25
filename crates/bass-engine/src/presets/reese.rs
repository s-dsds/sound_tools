//! Reeses: detuned waves beating against each other, each with its own way of moving.

use super::base;
use crate::patch::{Curve, Patch, Source::*};

pub fn all() -> Vec<Patch> {
    vec![
        reese(), tech_step(), dark_water(), wide_static(), hollow_moon(), notch_runner(), barber_reese(), octave_storm(),
        rust_reese(), pipe_dream(),
    ]
}

fn new(name: &str) -> Patch {
    base(name, "Reese").legato(40.0)
}

/// The plain truth: two pairs of saws, a ladder, some warmth.
fn reese() -> Patch {
    new("Reese")
        .osc(1, "saw_square", &[("level", 0.8), ("unison", 3.0), ("detune", 0.3), ("spread", 0.9), ("phase_rand", 1.0)])
        .osc(2, "saw_square", &[("level", 0.7), ("unison", 2.0), ("detune", 0.24), ("pitch", 0.12), ("spread", 0.9), ("phase_rand", 1.0)])
        .filter(1, "Ladder 24", 620.0, 0.18, &[("drive", 0.25)])
        .dist(1, "Tube", 0.4, &[])
        .unit("hyper", &[("mix", 0.25)])
        .song_lfo(1, "2 bars", Curve::sine())
        .mods(&[(Velocity, "filter1_cutoff", 0.06)])
        .scaled(Macro2, Lfo1, &[("filter1_cutoff", 0.45)])
        .knob(1, "Open", 0.0, &[("filter1_cutoff", 0.42)])
        .knob(2, "Move", 0.6, &[("lfo1_rate", 0.2)])
        .knob(3, "Dirt", 0.0, &[("dist1_drive", 0.6)])
        .knob(4, "Detune", 0.0, &[("osc1_detune", 0.4), ("osc2_detune", 0.35)])
        .knob(5, "Width", 0.4, &[("master_width", 0.35), ("hyper_mix", 0.3)])
        .wheel(&[("filter1_cutoff", 0.35)])
        .thin(2)
        .level(-3.1)
}

/// 1997, a cold warehouse: overdriven before the filter and after it.
fn tech_step() -> Patch {
    new("Tech Step")
        .osc(1, "saw_square", &[("level", 0.85), ("unison", 2.0), ("detune", 0.42), ("spread", 0.6), ("phase_rand", 1.0)])
        .osc(2, "saw_square", &[("level", 0.6), ("octave", 1.0), ("pos", 1.0), ("pitch", -0.15), ("phase_rand", 1.0)])
                .filter(1, "Ladder 24", 900.0, 0.38, &[("drive", 0.5), ("morph", 0.4)])
        .fx_filter("Peak", 380.0, 0.55, &[("drive", 0.3)])
        .dist(1, "Hard clip", 0.5, &[("tone", -0.2)])
        .song_lfo(1, "2 bars", Curve::triangle())
        .song_lfo(2, "1/2.", Curve::sine())
        .env(2, 1.0, 160.0, 0.0, 60.0)
        .unit("reverb", &[("size", 0.35), ("decay", 0.8), ("damp", 0.5), ("mix", 0.12)])
        .mods(&[(Env2, "filter1_cutoff", 0.1), (Velocity, "filter1_cutoff", 0.06)])
        .scaled(Macro2, Lfo1, &[("fxfilter_cutoff", 0.4)])
        .scaled(Macro2, Lfo2, &[("filter1_cutoff", 0.18)])
        .knob(1, "Open", 0.0, &[("filter1_cutoff", 0.38)])
        .knob(2, "Move", 0.75, &[])
        .knob(3, "Dirt", 0.0, &[("dist1_drive", 0.5), ("dist1_tone", 0.2)])
        .knob(4, "Detune", 0.0, &[("osc1_detune", 0.5)])
        .knob(5, "Space", 0.1, &[("reverb_mix", 0.6), ("reverb_decay", 0.2)])
        .wheel(&[("filter1_cutoff", 0.35)])
        .thin(2)
        .level(-5.8)
}

/// Thick and lightless; the movement is in the water, not on it.
fn dark_water() -> Patch {
    new("Dark Water")
        .with("sub_level", 0.76)
        .osc(1, "reese_dark", &[("level", 0.9), ("unison", 3.0), ("detune", 0.14), ("spread", 1.0)])
        .osc(2, "reese_octave", &[("level", 0.4), ("octave", 1.0), ("pan", 0.3), ("unison", 2.0), ("detune", 0.1)])
        .filter(1, "Clean low 24", 520.0, 0.3, &[("drive", 0.3)])
        .filter(2, "Phaser", 380.0, 0.45, &[("morph", 0.3), ("mix", 0.7)])
        .serial()
        .song_lfo(1, "1/1", Curve::saw_up())
        .song_lfo(2, "4 bars", Curve::sine())
        .song_lfo(3, "1/1T", Curve::sine())
        .dist(1, "Tube", 0.45, &[("tone", -0.25)])
        .unit("reverb", &[("size", 0.75), ("decay", 2.8), ("damp", 0.75), ("duck", 0.4), ("mix", 0.18)])
        .mods(&[(Lfo1, "osc1_pos", 1.0), (Lfo1, "osc2_pos", 1.0), (Velocity, "filter1_cutoff", 0.05)])
        .scaled(Macro2, Lfo2, &[("filter1_cutoff", 0.2)])
        .scaled(Macro2, Lfo3, &[("filter2_cutoff", 0.35)])
        .knob(1, "Open", 0.0, &[("filter1_cutoff", 0.42), ("dist1_tone", 0.2)])
        .knob(2, "Current", 0.7, &[])
        .knob(3, "Dirt", 0.0, &[("dist1_drive", 0.5)])
        .knob(4, "Space", 0.2, &[("reverb_mix", 0.6)])
        .wheel(&[("filter1_cutoff", 0.35)])
        .level(-7.7)
}

/// Eighteen saws across the whole room.
fn wide_static() -> Patch {
    new("Wide Static")
        .osc(1, "saw_square", &[("level", 0.85), ("unison", 9.0), ("detune", 0.4), ("spread", 1.0), ("phase_rand", 1.0)])
        .osc(2, "saw_octaves", &[("level", 0.6), ("pos", 0.35), ("unison", 9.0), ("detune", 0.28), ("spread", 1.0), ("phase_rand", 1.0)])
        .filter(1, "Ladder 12", 2600.0, 0.2, &[("drive", 0.2)])
        .dist(1, "Soft clip", 0.35, &[])
        .unit("hyper", &[("rate", 0.9), ("detune", 0.5), ("size", 0.5), ("mix", 0.4)])
        .with("master_width", 0.62)
        .song_lfo(1, "2 bars", Curve::sine())
        .mods(&[(Velocity, "filter1_cutoff", 0.06)])
        .scaled(Macro2, Lfo1, &[("filter1_cutoff", -0.55), ("osc2_pos", 0.6)])
        .knob(1, "Open", 0.3, &[("filter1_cutoff", 0.35)])
        .knob(2, "Move", 0.8, &[])
        .knob(3, "Dirt", 0.0, &[("dist1_drive", 0.6)])
        .knob(4, "Detune", 0.0, &[("osc1_detune", 0.5), ("osc2_detune", 0.5)])
        .knob(5, "Width", 0.5, &[("master_width", 0.3), ("hyper_mix", 0.3)])
        .wheel(&[("filter1_cutoff", -0.35)])
        .thin(2)
        .level(-4.3)
}

/// Only odd harmonics, pulse widths leaning on each other: a reese blown through a bottle.
fn hollow_moon() -> Patch {
    new("Hollow Moon")
        .osc(1, "pwm", &[("level", 0.85), ("unison", 3.0), ("detune", 0.2), ("spread", 0.9), ("phase_rand", 1.0)])
        .osc(2, "reese_hollow", &[("level", 0.75), ("octave", 1.0), ("unison", 2.0), ("detune", 0.18), ("spread", 1.0)])
        .filter(1, "Band 12", 600.0, 0.32, &[("drive", 0.3)])
        .filter(2, "Ladder 24", 1700.0, 0.1, &[])
        .send("osc2", "Both")
        .song_lfo(1, "1/1", Curve::sine())
        .song_lfo(2, "1/1T", Curve::saw_up())
        .song_lfo(3, "2 bars", Curve::triangle())
        .phaser("Phaser", &[("rate", 0.11), ("depth", 0.5), ("center", 1100.0), ("feedback", -0.5), ("mix", 0.4)])
        .dist(1, "Tube", 0.35, &[])
        .mods(&[(Lfo1, "osc1_pos", 0.75), (Lfo2, "osc2_pos", 1.0), (Velocity, "filter1_cutoff", 0.06)])
        .scaled(Macro2, Lfo3, &[("filter1_cutoff", 0.42)])
        .knob(1, "Open", 0.0, &[("filter1_cutoff", 0.3), ("filter2_cutoff", 0.3)])
        .knob(2, "Move", 0.7, &[("lfo3_rate", 0.12)])
        .knob(3, "Dirt", 0.0, &[("dist1_drive", 0.6)])
        .knob(4, "Hollow", 0.4, &[("phaser_mix", 0.5), ("phaser_feedback", -0.2), ("filter1_reso", 0.35)])
        .wheel(&[("filter1_cutoff", 0.35)])
        .level(-3.9)
}

/// Two notches chase each other through a wall of saws.
fn notch_runner() -> Patch {
    new("Notch Runner")
        .osc(1, "reese", &[("level", 0.9), ("unison", 4.0), ("detune", 0.22), ("spread", 0.9)])
        .osc(2, "saw_square", &[("level", 0.5), ("octave", 1.0), ("unison", 3.0), ("detune", 0.3), ("phase_rand", 1.0)])
        .filter(1, "Notch", 300.0, 0.12, &[])
        .filter(2, "Notch", 900.0, 0.12, &[])
        .serial()
        .song_lfo(1, "1/1", Curve::saw_up())
        .song_lfo(2, "1/1", Curve::sine())
        .song_lfo(3, "1/2.", Curve::triangle())
        .dist(1, "Tube", 0.45, &[])
        .fx_filter("Notch", 2400.0, 0.15, &[])
        .unit("squash", &[("depth", 0.35)])
        .mods(&[(Lfo1, "osc1_pos", 1.0)])
        .scaled(Macro1, Lfo2, &[("filter1_cutoff", 0.45), ("fxfilter_cutoff", -0.3)])
        .scaled(Macro1, Lfo3, &[("filter2_cutoff", 0.38)])
        .knob(1, "Run", 0.8, &[])
        .knob(2, "Speed", 0.0, &[("lfo2_rate", 0.3), ("lfo3_rate", 0.3)])
        .knob(3, "Dirt", 0.0, &[("dist1_drive", 0.5), ("squash_depth", 0.4)])
        .knob(4, "Detune", 0.0, &[("osc1_detune", 0.5), ("osc2_detune", 0.4)])
        .wheel(&[("filter1_cutoff", 0.25), ("filter2_cutoff", 0.25), ("fxfilter_cutoff", 0.15)])
        .level(-5.4)
}

/// Rises and rises and never arrives.
fn barber_reese() -> Patch {
    new("Endless Stairs")
        .osc(1, "saw_square", &[("level", 0.85), ("unison", 4.0), ("detune", 0.24), ("spread", 0.8), ("phase_rand", 1.0)])
        .osc(2, "reese_grit", &[("level", 0.5), ("unison", 2.0), ("detune", 0.15)])
        .filter(1, "Ladder 12", 2600.0, 0.15, &[("drive", 0.3)])
        .song_lfo(1, "1/1", Curve::saw_up())
        .song_lfo(2, "4 bars", Curve::sine())
        .dist(1, "Tube", 0.4, &[])
        .phaser("Barber pole", &[("rate", 0.35), ("depth", 0.9), ("center", 900.0), ("feedback", 0.75), ("mix", 0.85)])
        .unit("squash", &[("depth", 0.4)])
        .mods(&[(Lfo1, "osc2_pos", 1.0), (Lfo2, "filter1_cutoff", -0.15), (Velocity, "filter1_cutoff", 0.05)])
        .knob(1, "Climb", 0.5, &[("phaser_feedback", 0.1), ("phaser_mix", 0.3)])
        .knob(2, "Speed", 0.0, &[("phaser_rate", 0.45)])
        .knob(3, "Dirt", 0.0, &[("dist1_drive", 0.55)])
        .knob(4, "Dark", 0.0, &[("filter1_cutoff", -0.4)])
        .knob(5, "Width", 0.3, &[("master_width", 0.4), ("osc1_detune", 0.2)])
        .wheel(&[("phaser_rate", 0.3), ("filter1_cutoff", 0.15)])
        .thin(2)
        .level(-6.6)
}

/// Three octaves of saws in bad weather.
fn octave_storm() -> Patch {
    new("Octave Storm")
        .osc(1, "reese_octave", &[("level", 0.85), ("unison", 3.0), ("detune", 0.2), ("spread", 0.9)])
        .osc(2, "saw_octaves", &[("level", 0.6), ("unison", 5.0), ("detune", 0.3), ("spread", 1.0), ("phase_rand", 1.0)])
        .noise("Pink", "Filter 1", &[("level", 0.3)])
        .filter(1, "Ladder 24", 700.0, 0.35, &[("drive", 0.45), ("morph", 0.4)])
        .song_lfo(1, "1/2.", Curve::saw_up())
        .song_lfo(2, "1/1", Curve::saw_down())
        .song_lfo(3, "2 bars", Curve::sine())
        .dist(1, "Foldback", 0.22, &[("mix", 0.6)])
        .unit("reverb", &[("size", 0.6), ("decay", 1.6), ("mix", 0.14)])
        .with("chaos_rate", 3.0)
        .mods(&[(Lfo1, "osc1_pos", 1.0), (Lfo3, "osc2_pos", 0.9), (Chaos, "filter1_cutoff", 0.05), (Velocity, "filter1_cutoff", 0.05)])
        .scaled(Macro2, Lfo2, &[("filter1_cutoff", 0.36)])
        .knob(1, "Open", 0.0, &[("filter1_cutoff", 0.35)])
        .knob(2, "Gusts", 0.7, &[("noise_level", 0.25)])
        .knob(3, "Dirt", 0.0, &[("dist1_drive", 0.45), ("dist1_mix", 0.4)])
        .knob(4, "Speed", 0.0, &[("lfo2_rate", 0.35)])
        .knob(5, "Space", 0.1, &[("reverb_mix", 0.55), ("reverb_decay", 0.2)])
        .wheel(&[("filter1_cutoff", 0.35)])
        .thin(2)
        .level(-5.2)
}

/// Corroded: half of the bits have fallen off.
fn rust_reese() -> Patch {
    new("Rust Reese")
        .osc(1, "reese", &[("level", 0.9), ("unison", 3.0), ("detune", 0.18), ("spread", 0.9)])
        .osc(2, "crush", &[("level", 0.5), ("pos", 0.35), ("unison", 2.0), ("detune", 0.2)])
        .filter(1, "Ladder 12", 330.0, 0.5, &[("drive", 0.4)])
        .song_lfo(1, "1/1T", Curve::saw_up())
        .song_lfo(2, "1/1", Curve::triangle())
        .steps("1/16", 0.25, &[0.2, 0.2, 0.8, 0.2, 0.5, 0.2, 1.0, 0.4, 0.2, 0.7, 0.2, 0.2, 0.9, 0.3, 0.6, 0.2])
        .dist(1, "Diode", 0.35, &[])
        .dist(2, "Downsample", 0.3, &[("mix", 0.45)])
        .unit("squash", &[("depth", 0.25)])
        .mods(&[(Lfo1, "osc1_pos", 1.0), (Lfo2, "osc2_pos", 0.55), (Velocity, "filter1_cutoff", 0.06)])
        .scaled(Macro2, Steps, &[("dist2_drive", 0.3), ("filter1_cutoff", 0.42)])
        .scaled(Macro2, Lfo2, &[("filter1_cutoff", 0.22)])
        .knob(1, "Open", 0.0, &[("filter1_cutoff", 0.35)])
        .knob(2, "Move", 0.85, &[])
        .knob(3, "Rust", 0.3, &[("dist2_mix", 0.6), ("dist2_drive", 0.3)])
        .knob(4, "Dirt", 0.0, &[("dist1_drive", 0.45)])
        .wheel(&[("filter1_cutoff", 0.35)])
        .thin(2)
        .level(-3.5)
}

/// A reese in a tuned pipe: the comb sings along, sliding between the harmonics.
fn pipe_dream() -> Patch {
    new("Pipe Dream")
        .osc(1, "reese", &[("level", 0.9), ("unison", 3.0), ("detune", 0.2), ("spread", 0.8)])
        .osc(2, "saw_square", &[("level", 0.6), ("pitch", 0.1), ("unison", 2.0), ("detune", 0.2), ("phase_rand", 1.0)])
        .filter(1, "Comb +", 130.8, 0.62, &[("morph", 0.25), ("key", 1.0), ("mix", 0.8)])
        .filter(2, "Ladder 12", 1800.0, 0.15, &[])
        .serial()
        .song_lfo(1, "1/1", Curve::saw_up())
        .song_lfo(2, "2 bars", Curve::sine())
        .dist(1, "Tube", 0.4, &[])
        .unit("hyper", &[("mix", 0.3), ("size", 0.4)])
        .mods(&[(Lfo1, "osc1_pos", 1.0), (Velocity, "filter2_cutoff", 0.06)])
        .scaled(Macro1, Lfo2, &[("filter1_cutoff", 0.24)])
        .knob(1, "Bend", 0.8, &[])
        .knob(2, "Ring", 0.4, &[("filter1_reso", 0.4), ("filter1_mix", 0.3)])
        .knob(3, "Dirt", 0.0, &[("dist1_drive", 0.55)])
        .knob(4, "Open", 0.3, &[("filter2_cutoff", 0.35)])
        .knob(5, "Speed", 0.0, &[("lfo2_rate", 0.4)])
        .wheel(&[("filter1_cutoff", 0.2)])
        .level(-4.5)
}
