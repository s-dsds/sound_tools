//! Neuro: basses that talk, tear and turn over at 174. What moves, moves with the beat.

use super::{base, shape};
use crate::patch::{Curve, Patch, Source::*, WobbleShape::*};

pub fn all() -> Vec<Patch> {
    vec![
        neuro(), mouth_drill(), phase_eater(), talking_wire(), tear_sheet(), throat_cutter(), hydraulic(), black_ice(),
        night_shift(),
    ]
}

fn new(name: &str) -> Patch {
    base(name, "Neuro")
}

/// The sound of the genre: reese, metal, notch, phaser filter, two distortions, squash, and a bar
/// of movement that has a rhythm of its own.
fn neuro() -> Patch {
    new("Neuro")
        .osc(1, "reese", &[("level", 0.9), ("unison", 3.0), ("detune", 0.1), ("spread", 0.6)])
        .osc(2, "metal_fm", &[("level", 0.35)])
        .fm(1, "Phase", "Osc 2", 0.12)
        .filter(1, "Notch", 300.0, 0.2, &[("drive", 0.3)])
        .filter(2, "Phaser", 330.0, 0.5, &[("morph", 0.35)])
        .serial()
        .lane(&[
            ("1/4", "1/4", Mouth, 0.0, 1.0), ("1/8", "1/8", Down, 0.0, 0.6), ("1/8", "1/8", Up, 0.0, 0.8),
            ("1/4", "1/8", Mouth, 0.0, 1.0), ("1/4", "1/4", Down, 0.0, 0.9),
        ])
        .with("wobble_smooth", 0.15)
        .song_lfo(1, "1/1", Curve::saw_up())
        .song_lfo(2, "2 bars", Curve::sine())
        .dist(1, "Tube", 0.5, &[])
        .fx_filter("Notch", 1600.0, 0.12, &[])
        .dist(2, "Diode", 0.35, &[])
        .unit("squash", &[("depth", 0.55), ("up", 0.6)])
        .mods(&[(Lfo1, "osc1_pos", 1.0), (Velocity, "osc1_fm", 0.05)])
        .scaled(Macro1, Wobble, &[("filter1_cutoff", 0.35), ("filter2_cutoff", 0.32), ("osc2_pos", 0.6), ("eq_mid", 0.18)])
        .scaled(Macro1, Lfo2, &[("fxfilter_cutoff", 0.2)])
        .knob(1, "Move", 0.9, &[])
        .knob(2, "Growl", 0.2, &[("osc1_fm", 0.4), ("osc2_level", 0.3)])
        .knob(3, "Dirt", 0.0, &[("dist1_drive", 0.4), ("dist2_drive", 0.35)])
        .lane_speed(4)
        .knob(5, "Width", 0.3, &[("master_width", 0.45)])
        .wheel(&[("osc1_fm", 0.3), ("filter2_cutoff", 0.2)])
        .layered(0.5, 150.0)
        .all(&[("eq_mid_freq", 1100.0), ("eq_mid", -4.0), ("eq_mid_q", 0.6), ("eq_high", -10.0)])
        .level(-3.6)
}

