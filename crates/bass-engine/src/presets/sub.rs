//! Subs and rollers: the low end first, movement on top of it second.

use super::{base, shape};
use crate::patch::{Curve, Patch, Source::*, WobbleShape::*};

pub fn all() -> Vec<Patch> {
    vec![
        clean_sub(), velvet_sub(), pocket_roller(), deep_roller(), rubber_roller(), liquid_round(), stepper(), jungle_drop(),
        long_boom(), dub_weight(), tidal_sub(),
    ]
}

fn new(name: &str) -> Patch {
    base(name, "Sub & Roller")
}

/// A sine and nothing else, until a macro says so.
fn clean_sub() -> Patch {
    new("Clean Sub")
        .osc(1, "sine_square", &[("on", 0.0)])
        .all(&[("sub_level", 0.85), ("sub_harmonics", 0.12), ("env1_release", 90.0)])
        .legato(45.0)
        .env(2, 0.5, 70.0, 0.0, 30.0)
        .knob(1, "Warmth", 0.0, &[("sub_harmonics", 0.85)])
        .knob(2, "Punch", 0.0, &[])
        .scaled(Macro2, Env2, &[("voice_tune", 0.16)])
        .knob(3, "Pluck", 0.0, &[("env1_sustain", -1.0), ("env1_decay", -0.1)])
        .knob(4, "Pump", 0.0, &[("master_pump", 0.95)])
        .wheel(&[("sub_harmonics", 0.6)])
        .level(-3.9)
}

/// Driven sine through a dark ladder: warmth right on top of the sub, nothing over 500 Hz.
fn velvet_sub() -> Patch {
    new("Velvet Sub")
        .pick("sub_shape", "Triangle")
        .all(&[("sub_level", 0.72), ("env1_release", 80.0)])
        .osc(1, "sine_saw", &[("level", 0.85), ("pos", 0.42)])
        .filter(1, "Ladder 24", 300.0, 0.15, &[("drive", 0.5), ("key", 0.5), ("morph", 0.5)])
        .dist(1, "Tube", 0.4, &[])
        .legato(60.0)
        .env(2, 1.0, 220.0, 0.3, 60.0)
        .mods(&[(Env2, "filter1_cutoff", 0.12), (Velocity, "filter1_cutoff", 0.08)])
        .knob(1, "Open", 0.0, &[("filter1_cutoff", 0.35), ("osc1_pos", 0.3)])
        .knob(2, "Dirt", 0.0, &[("dist1_drive", 0.55), ("filter1_drive", 0.4)])
        .knob(3, "Harmonics", 0.0, &[("sub_harmonics", 0.65)])
        .knob(4, "Pump", 0.0, &[("master_pump", 0.95)])
        .wheel(&[("filter1_cutoff", 0.3)])
        .layered(0.35, 90.0)
        .level(-1.0)
}

/// The roller for people with small speakers: the sub's own harmonics carry the tune, a driven
/// octave on top gives every note an edge.
fn pocket_roller() -> Patch {
    new("Pocket Roller")
        .legato(30.0)
        .with("sub_level", 0.74)
        .osc(1, "sine_square", &[("level", 0.9), ("octave", 1.0), ("pos", 0.3)])
        .osc(2, "reese_dark", &[("level", 0.5), ("unison", 2.0), ("detune", 0.08), ("spread", 0.8)])
        .filter(1, "Ladder 12", 520.0, 0.22, &[("drive", 0.55), ("key", 0.6), ("morph", 0.4)])
        .env(2, 0.5, 110.0, 0.25, 40.0)
        .song_lfo(1, "2 bars", Curve::saw_up())
        .dist(1, "Tube", 0.5, &[])
        .mods(&[(Lfo1, "osc2_pos", 1.0), (Velocity, "filter1_cutoff", 0.1)])
        .scaled(Macro1, Env2, &[("filter1_cutoff", 0.36)])
        .knob(1, "Pluck", 0.5, &[])
        .knob(2, "Open", 0.0, &[("filter1_cutoff", 0.32), ("osc1_pos", 0.4)])
        .knob(3, "Dirt", 0.0, &[("dist1_drive", 0.45), ("osc1_pos", 0.3)])
        .knob(4, "Speaker", 0.5, &[("sub_harmonics", 0.8)])
        .knob(5, "Pump", 0.0, &[("master_pump", 0.95)])
        .wheel(&[("filter1_cutoff", 0.3), ("osc1_pos", 0.3), ("dist1_drive", 0.2)])
        .layered(0.3, 100.0)
        .level(-4.4)
}

