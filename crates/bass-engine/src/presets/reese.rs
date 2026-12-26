//! Reeses: detuned saws drifting through each other, each with its own way of moving. The drift is
//! locked to the song and the sub is a layer of its own, so a roller hits the same every bar.

use super::base;
use crate::patch::{Curve, Patch, Source::*};

pub fn all() -> Vec<Patch> {
    vec![
        reese(), tech_step(), dark_water(), wide_static(), notch_runner(), barber_reese(), grid_lock(), break_tear(),
        harbour_grit(),
    ]
}

fn new(name: &str) -> Patch {
    base(name, "Reese").legato(40.0)
}

/// The plain truth: warm, dark and slow. Two saws, a second pair that drifts apart and back in two
/// bars, a ladder, some valve.
fn reese() -> Patch {
    new("Reese")
        .with("sub_level", 0.55)
        .osc(1, "saw_square", &[("level", 0.85), ("unison", 2.0), ("detune", 0.24), ("spread", 0.55)])
        .osc(2, "reese", &[("level", 0.7), ("unison", 2.0), ("detune", 0.1), ("spread", 0.8)])
        .filter(1, "Ladder 24", 600.0, 0.16, &[("drive", 0.4), ("key", 0.5), ("morph", 0.3)])
        .song_lfo(1, "2 bars", Curve::sine())
        .song_lfo(2, "2 bars", Curve::saw_up())
        .song_lfo(3, "1/1", Curve::sine())
        .dist(1, "Tube", 0.45, &[("tone", -0.1)])
        // Its own sweep stands still: the song moves it.
        .phaser("Phaser", &[("depth", 0.0), ("center", 420.0), ("feedback", 0.25), ("mix", 0.35)])
        .mods(&[(Lfo2, "osc2_pos", 1.0), (Velocity, "filter1_cutoff", 0.05)])
        .scaled(Macro2, Lfo1, &[("filter1_cutoff", 0.14)])
        .scaled(Macro2, Lfo3, &[("phaser_center", 0.3)])
        .knob(1, "Open", 0.0, &[("filter1_cutoff", 0.35)])
        .knob(2, "Move", 0.7, &[("phaser_mix", 0.15)])
        .knob(3, "Dirt", 0.0, &[("dist1_drive", 0.5), ("filter1_drive", 0.3)])
        .knob(4, "Detune", 0.0, &[("osc1_detune", 0.35), ("osc2_detune", 0.3)])
        .knob(5, "Width", 0.4, &[("master_width", 0.35)])
        .wheel(&[("filter1_cutoff", 0.3)])
        .layered(0.5, 185.0)
        .level(1.4)
}

/// 1997, a cold warehouse: overdriven before the notch and after it.
fn tech_step() -> Patch {
    new("Tech Step")
        .with("sub_level", 0.5)
        .osc(1, "saw_square", &[("level", 0.9), ("unison", 2.0), ("detune", 0.36), ("spread", 0.5)])
        .osc(2, "saw_square", &[("level", 0.55), ("octave", 1.0), ("pos", 0.6), ("pitch", -0.14)])
        .filter(1, "Ladder 24", 1100.0, 0.3, &[("drive", 0.6), ("key", 0.3)])
        .filter(2, "Notch", 1500.0, 0.0, &[])
        .serial()
        .dist(1, "Hard clip", 0.6, &[("lowcut", 90.0)])
        .fx_filter("Notch", 520.0, 0.0, &[])
        .dist(2, "Tube", 0.28, &[("tone", -0.15)])
        .song_lfo(1, "1/1", Curve::triangle())
        .song_lfo(2, "2 bars", Curve::sine())
        .env(2, 0.5, 120.0, 0.0, 50.0)
        .mods(&[(Env2, "filter1_cutoff", 0.12), (Velocity, "filter1_cutoff", 0.06)])
        .scaled(Macro1, Lfo1, &[("fxfilter_cutoff", 0.3), ("filter2_cutoff", -0.2)])
        .scaled(Macro1, Lfo2, &[("filter1_cutoff", 0.14)])
        .knob(1, "Move", 0.85, &[])
        .knob(2, "Open", 0.0, &[("filter1_cutoff", 0.3), ("dist2_tone", 0.25)])
        .knob(3, "Dirt", 0.0, &[("dist1_drive", 0.4), ("dist2_drive", 0.45)])
        .knob(4, "Speed", 0.0, &[("lfo1_rate", 0.4)])
        .knob(5, "Detune", 0.0, &[("osc1_detune", 0.4)])
        .wheel(&[("filter1_cutoff", 0.3)])
        .layered(0.45, 205.0)
        .level(3.2)
}