/// Every note says "yow", and has an answer ready if you let it finish. The sixteenths are teeth.
fn mouth_drill() -> Patch {
    new("Mouth Drill")
        .osc(1, "yeow", &[("level", 0.95), ("unison", 2.0), ("detune", 0.08), ("spread", 0.6)])
        .osc(2, "fm_growl", &[("level", 0.45), ("unison", 2.0), ("detune", 0.08)])
        .filter(1, "Vowel", 560.0, 0.55, &[("mix", 0.65), ("drive", 0.3)])
        .filter(2, "Ladder 12", 900.0, 0.25, &[("drive", 0.4)])
        .serial()
        .note_lfo(1, "1/2", shape(&[
            (0.0, 0.05, 0.4), (0.16, 1.0, 0.0), (0.24, 0.8, -0.2), (0.45, 0.1, 0.0), (0.55, 0.1, 0.3), (0.68, 0.62, 0.0),
            (0.76, 0.3, 0.0), (0.86, 0.75, 0.0), (1.0, 0.05, 0.0),
        ]))
        .steps("1/16", 0.25, &[0.9, 0.3, 0.0, 0.6, 0.2, 0.8, 0.1, 0.5, 1.0, 0.2, 0.0, 0.7, 0.4, 0.0, 0.8, 0.3])
        .dist(1, "Tube", 0.5, &[])
        .dist(2, "Soft clip", 0.35, &[])
        .unit("squash", &[("depth", 0.55), ("up", 0.6)])
        .scaled(Macro1, Lfo1, &[("osc1_pos", 0.55), ("osc2_pos", 0.6), ("filter1_morph", 0.7), ("filter2_cutoff", 0.22)])
        .scaled(Macro1, Lfo1, &[("eq_mid", 0.2)])
        .scaled(Macro2, Steps, &[("filter2_cutoff", 0.28), ("osc2_pos", 0.5)])
        .knob(1, "Word", 0.95, &[])
        .knob(2, "Teeth", 0.5, &[])
        .knob(3, "Dirt", 0.0, &[("dist1_drive", 0.4), ("dist2_drive", 0.4)])
        .knob(4, "Speed", 0.0, &[("lfo1_rate", 0.35)])
        .knob(5, "Head", 0.5, &[("filter1_cutoff", 0.16)])
        .with("filter1_cutoff", 320.0)
        .wheel(&[("filter1_morph", 0.4), ("filter2_cutoff", 0.2)])
        .layered(0.55, 150.0)
        .all(&[("eq_mid_freq", 1000.0), ("eq_mid", -4.0), ("eq_mid_q", 0.6), ("eq_high", -5.0)])
        .level(-6.0)
}

/// A wall of harmonics eaten by a sharp phaser whose bites change speed.
fn phase_eater() -> Patch {
    new("Phase Eater")
        .osc(1, "reese", &[("level", 0.9), ("unison", 3.0), ("detune", 0.1), ("spread", 0.6)])
        .osc(2, "saw_square", &[("level", 0.55), ("octave", 1.0), ("unison", 2.0), ("detune", 0.14)])
        .filter(1, "Phaser", 190.0, 0.66, &[("morph", 0.35)])
        .lane(&[
            ("1/2", "1/2", Sine, 0.0, 1.0), ("1/4", "1/8", Sine, 0.0, 0.9), ("1/4", "1/4", Up, 0.0, 1.0),
            ("1/2", "1/8", Sine, 0.0, 1.0), ("1/2", "1/4", Down, 0.0, 1.0),
        ])
        .with("wobble_smooth", 0.2)
        .song_lfo(1, "1/1", Curve::saw_up())
        .dist(1, "Soft clip", 0.4, &[])
        .dist(2, "Tube", 0.35, &[])
        .unit("squash", &[("depth", 0.55), ("up", 0.7)])
        .mods(&[(Lfo1, "osc1_pos", 1.0)])
        .scaled(Macro1, Wobble, &[("filter1_cutoff", 0.5), ("eq_mid", 0.12)])
        .knob(1, "Bite", 0.9, &[])
        .knob(2, "Teeth", 0.3, &[("filter1_reso", 0.25), ("filter1_morph", 0.3)])
        .knob(3, "Dirt", 0.0, &[("dist1_drive", 0.4), ("dist2_drive", 0.4)])
        .knob(4, "Width", 0.3, &[("master_width", 0.45), ("osc1_detune", 0.2)])
        .lane_speed(5)
        .wheel(&[("filter1_cutoff", 0.25)])
        .layered(0.5, 165.0)
        .all(&[("eq_mid_freq", 1200.0), ("eq_mid", -2.0), ("eq_mid_q", 0.6), ("eq_high", -8.0)])
        .level(-4.3)
}

