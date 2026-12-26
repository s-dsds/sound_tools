//! Jump-up: horns, pipes and wobbles with elbows. Loud in the middle, short in the tail, dry.

use super::base;
use crate::patch::{Curve, Patch, Source::*, WobbleShape::*};

pub fn all() -> Vec<Patch> {
    vec![foghorn(), jump_wobbler(), rude_wobble(), hoover_bass(), donk()]
}

fn new(name: &str) -> Patch {
    base(name, "Jump-Up")
}

/// Ships that hate each other. Swells open within an eighth, then leans on you.
fn foghorn() -> Patch {
    new("Foghorn")
        .osc(1, "saw_square", &[("level", 0.95), ("unison", 3.0), ("detune", 0.16), ("spread", 0.5)])
        .osc(2, "saw_square", &[("level", 0.6), ("pos", 0.8), ("pitch", 0.09)])
        .osc(3, "hoover", &[("level", 0.4), ("octave", 1.0), ("unison", 2.0), ("detune", 0.16), ("pos", 0.3)])
        .filter(1, "Ladder 24", 120.0, 0.42, &[("drive", 0.65), ("key", 0.5), ("morph", 0.3)])
        .env(1, 3.0, 600.0, 1.0, 60.0)
        .env(2, 110.0, 900.0, 0.6, 70.0)
        .with("env2_curve", 0.1)
        .env(3, 0.5, 90.0, 0.0, 60.0)
        .note_lfo(1, "1/8T", Curve::sine())
        .with("lfo1_rise", 350.0)
        .dist(1, "Tube", 0.55, &[])
        .fx_filter("Peak", 430.0, 0.42, &[])
        .dist(2, "Soft clip", 0.35, &[("tone", -0.2)])
        .mods(&[(Env2, "fxfilter_cutoff", 0.08), (Lfo1, "filter1_cutoff", 0.2), (Lfo1, "fxfilter_cutoff", 0.12)])
        .scaled(Macro1, Env2, &[("filter1_cutoff", 0.42)])
        .scaled(Macro5, Env3, &[("voice_tune", -0.09)])
        .knob(1, "Blow", 0.85, &[])
        .knob(2, "Slow", 0.0, &[("env2_attack", 0.25)])
        .knob(3, "Dirt", 0.0, &[("dist1_drive", 0.4), ("dist2_drive", 0.45)])
        .knob(4, "Open", 0.0, &[("filter1_cutoff", 0.25), ("dist2_tone", 0.3)])
        .knob(5, "Bend", 0.4, &[])
        .glide(60.0)
        .wheel(&[("filter1_cutoff", 0.2), ("dist2_tone", 0.25), ("filter1_reso", 0.2)])
        .layered(0.6, 130.0)
        .level(-3.6)
}

/// Fast, rude and off to the front of the crowd.
fn jump_wobbler() -> Patch {
    new("Jump Wobbler")
        .with("sub_level", 0.64)
        .osc(1, "saw_square", &[("level", 0.9), ("pos", 1.0), ("unison", 2.0), ("detune", 0.1), ("spread", 0.5)])
        .osc(2, "sync_saw", &[("level", 0.6), ("pos", 0.3), ("unison", 2.0), ("detune", 0.1)])
        .filter(1, "Acid", 110.0, 0.55, &[("drive", 0.5), ("morph", 0.5)])
        .env(3, 0.5, 60.0, 0.0, 40.0)
        .lane(&[
            ("1/4", "1/8T", Sine, 0.0, 1.0), ("1/4", "1/8", Down, 0.0, 1.0), ("1/8.", "1/16", Sine, 0.0, 0.9),
            ("1/8.", "1/8.", Mouth, 0.0, 1.0), ("1/8", "1/16T", Sine, 0.1, 1.0),
        ])
        .dist(1, "Tube", 0.45, &[])
        .unit("squash", &[("depth", 0.25)])
        .mods(&[(Env3, "voice_tune", 0.05), (Velocity, "filter1_cutoff", 0.06)])
        .scaled(Macro1, Wobble, &[("filter1_cutoff", 0.55), ("osc2_pos", 0.6)])
        .knob(1, "Wobble", 0.9, &[])
        .knob(2, "Squelch", 0.2, &[("filter1_reso", 0.4)])
        .knob(3, "Dirt", 0.0, &[("dist1_drive", 0.45), ("filter1_drive", 0.4)])
        .knob(4, "Open", 0.0, &[("filter1_cutoff", 0.3)])
        .knob(5, "Width", 0.2, &[("osc1_detune", 0.3), ("master_width", 0.35)])
        .lane_speed(6)
        .wheel(&[("filter1_cutoff", 0.25), ("osc2_pos", 0.4)])
        .layered(0.55, 180.0)
        .level(-1.7)
}