/// Thick and lightless; the movement is in the water, not on it.
fn dark_water() -> Patch {
    new("Dark Water")
        .with("sub_level", 0.66)
        .osc(1, "reese_dark", &[("level", 0.95), ("unison", 2.0), ("detune", 0.1), ("spread", 0.5)])
        .osc(2, "reese_octave", &[("level", 0.45), ("unison", 2.0), ("detune", 0.08), ("spread", 0.5)])
        .filter(1, "Clean low 24", 620.0, 0.25, &[("drive", 0.4), ("key", 0.5)])
        .filter(2, "Phaser", 300.0, 0.4, &[("morph", 0.3), ("mix", 0.75)])
        .serial()
        .song_lfo(1, "2 bars", Curve::saw_up())
        .song_lfo(2, "4 bars", Curve::sine())
        .song_lfo(3, "1/1", Curve::sine())
        .dist(1, "Tube", 0.5, &[("tone", -0.3)])
        .mods(&[(Lfo1, "osc1_pos", 1.0), (Lfo1, "osc2_pos", 1.0), (Velocity, "filter1_cutoff", 0.05)])
        .scaled(Macro2, Lfo2, &[("filter1_cutoff", 0.12)])
        .scaled(Macro2, Lfo3, &[("filter2_cutoff", 0.3)])
        .knob(1, "Open", 0.0, &[("filter1_cutoff", 0.35), ("dist1_tone", 0.2)])
        .knob(2, "Current", 0.8, &[])
        .knob(3, "Dirt", 0.0, &[("dist1_drive", 0.45), ("filter1_drive", 0.3)])
        .knob(4, "Width", 0.3, &[("master_width", 0.45)])
        .wheel(&[("filter1_cutoff", 0.3), ("dist1_tone", 0.3), ("dist1_drive", 0.2)])
        .layered(0.5, 180.0)
        .level(-2.7)
}

/// Eighteen saws across the whole room.
fn wide_static() -> Patch {
    new("Wide Static")
        .osc(1, "saw_square", &[("level", 0.85), ("unison", 9.0), ("detune", 0.4), ("spread", 1.0), ("phase_rand", 1.0)])
        .osc(2, "saw_octaves", &[("level", 0.6), ("pos", 0.35), ("unison", 9.0), ("detune", 0.28), ("spread", 1.0), ("phase_rand", 1.0)])
        .filter(1, "Ladder 12", 2600.0, 0.2, &[("drive", 0.2)])
        .dist(1, "Soft clip", 0.35, &[])
        .unit("hyper", &[("rate", 0.9), ("detune", 0.5), ("size", 0.1), ("mix", 0.4)])
        .with("master_width", 0.55)
        .with("master_split_freq", 230.0)
        .song_lfo(1, "2 bars", Curve::sine())
        .mods(&[(Velocity, "filter1_cutoff", 0.06)])
        .scaled(Macro2, Lfo1, &[("filter1_cutoff", -0.55), ("osc2_pos", 0.6)])
        .knob(1, "Open", 0.3, &[("filter1_cutoff", 0.35)])
        .knob(2, "Move", 0.8, &[])
        .knob(3, "Dirt", 0.0, &[("dist1_drive", 0.6)])
        .knob(4, "Detune", 0.0, &[("osc1_detune", 0.5), ("osc2_detune", 0.5)])
        .knob(5, "Width", 0.4, &[("master_width", 0.3), ("hyper_mix", 0.3)])
        .wheel(&[("filter1_cutoff", -0.35)])
        .thin(2)
        .level(-3.7)
}

/// Two notches chase each other through a wall of saws, a third runs the other way.
fn notch_runner() -> Patch {
    new("Notch Runner")
        .with("sub_level", 0.56)
        .osc(1, "reese", &[("level", 0.9), ("unison", 3.0), ("detune", 0.14), ("spread", 0.8)])
        .osc(2, "saw_square", &[("level", 0.5), ("octave", 1.0), ("unison", 2.0), ("detune", 0.16)])
        .filter(1, "Notch", 260.0, 0.1, &[("drive", 0.3)])
        .filter(2, "Notch", 700.0, 0.1, &[])
        .serial()
        .song_lfo(1, "2 bars", Curve::saw_up())
        .song_lfo(2, "1/1", Curve::sine())
        .song_lfo(3, "1/2", Curve::sine())
        .dist(1, "Tube", 0.5, &[])
        .fx_filter("Notch", 2400.0, 0.12, &[])
        .dist(2, "Soft clip", 0.35, &[("tone", -0.2)])
        .unit("squash", &[("depth", 0.35), ("up", 0.6)])
        .mods(&[(Lfo1, "osc1_pos", 1.0)])
        .scaled(Macro1, Lfo2, &[("filter1_cutoff", 0.35), ("fxfilter_cutoff", -0.3)])
        .scaled(Macro1, Lfo3, &[("filter2_cutoff", 0.25)])
        .knob(1, "Run", 0.9, &[])
        .knob(2, "Speed", 0.0, &[("lfo2_rate", 0.3), ("lfo3_rate", 0.3)])
        .knob(3, "Dirt", 0.0, &[("dist1_drive", 0.4), ("dist2_drive", 0.45)])
        .knob(4, "Detune", 0.0, &[("osc1_detune", 0.4), ("osc2_detune", 0.4)])
        .wheel(&[("filter1_cutoff", 0.25), ("filter2_cutoff", 0.25), ("fxfilter_cutoff", 0.15)])
        .layered(0.45, 160.0)
        .all(&[("eq_high_freq", 4500.0), ("eq_high", -9.0)])
        .level(1.0)
}