/// A sine dropped from a height, as heard under a chopped break: falls into the note and stays.
/// The wheel lets it fall on, a whole octave.
fn jungle_drop() -> Patch {
    new("Jungle Drop")
        .all(&[("sub_level", 0.86), ("sub_harmonics", 0.3)])
        .env(1, 0.5, 2600.0, 0.55, 70.0)
        .env(2, 0.5, 190.0, 0.0, 60.0)
        .with("env2_curve", 0.35)
        .env(3, 0.5, 14.0, 0.0, 10.0)
        .osc(1, "sine_fold", &[("level", 0.62), ("pos", 0.08)])
        .filter(1, "Ladder 12", 420.0, 0.1, &[("drive", 0.5), ("key", 0.5)])
        .dist(1, "Tube", 0.45, &[])
        .noise("White", "Effects", &[("level", 0.0), ("color", -0.1)])
        .glide(130.0)
        .mods(&[(Env3, "noise_level", 0.25), (Velocity, "osc1_pos", 0.08)])
        .knob(1, "Drop", 0.5, &[("env2_decay", 0.1)])
        .scaled(Macro1, Env2, &[("voice_tune", 0.25)])
        .knob(2, "Dirt", 0.2, &[("osc1_pos", 0.5), ("filter1_cutoff", 0.25), ("sub_harmonics", 0.5)])
        .knob(3, "Length", 0.5, &[("env1_sustain", 0.6), ("env1_release", 0.12)])
        .knob(4, "Slide", 0.0, &[("voice_glide", 0.25)])
        .wheel(&[("voice_tune", -0.125)])
        .level(-7.3)
}

/// The long drum machine kick that became a bass.
fn long_boom() -> Patch {
    new("Long Boom")
        .all(&[("sub_level", 0.88), ("sub_harmonics", 0.3)])
        .env(1, 0.5, 3200.0, 0.0, 260.0)
        .with("env1_curve", 0.35)
        .env(2, 0.5, 65.0, 0.0, 30.0)
        .env(3, 0.5, 16.0, 0.0, 10.0)
        .osc(1, "sine_fold", &[("level", 0.6), ("pos", 0.1)])
        .filter(1, "Ladder 12", 500.0, 0.1, &[("drive", 0.4)])
        .dist(1, "Tube", 0.45, &[])
        .noise("White", "Effects", &[("level", 0.0), ("color", -0.1)])
        .glide(110.0)
        .mods(&[(Env3, "noise_level", 0.3), (Env1, "filter1_cutoff", 0.14), (Velocity, "osc1_pos", 0.08)])
        .knob(1, "Dirt", 0.15, &[("osc1_pos", 0.55), ("filter1_cutoff", 0.3), ("sub_harmonics", 0.5)])
        .knob(2, "Knock", 0.55, &[("env2_decay", 0.12)])
        .scaled(Macro2, Env2, &[("voice_tune", 0.36)])
        .knob(3, "Length", 0.6, &[("env1_decay", 0.3)])
        .knob(4, "Glide", 0.0, &[("voice_glide", 0.35)])
        .wheel(&[("dist1_drive", 0.5), ("osc1_pos", 0.3)])
        .level(-6.2)
}

/// Sound system: a square with its top cut off, dry, and a chord that only the echoes remember.
fn dub_weight() -> Patch {
    new("Dub Weight")
        .pick("sub_shape", "Square")
        .send("sub", "Filter 1")
        .with("sub_level", 0.85)
        .filter(1, "Ladder 24", 130.0, 0.32, &[("morph", 0.6), ("drive", 0.2)])
        .osc(1, "saw_fifths", &[("octave", 2.0), ("pitch", 3.0), ("level", 0.62), ("pos", 0.4), ("unison", 3.0), ("detune", 0.15)])
        .send("osc1", "Filter 2")
        .filter(2, "Band 12", 900.0, 0.35, &[])
        .env(3, 1.0, 130.0, 0.0, 60.0)
        .with("env3_delay", 340.0)
        .with("osc1_level", 0.0)
        .unit("delay", &[("feedback", 0.5), ("pingpong", 0.8), ("tone", 0.1), ("duck", 0.4), ("mix", 0.3)])
        .legato(60.0)
        .with("env1_release", 160.0)
        .song_lfo(1, "4 bars", Curve::triangle())
        .mods(&[(Lfo1, "filter2_cutoff", 0.15), (Velocity, "filter1_cutoff", 0.06)])
        .knob(1, "Open", 0.0, &[("filter1_cutoff", 0.38)])
        .knob(2, "Ghost", 0.65, &[])
        .scaled(Macro2, Env3, &[("osc1_level", 1.0)])
        .knob(3, "Echo", 0.2, &[("delay_mix", 0.6), ("delay_feedback", 0.35)])
        .knob(4, "Dirt", 0.0, &[("filter1_drive", 0.7), ("sub_harmonics", 0.7)])
        .wheel(&[("filter1_cutoff", 0.3)])
        .level(-4.8)
}