/// Someone is inside the cable and has a lot to say.
fn talking_wire() -> Patch {
    new("Talking Wire")
        .osc(1, "robot_talk", &[("level", 0.9), ("unison", 2.0), ("detune", 0.08), ("spread", 0.6)])
        .osc(2, "reese", &[("level", 0.6), ("unison", 2.0), ("detune", 0.12)])
        .filter(1, "Vowel", 800.0, 0.62, &[("mix", 0.75)])
        .send("osc2", "Filter 2")
        .filter(2, "Ladder 12", 900.0, 0.2, &[("drive", 0.4)])
        .song_lfo(1, "1/1", shape(&[
            (0.0, 0.05, 0.2), (0.2, 0.45, 0.0), (0.25, 0.3, 0.0), (0.45, 0.72, -0.2), (0.5, 0.5, 0.0), (0.7, 1.0, 0.3),
            (0.85, 0.65, 0.0), (1.0, 0.05, 0.0),
        ]))
        .song_lfo(2, "1/2", Curve::sine())
        .song_lfo(3, "1/1", Curve::saw_up())
        .dist(1, "Tube", 0.5, &[])
        .unit("squash", &[("depth", 0.6), ("up", 0.7)])
        .mods(&[(Lfo3, "osc2_pos", 1.0)])
        .scaled(Macro1, Lfo1, &[("osc1_pos", 1.0)])
        .scaled(Macro1, Lfo2, &[("filter1_morph", 0.9), ("filter2_cutoff", 0.15)])
        .knob(1, "Talk", 0.95, &[])
        .knob(2, "Speed", 0.0, &[("lfo1_rate", 0.35), ("lfo2_rate", 0.35)])
        .knob(3, "Dirt", 0.0, &[("dist1_drive", 0.4), ("squash_depth", 0.3)])
        .knob(4, "Head", 0.5, &[("filter1_cutoff", 0.22)])
        .with("filter1_cutoff", 370.0)
        .knob(5, "Width", 0.2, &[("osc2_spread", 0.3), ("master_width", 0.4)])
        .wheel(&[("filter1_morph", 0.6), ("osc1_pos", 0.3)])
        .layered(0.6, 150.0)
        .level(-5.3)
}

/// Fabric ripped slowly, then fast, then slowly.
fn tear_sheet() -> Patch {
    new("Tear Sheet")
        .osc(1, "tear", &[("level", 0.9), ("unison", 3.0), ("detune", 0.12), ("spread", 0.6)])
        .warp(1, "Sync", 0.0)
        .osc(2, "reese_grit", &[("level", 0.6), ("unison", 2.0), ("detune", 0.12)])
        .filter(1, "Ladder 24", 420.0, 0.42, &[("drive", 0.5)])
        .song_lfo(1, "1/2", shape(&[
            (0.0, 0.1, 0.6), (0.3, 1.0, 0.0), (0.42, 0.25, 0.0), (0.55, 0.8, 0.2), (0.75, 0.1, 0.0), (1.0, 0.1, 0.0),
        ]))
        .song_lfo(2, "1/1", Curve::sine())
        .dist(1, "Hard clip", 0.45, &[])
        .unit("squash", &[("depth", 0.5), ("up", 0.6)])
        .mods(&[(Lfo2, "osc2_pos", 1.0), (Velocity, "filter1_cutoff", 0.08)])
        .scaled(Macro1, Lfo1, &[("filter1_cutoff", 0.42), ("osc1_warp", 0.38), ("osc1_pos", 0.9), ("eq_mid", 0.12)])
        .knob(1, "Tear", 0.85, &[])
        .knob(2, "Speed", 0.0, &[("lfo1_rate", 0.35)])
        .knob(3, "Dirt", 0.0, &[("dist1_drive", 0.45), ("filter1_drive", 0.4)])
        .knob(4, "Open", 0.0, &[("filter1_cutoff", 0.3)])
        .knob(5, "Width", 0.3, &[("master_width", 0.4)])
        .wheel(&[("osc1_warp", 0.35)])
        .layered(0.55, 150.0)
        .all(&[("eq_mid_freq", 1100.0), ("eq_mid", -2.0), ("eq_mid_q", 0.6)])
        .level(-5.5)
}