/// Rises and rises and never arrives.
fn barber_reese() -> Patch {
    new("Endless Stairs")
        .with("sub_level", 0.76)
        .osc(1, "saw_square", &[("level", 0.85), ("unison", 2.0), ("detune", 0.2), ("spread", 0.8)])
        .osc(2, "reese_grit", &[("level", 0.5), ("unison", 2.0), ("detune", 0.12)])
        .filter(1, "Ladder 12", 2400.0, 0.15, &[("drive", 0.3)])
        .song_lfo(1, "1/1", Curve::saw_up())
        .song_lfo(2, "4 bars", Curve::sine())
        .dist(1, "Tube", 0.45, &[])
        // A round in two bars at 174: this sweep knows no beats.
        .phaser("Barber pole", &[("rate", 0.3625), ("depth", 0.9), ("center", 800.0), ("feedback", 0.62), ("mix", 0.65)])
        .unit("squash", &[("depth", 0.4)])
        .mods(&[(Lfo1, "osc2_pos", 1.0), (Lfo2, "filter1_cutoff", -0.12), (Velocity, "filter1_cutoff", 0.05)])
        .knob(1, "Climb", 0.5, &[("phaser_feedback", 0.35), ("phaser_mix", 0.6)])
        .knob(2, "Speed", 0.0, &[("phaser_rate", 0.45)])
        .knob(3, "Dirt", 0.0, &[("dist1_drive", 0.5)])
        .knob(4, "Dark", 0.0, &[("filter1_cutoff", -0.35)])
        .knob(5, "Width", 0.3, &[("master_width", 0.4)])
        .wheel(&[("phaser_rate", 0.3), ("filter1_cutoff", 0.15)])
        .layered(0.5, 185.0)
        .level(-7.0)
}

/// The neuro reese: bounced, notched, driven and bounced again until it is all one block.
fn grid_lock() -> Patch {
    new("Grid Lock")
        .glide(30.0)
        .pick("voice_mode", "Mono")
        .with("sub_level", 0.66)
        .osc(1, "reese", &[("level", 0.95), ("unison", 3.0), ("detune", 0.1), ("spread", 0.6)])
        .osc(2, "reese_grit", &[("level", 0.5), ("unison", 2.0), ("detune", 0.1), ("spread", 0.8)])
        .filter(1, "Notch", 240.0, 0.15, &[("drive", 0.45)])
        .filter(2, "Phaser", 500.0, 0.35, &[("morph", 0.5)])
        .serial()
        .dist(1, "Soft clip", 0.5, &[])
        .fx_filter("Notch", 1900.0, 0.1, &[])
        .dist(2, "Diode", 0.4, &[("tone", -0.1)])
        .unit("squash", &[("depth", 0.55), ("up", 0.7)])
        .song_lfo(1, "1/2", Curve::sine())
        .song_lfo(2, "1/1", Curve::sine())
        .song_lfo(3, "1/1", Curve::saw_up())
        .mods(&[(Lfo3, "osc1_pos", 1.0), (Lfo3, "osc2_pos", 1.0)])
        .scaled(Macro1, Lfo1, &[("filter1_cutoff", 0.28), ("eq_mid", 0.14)])
        .scaled(Macro1, Lfo2, &[("filter2_cutoff", 0.3), ("fxfilter_cutoff", -0.28)])
        .knob(1, "Move", 0.9, &[])
        .knob(2, "Speed", 0.0, &[("lfo1_rate", 0.4), ("lfo2_rate", 0.4)])
        .knob(3, "Dirt", 0.0, &[("dist1_drive", 0.35), ("dist2_drive", 0.4)])
        .knob(4, "Detune", 0.0, &[("osc1_detune", 0.35), ("osc2_detune", 0.35)])
        .knob(5, "Width", 0.3, &[("master_width", 0.45)])
        .wheel(&[("filter2_cutoff", 0.3), ("fxfilter_cutoff", 0.2)])
        .layered(0.5, 175.0)
        .all(&[("eq_mid_freq", 900.0), ("eq_mid", -2.0), ("eq_mid_q", 0.7), ("eq_high", -9.0)])
        .level(-2.6)
}