/// A wobble that never leaves the chest: everything happens under 400 Hz.
fn tidal_sub() -> Patch {
    new("Tidal Sub")
        .with("sub_level", 0.66)
        .osc(1, "sine_saw", &[("level", 0.95), ("pos", 0.42)])
        .filter(1, "Ladder 24", 62.0, 0.42, &[("morph", 0.7), ("drive", 0.35)])
        .with("env1_release", 110.0)
        .legato(80.0)
        .lane(&[
            ("1/2", "1/4", Sine, 0.0, 1.0), ("1/2", "1/4T", Sine, 0.0, 0.9), ("1/2", "1/4", Sine, 0.0, 1.0),
            ("1/2", "1/8", Down, 0.0, 0.8),
        ])
        .with("wobble_smooth", 0.3)
        .scaled(Macro1, Wobble, &[("filter1_cutoff", 0.42), ("osc1_pos", 0.12)])
        .knob(1, "Tide", 0.8, &[])
        .knob(2, "Open", 0.0, &[("filter1_cutoff", 0.25)])
        .knob(3, "Dirt", 0.0, &[("filter1_drive", 0.6), ("sub_harmonics", 0.8)])
        .knob(4, "Whistle", 0.0, &[("filter1_reso", 0.45)])
        .lane_speed(5)
        .wheel(&[("filter1_cutoff", 0.25)])
        .thin(2)
        .level(-3.6)
}

/// Plays the roller for you: a pattern of steps and rests on one held note.
fn stepper() -> Patch {
    new("Stepper")
        .with("sub_level", 0.0)
        .osc(1, "sine_square", &[("level", 0.0), ("pos", 0.35)])
        .filter(1, "Clean low 24", 420.0, 0.15, &[("key", 0.5)])
        .lane(&[
            ("1/8", "1/8", Mouth, 0.0, 1.0), ("1/16", "1/16", Closed, 0.0, 0.0), ("1/8", "1/8", Mouth, 0.0, 0.85),
            ("1/16", "1/16", Mouth, 0.0, 0.6), ("1/8", "1/8", Closed, 0.0, 0.0), ("1/4", "1/4", Mouth, 0.0, 1.0),
            ("1/8", "1/8", Mouth, 0.0, 0.8), ("1/8", "1/16", Mouth, 0.0, 0.7),
        ])
        .with("wobble_smooth", 0.25)
        .legato(25.0)
        .mods(&[(Wobble, "sub_level", 0.88), (Wobble, "osc1_level", 0.62), (Velocity, "osc1_pos", 0.15)])
        .dist(1, "Soft clip", 0.3, &[])
        .knob(1, "Bite", 0.15, &[("osc1_pos", 0.6), ("filter1_cutoff", 0.35)])
        .knob(2, "Swell", 0.0, &[("wobble_smooth", 0.75)])
        .knob(3, "Dirt", 0.0, &[("dist1_drive", 0.65), ("sub_harmonics", 0.5)])
        .knob(4, "Fill", 0.0, &[("sub_level", 0.72), ("osc1_level", 0.5)])
        .wheel(&[("filter1_cutoff", 0.35), ("osc1_pos", 0.3)])
        .level(-0.3)
}

/// The engine room of a two-step: a dark reese that leans in on the off-beats.
fn deep_roller() -> Patch {
    new("Deep Roller")
        .with("sub_level", 0.68)
        .osc(1, "reese_dark", &[("level", 0.9), ("unison", 2.0), ("detune", 0.1), ("spread", 0.5)])
        .osc(2, "saw_square", &[("level", 0.6), ("unison", 2.0), ("detune", 0.18), ("spread", 0.4)])
        .filter(1, "Ladder 24", 300.0, 0.3, &[("drive", 0.5), ("key", 0.5), ("morph", 0.3)])
        .song_lfo(1, "2 bars", Curve::saw_up())
        .steps("1/8", 0.35, &[0.3, 1.0, 0.1, 0.75, 0.35, 1.0, 0.0, 0.85])
        .dist(1, "Tube", 0.5, &[("tone", -0.1)])
        .legato(35.0)
        .mods(&[(Lfo1, "osc1_pos", 1.0), (Velocity, "filter1_cutoff", 0.08)])
        .scaled(Macro1, Steps, &[("filter1_cutoff", 0.34)])
        .knob(1, "Roll", 0.8, &[])
        .knob(2, "Open", 0.0, &[("filter1_cutoff", 0.35), ("dist1_tone", 0.3)])
        .knob(3, "Dirt", 0.0, &[("dist1_drive", 0.5), ("filter1_drive", 0.3)])
        .knob(4, "Width", 0.3, &[("master_width", 0.45)])
        .wheel(&[("filter1_cutoff", 0.3), ("dist1_tone", 0.25), ("dist1_drive", 0.25)])
        .layered(0.5, 180.0)
        .level(-2.5)
}

