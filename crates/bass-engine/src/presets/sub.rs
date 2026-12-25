//! Subs and rollers: the low end first, movement on top of it second.

use super::{base, shape};
use crate::patch::{Curve, Patch, Source::*, WobbleShape::*};

pub fn all() -> Vec<Patch> {
    vec![
        clean_sub(), velvet_sub(), long_boom(), dub_weight(), tidal_sub(), stepper(), deep_roller(), rubber_roller(), tunnel(),
        liquid_round(), undertow(),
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

/// Driven sine through a dark ladder: the sub you hear on a small speaker.
fn velvet_sub() -> Patch {
    new("Velvet Sub")
        .pick("sub_shape", "Triangle")
        .all(&[("sub_level", 0.7), ("sub_harmonics", 0.25), ("env1_release", 120.0)])
        .osc(1, "sine_saw", &[("level", 0.75), ("pos", 0.3), ("unison", 2.0), ("detune", 0.08)])
        .filter(1, "Ladder 24", 260.0, 0.15, &[("drive", 0.45), ("key", 0.4), ("morph", 0.5)])
        .dist(1, "Tube", 0.3, &[])
        .legato(70.0)
        .env(2, 1.0, 240.0, 0.2, 60.0)
        .mods(&[(Env2, "filter1_cutoff", 0.12), (Velocity, "filter1_cutoff", 0.08)])
        .knob(1, "Open", 0.0, &[("filter1_cutoff", 0.35), ("osc1_pos", 0.3)])
        .knob(2, "Dirt", 0.0, &[("dist1_drive", 0.6), ("filter1_drive", 0.4)])
        .knob(3, "Harmonics", 0.2, &[("sub_harmonics", 0.7)])
        .knob(4, "Pump", 0.0, &[("master_pump", 0.95)])
        .wheel(&[("filter1_cutoff", 0.3)])
        .level(-4.4)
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

/// Sound system: a square with its top cut off, and a chord that only the echoes remember.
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
        .unit("delay", &[("feedback", 0.62), ("pingpong", 0.8), ("tone", -0.35), ("duck", 0.1), ("mix", 0.5)])
        .unit("reverb", &[("size", 0.7), ("decay", 3.2), ("damp", 0.6), ("duck", 0.1), ("mix", 0.25)])
        .legato(60.0)
        .with("env1_release", 160.0)
        .song_lfo(1, "4 bars", Curve::triangle())
        .mods(&[(Lfo1, "filter2_cutoff", 0.15), (Velocity, "filter1_cutoff", 0.06)])
        .knob(1, "Open", 0.0, &[("filter1_cutoff", 0.38)])
        .knob(2, "Ghost", 0.65, &[])
        .scaled(Macro2, Env3, &[("osc1_level", 1.0)])
        .knob(3, "Echo", 0.5, &[("delay_mix", 0.4), ("delay_feedback", 0.25)])
        .knob(4, "Space", 0.3, &[("reverb_mix", 0.6), ("reverb_decay", 0.2)])
        .wheel(&[("filter1_cutoff", 0.3)])
        .level(-4.7)
}

/// A wobble that never leaves the chest: everything happens under 400 Hz.
fn tidal_sub() -> Patch {
    new("Tidal Sub")
        .with("sub_level", 0.66)
        .osc(1, "sine_saw", &[("level", 0.95), ("pos", 0.42)])
        .filter(1, "Ladder 24", 62.0, 0.42, &[("morph", 0.7), ("drive", 0.35)])
        .with("env1_release", 110.0)
        .legato(80.0)
        .lane(&[("1/2", "1/4", Sine, 0.0, 1.0), ("1/2", "1/4T", Sine, 0.0, 0.9), ("1/2", "1/4", Sine, 0.0, 1.0), ("1/2", "1/8", Down, 0.0, 0.8)])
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
        .with("sub_level", 0.74)
        .osc(1, "reese_dark", &[("level", 0.85), ("unison", 2.0), ("detune", 0.12), ("spread", 0.8)])
        .osc(2, "saw_square", &[("octave", 1.0), ("level", 0.42), ("unison", 3.0), ("detune", 0.22), ("spread", 1.0), ("phase_rand", 1.0)])
        .filter(1, "Ladder 24", 240.0, 0.3, &[("drive", 0.35), ("morph", 0.3)])
        .song_lfo(1, "2 bars", Curve::saw_up())
        .steps("1/8", 0.45, &[0.25, 1.0, 0.1, 0.7, 0.35, 1.0, 0.0, 0.85])
        .dist(1, "Tube", 0.35, &[])
        .legato(35.0)
        .mods(&[(Lfo1, "osc1_pos", 1.0), (Velocity, "filter1_cutoff", 0.08)])
        .scaled(Macro1, Steps, &[("filter1_cutoff", 0.55)])
        .knob(1, "Roll", 0.75, &[])
        .knob(2, "Open", 0.0, &[("filter1_cutoff", 0.35)])
        .knob(3, "Dirt", 0.1, &[("dist1_drive", 0.6)])
        .knob(4, "Width", 0.4, &[("master_width", 0.35), ("osc2_level", 0.3)])
        .wheel(&[("filter1_cutoff", 0.35)])
        .thin(2)
        .level(-5.3)
}

/// Bounces: every note is a rubber ball hitting a pipe.
fn rubber_roller() -> Patch {
    new("Rubber Roller")
        .env(1, 0.5, 700.0, 0.35, 70.0)
        .env(2, 0.5, 210.0, 0.0, 60.0)
        .osc(1, "sine_fold", &[("level", 0.9), ("pos", 0.05)])
        .fm(1, "Phase", "Sub", 0.12)
        .filter(1, "Ladder 12", 420.0, 0.5, &[("drive", 0.3), ("key", 0.6), ("morph", 0.5)])
        .note_lfo(1, "1/8T", shape(&[(0.0, 0.5, 0.0), (0.25, 1.0, 0.0), (0.75, 0.0, 0.0), (1.0, 0.5, 0.0)]))
        .glide(45.0)
        .mods(&[(Env2, "osc1_pos", 0.4), (Env2, "filter1_cutoff", 0.26), (Velocity, "osc1_pos", 0.12)])
        .slot(crate::patch::Slot { source: Lfo1, target: "voice_tune".into(), amount: 0.05, centered: true, bend: 0.0, via: Some(Env2), off: false })
        .knob(1, "Bounce", 0.35, &[("osc1_pos", 0.25), ("filter1_reso", 0.35), ("env2_decay", 0.12)])
        .knob(2, "Length", 0.4, &[("env1_sustain", 0.6), ("env1_decay", 0.15)])
        .knob(3, "Dirt", 0.0, &[("osc1_fm", 0.45), ("filter1_drive", 0.4)])
        .knob(4, "Slide", 0.0, &[("voice_glide", 0.3)])
        .wheel(&[("filter1_cutoff", 0.3)])
        .level(-4.9)
}

/// A train far away in both directions.
fn tunnel() -> Patch {
    new("Tunnel")
        .osc(1, "reese_hollow", &[("level", 1.0), ("unison", 3.0), ("detune", 0.16), ("spread", 1.0)])
        .filter(1, "Notch", 420.0, 0.3, &[])
        .filter(2, "Ladder 24", 620.0, 0.25, &[("drive", 0.5), ("level", 5.0)])
        .serial()
        .song_lfo(1, "1/1", Curve::saw_up())
        .song_lfo(2, "2 bars", Curve::sine())
        .song_lfo(3, "1/2.", Curve::sine())
        .phaser("Phaser", &[("rate", 0.07), ("depth", 0.7), ("center", 900.0), ("feedback", 0.6), ("mix", 0.5)])
        .unit("reverb", &[("size", 0.8), ("decay", 2.4), ("damp", 0.7), ("duck", 0.35), ("mix", 0.24)])
        .legato(50.0)
        .mods(&[(Lfo1, "osc1_pos", 1.0)])
        .scaled(Macro1, Lfo2, &[("filter2_cutoff", 0.3)])
        .scaled(Macro1, Lfo3, &[("filter1_cutoff", 0.45)])
        .knob(1, "Move", 0.7, &[])
        .knob(2, "Open", 0.0, &[("filter2_cutoff", 0.4)])
        .knob(3, "Dirt", 0.0, &[("filter2_drive", 0.7)])
        .knob(4, "Space", 0.3, &[("reverb_mix", 0.6), ("reverb_decay", 0.2)])
        .wheel(&[("filter2_cutoff", 0.35)])
        .level(-8.2)
}

/// Round, singing and a little sad; made for sliding.
fn liquid_round() -> Patch {
    new("Liquid Round")
        .with("sub_level", 0.68)
        .osc(1, "cz_saw", &[("level", 0.8), ("pos", 0.25)])
        .osc(2, "pwm", &[("octave", 1.0), ("level", 0.45), ("pos", 0.2), ("unison", 2.0), ("detune", 0.14), ("spread", 0.9)])
        .filter(1, "Ladder 12", 280.0, 0.34, &[("key", 0.8), ("morph", 0.5), ("drive", 0.25)])
        .env(1, 3.0, 900.0, 0.75, 140.0)
        .env(2, 2.0, 420.0, 0.25, 120.0)
        .free_lfo(1, 4.8, Curve::sine())
        .with("lfo1_rise", 700.0)
        .song_lfo(2, "1/1", Curve::sine())
        .unit("hyper", &[("rate", 0.4), ("detune", 0.35), ("size", 0.4), ("mix", 0.4)])
        .legato(95.0)
        .mods(&[(Env2, "filter1_cutoff", 0.34), (Velocity, "filter1_cutoff", 0.14), (Lfo2, "osc2_pos", 0.45)])
        .centered(Lfo1, "voice_tune", 0.0035)
        .knob(1, "Open", 0.1, &[("filter1_cutoff", 0.35)])
        .knob(2, "Glide", 0.0, &[("voice_glide", 0.25)])
        .knob(3, "Dirt", 0.0, &[("filter1_drive", 0.6), ("osc1_pos", 0.4)])
        .knob(4, "Width", 0.3, &[("hyper_mix", 0.6), ("master_width", 0.25)])
        .wheel(&[("filter1_cutoff", 0.25)])
        .level(-4.5)
}

/// Calm on the surface. Something with teeth turns over once a bar.
fn undertow() -> Patch {
    new("Undertow")
        .with("sub_level", 0.76)
        .osc(1, "fm_growl", &[("level", 0.85), ("unison", 2.0), ("detune", 0.08)])
        .filter(1, "Ladder 24", 220.0, 0.35, &[("drive", 0.4), ("morph", 0.3)])
        .song_lfo(1, "1/1", shape(&[(0.0, 0.0, -0.4), (0.62, 1.0, 0.3), (0.8, 0.2, 0.0), (1.0, 0.0, 0.0)]))
        .song_lfo(2, "1/16T", Curve::sine())
        .dist(1, "Diode", 0.35, &[("tone", -0.2)])
        .unit("hyper", &[("mix", 0.3)])
        .legato(40.0)
        .with("chaos_rate", 1.5)
        .mods(&[(Chaos, "osc1_pos", 0.08), (Velocity, "filter1_cutoff", 0.06)])
        .scaled(Macro1, Lfo1, &[("osc1_pos", 0.95), ("filter1_cutoff", 0.5)])
        .scaled(Lfo1, Lfo2, &[("filter1_cutoff", 0.12)])
        .knob(1, "Growl", 0.7, &[])
        .knob(2, "Open", 0.0, &[("filter1_cutoff", 0.35)])
        .knob(3, "Dirt", 0.0, &[("dist1_drive", 0.6)])
        .knob(4, "Width", 0.3, &[("hyper_mix", 0.6), ("master_width", 0.25)])
        .wheel(&[("osc1_pos", 0.6), ("filter1_cutoff", 0.3)])
        .thin(2)
        .level(-4.2)
}