/// One whistling resonance swallowed and spat out, a snarl right behind it.
fn throat_cutter() -> Patch {
    new("Throat Cutter")
        .osc(1, "neuro_throat", &[("level", 0.95), ("unison", 3.0), ("detune", 0.08), ("spread", 0.6)])
        .osc(2, "snarl", &[("level", 0.4), ("unison", 2.0), ("detune", 0.1)])
        .fm(1, "Phase", "Sub", 0.0)
        .filter(1, "Ladder 12", 600.0, 0.3, &[("drive", 0.35)])
        .lane(&[
            ("1/4.", "1/4.", Mouth, 0.0, 1.0), ("1/8", "1/8", Down, 0.0, 0.7), ("1/4", "1/8", Sine, 0.05, 0.9),
            ("1/4", "1/16T", Triangle, 0.2, 1.0),
        ])
        .song_lfo(1, "1/2.", Curve::sine())
        .dist(1, "Tube", 0.45, &[])
        .dist(2, "Soft clip", 0.3, &[])
        .unit("squash", &[("depth", 0.55), ("up", 0.7)])
        .mods(&[(Lfo1, "osc2_pos", 0.9), (Velocity, "filter1_cutoff", 0.06)])
        .scaled(Macro1, Wobble, &[("osc1_pos", 0.9), ("filter1_cutoff", 0.33), ("eq_mid", 0.12)])
        .knob(1, "Swallow", 0.9, &[])
        .knob(2, "Snarl", 0.1, &[("osc2_level", 0.4), ("osc1_fm", 0.3)])
        .knob(3, "Dirt", 0.0, &[("dist1_drive", 0.4), ("dist2_drive", 0.4)])
        .knob(4, "Width", 0.2, &[("master_width", 0.4), ("osc1_detune", 0.25)])
        .lane_speed(5)
        .wheel(&[("osc1_fm", 0.35)])
        .layered(0.6, 150.0)
        .all(&[("eq_mid_freq", 1100.0), ("eq_mid", -2.0), ("eq_mid_q", 0.6)])
        .level(-4.5)
}

/// Heavy arms lifting and dropping: the pitch sags with every stroke.
fn hydraulic() -> Patch {
    new("Hydraulic")
        .osc(1, "jaw", &[("level", 0.9), ("unison", 3.0), ("detune", 0.1), ("spread", 0.6)])
        .osc(2, "sine_saw", &[("level", 0.5), ("pos", 0.6)])
        .fm(1, "Phase", "Osc 2", 0.1)
        .filter(1, "Comb -", 262.0, 0.55, &[("morph", 0.3), ("mix", 0.65)])
        .filter(2, "Ladder 12", 2000.0, 0.2, &[("drive", 0.3)])
        .serial()
        .song_lfo(1, "1/2", shape(&[(0.0, 1.0, 0.5), (0.45, 0.0, 0.0), (0.55, 0.0, -0.4), (1.0, 1.0, 0.0)]))
        .song_lfo(2, "1/4", Curve::sine())
        .dist(1, "Soft clip", 0.5, &[])
        .unit("squash", &[("depth", 0.5), ("up", 0.7)])
        .scaled(Macro1, Lfo1, &[("osc1_pos", 0.9), ("filter1_cutoff", 0.3), ("osc1_pitch", 0.1)])
        .scaled(Macro1, Lfo2, &[("osc1_fm", 0.25), ("eq_mid", 0.12)])
        .knob(1, "Stroke", 0.85, &[])
        .knob(2, "Speed", 0.0, &[("lfo1_rate", 0.35), ("lfo2_rate", 0.3)])
        .knob(3, "Dirt", 0.0, &[("dist1_drive", 0.45), ("osc1_fm", 0.2)])
        .knob(4, "Pressure", 0.4, &[("filter1_reso", 0.35), ("filter1_mix", 0.3)])
        .wheel(&[("filter1_cutoff", 0.25)])
        .layered(0.6, 150.0)
        .all(&[("eq_mid_freq", 1000.0), ("eq_mid", -2.0), ("eq_mid_q", 0.6)])
        .level(-3.7)
}