/// The wobble that starts the argument: three hits, a sneer, and once more for the back row.
fn rude_wobble() -> Patch {
    new("Rude Wobble")
        .with("sub_level", 0.64)
        .osc(1, "sine_square", &[("level", 0.95), ("pos", 0.75), ("unison", 2.0), ("detune", 0.08), ("spread", 0.5)])
        .osc(2, "wow", &[("level", 0.7), ("unison", 2.0), ("detune", 0.08)])
        .filter(1, "Ladder 24", 130.0, 0.5, &[("drive", 0.6), ("key", 0.4), ("morph", 0.3)])
        .filter(2, "Vowel", 700.0, 0.5, &[("mix", 0.45)])
        .serial()
        .lane(&[
            ("1/4", "1/4", Down, 0.0, 1.0), ("1/8", "1/8", Mouth, 0.0, 0.8), ("1/8", "1/8", Mouth, 0.0, 1.0),
            ("1/4", "1/8T", Down, 0.0, 1.0), ("1/4", "1/4", Mouth, 0.0, 1.0),
        ])
        .with("wobble_smooth", 0.12)
        .env(3, 0.5, 55.0, 0.0, 40.0)
        .dist(1, "Hard clip", 0.45, &[])
        .unit("squash", &[("depth", 0.35), ("up", 0.5)])
        .mods(&[(Env3, "voice_tune", 0.04), (Velocity, "filter1_cutoff", 0.05)])
        .scaled(Macro1, Wobble, &[("filter1_cutoff", 0.45), ("osc2_pos", 0.5), ("filter2_morph", 0.75)])
        .knob(1, "Wobble", 0.95, &[])
        .knob(2, "Sneer", 0.3, &[("filter2_mix", 0.45), ("filter2_reso", 0.2)])
        .knob(3, "Dirt", 0.0, &[("dist1_drive", 0.4), ("filter1_drive", 0.3)])
        .knob(4, "Open", 0.0, &[("filter1_cutoff", 0.28)])
        .lane_speed(5)
        .wheel(&[("filter1_cutoff", 0.25)])
        .layered(0.6, 185.0)
        .level(-1.8)
}

/// The rave horn an octave down: falls into the note, churns on it, holds its ground.
fn hoover_bass() -> Patch {
    new("Hoover Bass")
        .with("sub_level", 0.62)
        .osc(1, "hoover", &[("level", 0.95), ("unison", 3.0), ("detune", 0.22), ("spread", 0.7)])
        .osc(2, "pwm", &[("level", 0.6), ("octave", 1.0), ("unison", 2.0), ("detune", 0.15)])
        .filter(1, "Ladder 24", 1100.0, 0.3, &[("drive", 0.5), ("key", 0.3)])
        .env(2, 0.5, 140.0, 0.0, 60.0)
        .env(3, 30.0, 420.0, 0.5, 60.0)
        .song_lfo(1, "1/4T", Curve::triangle())
        .song_lfo(2, "1/1", Curve::sine())
        .dist(1, "Tube", 0.35, &[])
        .unit("hyper", &[("rate", 0.8), ("detune", 0.4), ("size", 0.0), ("mix", 0.25)])
        .unit("squash", &[("depth", 0.2), ("up", 0.5)])
        .glide(70.0)
        .mods(&[(Lfo2, "osc2_pos", 0.5), (Env3, "filter1_cutoff", 0.12), (Velocity, "filter1_cutoff", 0.06)])
        .scaled(Macro1, Env2, &[("osc1_pitch", 0.25), ("osc2_pitch", 0.25)])
        .scaled(Macro2, Lfo1, &[("osc1_pos", 1.0), ("filter1_cutoff", 0.2)])
        .knob(1, "Swoop", 0.6, &[])
        .knob(2, "Churn", 0.75, &[])
        .knob(3, "Dirt", 0.0, &[("dist1_drive", 0.45), ("filter1_drive", 0.3)])
        .knob(4, "Dark", 0.0, &[("filter1_cutoff", -0.25)])
        .knob(5, "Width", 0.2, &[("master_width", 0.35), ("hyper_mix", 0.4)])
        .wheel(&[("filter1_cutoff", 0.25), ("dist1_tone", 0.3), ("filter1_reso", 0.25)])
        .layered(0.6, 160.0)
        .level(-1.4)
}

/// The jump-up pipe: a knock, a drop in pitch, a hollow body.
fn donk() -> Patch {
    new("Donk")
        .env(1, 0.5, 420.0, 0.5, 55.0)
        .env(2, 0.5, 95.0, 0.0, 40.0)
        .env(3, 0.5, 38.0, 0.0, 20.0)
        .with("sub_level", 0.78)
        .osc(1, "sine_square", &[("level", 0.9), ("octave", 1.0), ("pos", 0.25)])
        .osc(2, "sine_saw", &[("level", 0.0), ("octave", 2.0)])
        .fm(1, "Phase", "Osc 2", 0.06)
        .filter(1, "Ladder 12", 700.0, 0.42, &[("drive", 0.35), ("key", 0.5)])
        .dist(1, "Soft clip", 0.4, &[])
        .unit("squash", &[("depth", 0.3)])
        .mods(&[(Env3, "osc1_pitch", 0.5), (Env2, "filter1_cutoff", 0.24), (Velocity, "osc1_fm", 0.1)])
        .scaled(Macro1, Env2, &[("osc1_fm", 0.55), ("osc1_pos", 0.5)])
        .knob(1, "Donk", 0.65, &[])
        .knob(2, "Length", 0.25, &[("env1_sustain", 0.6), ("env2_decay", 0.22)])
        .knob(3, "Dirt", 0.0, &[("dist1_drive", 0.5), ("filter1_drive", 0.3)])
        .knob(4, "Pipe", 0.2, &[("filter1_reso", 0.45), ("osc1_pos", 0.3)])
        .glide(30.0)
        .wheel(&[("filter1_cutoff", 0.3), ("osc1_fm", 0.2)])
        .level(-1.5)
}