/// Bounces: every note is a rubber ball hitting a pipe.
fn rubber_roller() -> Patch {
    new("Rubber Roller")
        .env(1, 0.5, 700.0, 0.7, 60.0)
        .env(2, 0.5, 210.0, 0.0, 60.0)
        .osc(1, "sine_fold", &[("level", 0.95), ("pos", 0.05)])
        .fm(1, "Phase", "Sub", 0.12)
        .filter(1, "Ladder 12", 480.0, 0.5, &[("drive", 0.4), ("key", 0.6), ("morph", 0.5)])
        .note_lfo(1, "1/8T", shape(&[(0.0, 0.5, 0.0), (0.25, 1.0, 0.0), (0.75, 0.0, 0.0), (1.0, 0.5, 0.0)]))
        .glide(45.0)
        .dist(1, "Tube", 0.3, &[])
        .mods(&[(Env2, "osc1_pos", 0.4), (Env2, "filter1_cutoff", 0.26), (Velocity, "osc1_pos", 0.12)])
        .slot(crate::patch::Slot { source: Lfo1, target: "osc1_pitch".into(), amount: 0.05, centered: true, bend: 0.0, via: Some(Env2), off: false })
        .knob(1, "Bounce", 0.35, &[("osc1_pos", 0.25), ("filter1_reso", 0.35), ("env2_decay", 0.12)])
        .knob(2, "Length", 0.4, &[("env1_sustain", 0.6), ("env1_decay", 0.15)])
        .knob(3, "Dirt", 0.0, &[("osc1_fm", 0.45), ("dist1_drive", 0.5)])
        .knob(4, "Slide", 0.0, &[("voice_glide", 0.3)])
        .wheel(&[("filter1_cutoff", 0.3)])
        .layered(0.35, 100.0)
        .level(-3.4)
}

/// Round, warm and slightly plucked: the finger of a bass player on a synth. Made for sliding.
fn liquid_round() -> Patch {
    new("Liquid Round")
        .pick("sub_shape", "Triangle")
        .with("sub_level", 0.62)
        .osc(1, "sine_saw", &[("level", 0.95), ("pos", 0.55)])
        .osc(2, "pwm", &[("level", 0.5), ("octave", 1.0), ("pos", 0.2), ("unison", 2.0), ("detune", 0.12), ("spread", 0.8)])
        .filter(1, "Ladder 12", 250.0, 0.24, &[("drive", 0.4), ("key", 0.7), ("morph", 0.5)])
        .env(1, 1.5, 900.0, 0.92, 75.0)
        .env(2, 1.0, 230.0, 0.22, 90.0)
        .song_lfo(1, "1/1", Curve::sine())
        .dist(1, "Tube", 0.3, &[("tone", -0.1)])
        .unit("hyper", &[("rate", 0.4), ("detune", 0.3), ("size", 0.0), ("mix", 0.25)])
        .legato(80.0)
        .mods(&[(Velocity, "filter1_cutoff", 0.14), (Lfo1, "osc2_pos", 0.35)])
        .scaled(Macro1, Env2, &[("filter1_cutoff", 0.46)])
        .knob(1, "Pluck", 0.75, &[])
        .knob(2, "Open", 0.0, &[("filter1_cutoff", 0.3)])
        .knob(3, "Dirt", 0.0, &[("filter1_drive", 0.45), ("dist1_drive", 0.45)])
        .knob(4, "Glide", 0.0, &[("voice_glide", 0.25)])
        .knob(5, "Width", 0.3, &[("hyper_mix", 0.45), ("master_width", 0.3)])
        .wheel(&[("filter1_cutoff", 0.25)])
        .layered(0.45, 170.0)
        .level(1.7)
}