/// Half-time and nearly nothing: a deep note, and a thin metal edge that creeps in while it is held.
fn black_ice() -> Patch {
    new("Black Ice")
        .legato(60.0)
        .osc(1, "sine_fold", &[("level", 0.9), ("pos", 0.12)])
        .osc(2, "metal_fm", &[("level", 0.0), ("octave", 1.0), ("unison", 2.0), ("detune", 0.08), ("spread", 0.8)])
        .fm(1, "Phase", "Sub", 0.12)
        .filter(1, "Ladder 24", 330.0, 0.35, &[("drive", 0.5), ("key", 0.5)])
        .filter(2, "Band 12", 700.0, 0.5, &[])
        .send("osc2", "Filter 2")
        .env(2, 520.0, 1200.0, 0.8, 80.0)
        .with("env2_curve", 0.0)
        .lane(&[
            ("1/2", "1/2", Closed, 0.0, 0.0), ("1/4", "1/8T", Down, 0.0, 0.7), ("1/4", "1/4", Mouth, 0.0, 1.0),
            ("1/4.", "1/4.", Closed, 0.0, 0.0), ("1/8", "1/16", Down, 0.0, 0.8), ("1/2", "1/4", Mouth, 0.0, 0.9),
        ])
        .with("wobble_smooth", 0.2)
        .song_lfo(1, "2 bars", Curve::sine())
        .dist(1, "Tube", 0.5, &[("tone", -0.15)])
        .mods(&[(Lfo1, "osc2_pos", 0.6), (Velocity, "filter1_cutoff", 0.06)])
        .scaled(Macro1, Env2, &[("filter1_cutoff", 0.16), ("osc1_pos", 0.22)])
        .scaled(Macro2, Wobble, &[("filter1_cutoff", 0.3), ("filter2_cutoff", 0.2), ("osc2_level", 0.85)])
        .knob(1, "Creep", 0.7, &[])
        .knob(2, "Ticks", 0.7, &[])
        .knob(3, "Dirt", 0.0, &[("dist1_drive", 0.45), ("osc1_fm", 0.3)])
        .knob(4, "Open", 0.0, &[("filter1_cutoff", 0.3), ("dist1_tone", 0.35)])
        .wheel(&[("filter1_cutoff", 0.25), ("osc1_pos", 0.2)])
        .layered(0.3, 120.0)
        .level(-2.8)
}

/// Restrained: a long dark breath over two bars, with a nervous edge.
fn night_shift() -> Patch {
    new("Night Shift")
        .legato(35.0)
        .osc(1, "reese_phaser", &[("level", 0.9), ("unison", 2.0), ("detune", 0.12), ("spread", 0.7)])
        .osc(2, "monster", &[("level", 0.6), ("unison", 2.0), ("detune", 0.08)])
        .filter(1, "Ladder 24", 480.0, 0.35, &[("drive", 0.45), ("morph", 0.3)])
        .song_lfo(1, "1/1", Curve::saw_up())
        .song_lfo(2, "2 bars", Curve::sine())
        .song_lfo(3, "1/8", Curve::sine())
        .dist(1, "Tube", 0.45, &[("tone", -0.1)])
        .unit("squash", &[("depth", 0.4)])
        .mods(&[(Lfo1, "osc1_pos", 1.0), (Velocity, "filter1_cutoff", 0.06)])
        .scaled(Macro1, Lfo2, &[("osc2_pos", 0.95), ("filter1_cutoff", 0.28)])
        .scaled(Macro2, Lfo3, &[("filter1_cutoff", 0.28)])
        .knob(1, "Breath", 0.8, &[])
        .knob(2, "Nerves", 0.35, &[])
        .knob(3, "Dirt", 0.0, &[("dist1_drive", 0.5), ("dist1_tone", 0.15)])
        .knob(4, "Open", 0.0, &[("filter1_cutoff", 0.3)])
        .knob(5, "Width", 0.2, &[("master_width", 0.45)])
        .wheel(&[("filter1_cutoff", 0.3)])
        .layered(0.5, 150.0)
        .level(-4.4)
}