/// Made for a chopped break: the filter tears open behind every hit, a sampler with too few bits
/// holds it down.
fn break_tear() -> Patch {
    new("Break Tear")
        .pick("voice_mode", "Mono")
        .glide(55.0)
        .with("sub_level", 0.62)
        .osc(1, "saw_square", &[("level", 0.9), ("unison", 2.0), ("detune", 0.42), ("spread", 0.45)])
        .osc(2, "pwm", &[("level", 0.7), ("pos", 0.3), ("pitch", 0.1)])
        .filter(1, "Scream", 260.0, 0.3, &[("drive", 0.55), ("key", 0.4), ("morph", 0.3)])
        .env(2, 95.0, 330.0, 0.25, 60.0)
        .env(3, 0.5, 45.0, 0.0, 30.0)
        .song_lfo(1, "1/2", Curve::triangle())
        .note_lfo(2, "1/8T", Curve::saw_down())
        .dist(1, "Hard clip", 0.5, &[("lowcut", 80.0)])
        // The clipper is always wide open, so what tears is a second filter behind it.
        .fx_filter("Ladder 24", 500.0, 0.35, &[("drive", 0.4), ("morph", 0.3)])
        .dist(2, "Downsample", 0.12, &[("mix", 0.35)])
        .mods(&[(Lfo1, "osc2_pos", 0.5), (Env3, "fxfilter_cutoff", 0.25), (Velocity, "filter1_cutoff", 0.08)])
        .scaled(Macro1, Env2, &[("filter1_cutoff", 0.35), ("fxfilter_cutoff", 0.45), ("osc1_pitch", 0.02)])
        .scaled(Macro1, Lfo2, &[("fxfilter_cutoff", 0.08)])
        .knob(1, "Tear", 0.8, &[])
        .knob(2, "Open", 0.0, &[("fxfilter_cutoff", 0.25), ("filter1_cutoff", 0.1)])
        .knob(3, "Dirt", 0.0, &[("filter1_drive", 0.3), ("dist1_drive", 0.35)])
        .knob(4, "Sampler", 0.0, &[("dist2_mix", 0.5), ("dist2_drive", 0.2)])
        .knob(5, "Detune", 0.0, &[("osc1_detune", 0.35)])
        .wheel(&[("fxfilter_cutoff", 0.35), ("dist1_drive", 0.2)])
        .layered(0.45, 140.0)
        .level(-1.4)
}

/// Mid bass from the west: one fat valve amp, everything between 150 and 900 Hz, no manners.
fn harbour_grit() -> Patch {
    new("Harbour Grit")
        .pick("voice_mode", "Mono")
        .glide(35.0)
        .with("sub_level", 0.62)
        .osc(1, "saw_square", &[("level", 0.95), ("pos", 0.55), ("unison", 2.0), ("detune", 0.12), ("spread", 0.4)])
        .osc(2, "saw_square", &[("level", 0.6), ("octave", 1.0), ("pitch", 0.06)])
        .filter(1, "Ladder 24", 420.0, 0.28, &[("drive", 0.65), ("key", 0.6), ("morph", 0.3)])
        .env(2, 0.5, 190.0, 0.3, 50.0)
        .song_lfo(1, "1/4", Curve::sine())
        .dist(1, "Tube", 0.7, &[])
        .fx_filter("Ladder 24", 620.0, 0.3, &[("drive", 0.4), ("morph", 0.3)])
        .dist(2, "Soft clip", 0.3, &[("tone", -0.2)])
        .mods(&[(Velocity, "filter1_cutoff", 0.1)])
        .scaled(Macro1, Env2, &[("filter1_cutoff", 0.2), ("fxfilter_cutoff", 0.3)])
        .scaled(Macro4, Lfo1, &[("fxfilter_cutoff", 0.32), ("osc1_pos", 0.45), ("filter1_reso", 0.2)])
        .knob(1, "Bite", 0.7, &[])
        .knob(2, "Open", 0.0, &[("fxfilter_cutoff", 0.25), ("dist2_tone", 0.3)])
        .knob(3, "Dirt", 0.0, &[("dist2_drive", 0.5), ("filter1_drive", 0.3)])
        .knob(4, "Sway", 0.75, &[])
        .knob(5, "Length", 0.6, &[("env2_sustain", 0.4), ("env2_decay", 0.12)])
        .wheel(&[("fxfilter_cutoff", 0.3), ("dist2_tone", 0.35)])
        .layered(0.65, 200.0)
        .all(&[("eq_mid_freq", 450.0), ("eq_mid", 3.0), ("eq_mid_q", 0.7)])
        .level(-2.2)
}
