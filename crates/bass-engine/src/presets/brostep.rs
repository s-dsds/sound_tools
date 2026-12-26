//! Brostep: mouths, robots, power tools. Everything loud, everything moving.

use super::{base, shape};
use crate::patch::{Curve, Patch, Source::*, WobbleShape::*};

pub fn all() -> Vec<Patch> {
    vec![
        yoi(), big_yah(), robot_argument(), drain_monster(), metal_jaw(), inhale(), vowel_cannon(), revving(), screech(),
        tear_out(), machine_gun(), girder(), lumberjack(), dial_up(), dive_bomb(), laser_spitter(),
    ]
}

/// Loud mids: the squash is part of the sound.
fn new(name: &str) -> Patch {
    base(name, "Brostep").unit("squash", &[("depth", 0.7)])
}

/// The word itself, slow, quick, and stuttered.
fn yoi() -> Patch {
    new("Yoi")
        .osc(1, "yoi", &[("level", 0.95), ("unison", 3.0), ("detune", 0.1)])
        .fm(1, "Phase", "Sub", 0.0)
        .filter(1, "Ladder 12", 700.0, 0.2, &[("drive", 0.4)])
        // A mouth has two formants: this one runs ahead of the other.
        .filter(2, "Peak", 900.0, 0.5, &[])
        .serial()
        .dist(1, "Soft clip", 0.3, &[])
        .fx_filter("Vowel", 800.0, 0.45, &[("mix", 0.22)])
        .lane(&[("1/4", "1/4", Mouth, 0.0, 1.0), ("1/4", "1/8", Mouth, 0.0, 1.0), ("1/2", "1/8T", Mouth, 0.0, 0.9)])
        .with("wobble_smooth", 0.2)
        .mods(&[(Velocity, "filter1_cutoff", 0.05)])
        .scaled(Macro1, Wobble, &[("osc1_pos", 1.0), ("filter1_cutoff", 0.3), ("filter2_cutoff", 0.22), ("fxfilter_morph", 0.7), ("osc1_fm", 0.05)])
        .knob(1, "Yoi", 0.95, &[])
        .knob(2, "Bite", 0.0, &[("osc1_fm", 0.35)])
        .knob(3, "Dirt", 0.0, &[("dist1_drive", 0.45), ("squash_depth", 0.3)])
        .knob(4, "Formant", 0.5, &[("fxfilter_cutoff", 0.24), ("fxfilter_mix", 0.2)])
        .with("fxfilter_cutoff", 350.0)
        .knob(5, "Width", 0.2, &[("osc1_detune", 0.3), ("master_width", 0.4)])
        .lane_speed(6)
        .wheel(&[("osc1_fm", 0.3)])
        .sub_owns_lows()
        .level(-4.6)
}

/// The jaw drops on the beat and slams shut.
fn big_yah() -> Patch {
    new("Big Yah")
        .osc(1, "yah", &[("level", 0.95), ("unison", 3.0), ("detune", 0.12)])
        .osc(2, "bark", &[("level", 0.6), ("octave", 1.0), ("unison", 2.0), ("detune", 0.1)])
        .filter(1, "Ladder 12", 420.0, 0.35, &[("drive", 0.45)])
        .dist(1, "Hard clip", 0.45, &[])
        .lane(&[("1/4.", "1/4.", Down, 0.0, 1.0), ("1/8", "1/8", Mouth, 0.0, 0.8), ("1/4", "1/4", Mouth, 0.0, 1.0), ("1/4", "1/8T", Down, 0.0, 1.0)])
        .with("wobble_smooth", 0.35)
        .env(3, 0.5, 80.0, 0.0, 40.0)
        .mods(&[(Env3, "voice_tune", 0.03), (Velocity, "filter1_cutoff", 0.05)])
        .scaled(Macro1, Wobble, &[("osc1_pos", 1.0), ("osc2_pos", 0.32), ("filter1_cutoff", 0.45)])
        .knob(1, "Jaw", 0.95, &[])
        .knob(2, "Pitch", 0.0, &[])
        .scaled(Macro2, Wobble, &[("osc1_pitch", 0.26), ("osc2_pitch", 0.26)])
        .knob(3, "Dirt", 0.0, &[("dist1_drive", 0.45)])
        .knob(4, "Bright", 0.0, &[("filter1_cutoff", 0.25)])
        .knob(5, "Width", 0.2, &[("osc1_detune", 0.3), ("master_width", 0.4)])
        .lane_speed(6)
        .wheel(&[("filter1_reso", 0.3), ("filter1_cutoff", 0.2)])
        .thin(2)
        .with("env1_attack", 5.0)
        .level(-5.8)
}

/// Two robots, one bass, no agreement: one talks on the beat, one in between.
fn robot_argument() -> Patch {
    new("Robot Argument")
        .osc(1, "robot_talk", &[("level", 0.95), ("unison", 2.0), ("detune", 0.06)])
        .osc(2, "small_mouth", &[("level", 0.9), ("octave", 1.0)])
        .send("osc2", "Filter 2")
        .filter(1, "Peak", 900.0, 0.4, &[("drive", 0.35)])
        .filter(2, "Band 12", 1500.0, 0.3, &[("drive", 0.4)])
        .steps("1/16", 0.35, &[0.05, 0.3, 0.45, 0.2, 0.7, 0.55, 0.9, 1.0, 0.1, 0.8, 0.35, 0.6, 0.15, 0.95, 0.5, 0.75])
        .song_lfo(1, "1/2", Curve::square())
        .song_lfo(2, "1/1", Curve::triangle())
        .dist(1, "Tube", 0.5, &[])
        .dist(2, "Bitcrush", 0.3, &[("mix", 0.35)])
        .unit("shifter", &[("shift", 30.0), ("mix", 0.2)])
        .mods(&[(Lfo1, "filter1_level", 0.18), (Lfo1, "filter2_level", -0.38), (Lfo2, "shifter_shift", 0.06)])
        .with("filter1_level", -5.0)
        .with("filter2_level", 4.0)
        .scaled(Macro1, Steps, &[("osc1_pos", 1.0), ("osc2_pos", 1.0), ("filter1_cutoff", 0.15)])
        .knob(1, "Speech", 0.95, &[])
        .knob(2, "Speed", 0.0, &[("seq_rate", 0.2)])
        .knob(3, "Dirt", 0.0, &[("dist1_drive", 0.45), ("dist2_mix", 0.4)])
        .knob(4, "Circuit", 0.15, &[("shifter_mix", 0.6), ("shifter_shift", 0.08)])
        .wheel(&[("seq_rate", 0.2)])
        .level(-6.1)
}

/// Lives in the plumbing. Gurgles when fed.
fn drain_monster() -> Patch {
    new("Drain Monster")
        .osc(1, "gargle", &[("level", 0.95), ("unison", 2.0), ("detune", 0.1)])
        .osc(2, "monster", &[("level", 0.7), ("unison", 2.0), ("detune", 0.08)])
        .filter(1, "Vowel", 500.0, 0.5, &[("mix", 0.55)])
        .filter(2, "Ladder 24", 700.0, 0.4, &[("drive", 0.5)])
        .serial()
        .lane(&[("1/2", "1/2", Up, 0.0, 0.7), ("1/4", "1/4", Down, 0.1, 1.0), ("1/4", "1/8T", Triangle, 0.2, 0.9)])
        .song_lfo(1, "1/4.", Curve::sine())
        .dist(1, "Diode", 0.3, &[("bias", 0.2)])
        .with("chaos_rate", 9.0)
        .mods(&[(Chaos, "filter2_cutoff", 0.03)])
        .scaled(Macro1, Wobble, &[("osc1_pos", 1.0), ("osc2_pos", 0.9), ("filter2_cutoff", 0.38)])
        .scaled(Macro1, Lfo1, &[("filter1_morph", 0.8)])
        .knob(1, "Gurgle", 0.95, &[])
        .knob(2, "Size", 0.4, &[("filter1_cutoff", -0.12), ("osc2_level", 0.2)])
        .knob(3, "Dirt", 0.0, &[("dist1_drive", 0.45)])
        .knob(4, "Bubbles", 0.1, &[])
        .scaled(Macro4, Chaos, &[("osc1_pos", 0.35), ("osc1_pitch", 0.12)])
        .lane_speed(5)
        .wheel(&[("filter2_cutoff", 0.2), ("filter2_reso", 0.3)])
        .level(-5.1)
}

/// A gap in a wall of steel, opening and closing.
fn metal_jaw() -> Patch {
    new("Metal Jaw")
        .osc(1, "jaw", &[("level", 0.95), ("unison", 3.0), ("detune", 0.1)])
        .osc(2, "clang", &[("level", 0.3), ("unison", 2.0), ("detune", 0.12)])
        .fm(1, "Phase", "Osc 2", 0.0)
        .filter(1, "Ladder 24", 420.0, 0.45, &[("drive", 0.4), ("morph", 0.4)])
        .lane(&[("1/8.", "1/8.", Triangle, 0.0, 1.0), ("1/8.", "1/8.", Triangle, 0.0, 0.8), ("1/8", "1/8", Down, 0.0, 1.0), ("1/4", "1/16", Triangle, 0.1, 0.9), ("1/4", "1/4", Up, 0.0, 1.0)])
        .with("wobble_smooth", 0.2)
        .dist(1, "Soft clip", 0.4, &[])
        .mods(&[(Velocity, "osc1_fm", 0.03)])
        .scaled(Macro1, Wobble, &[("osc1_pos", 1.0), ("osc2_pos", 0.7), ("filter1_cutoff", 0.45)])
        .knob(1, "Chew", 0.95, &[])
        .knob(2, "Metal", 0.1, &[("osc1_fm", 0.45), ("osc2_level", 0.3)])
        .knob(3, "Dirt", 0.0, &[("dist1_drive", 0.4), ("filter1_drive", 0.3)])
        .knob(4, "Howl", 0.0, &[("filter1_reso", 0.4)])
        .knob(5, "Width", 0.2, &[("osc1_detune", 0.3), ("master_width", 0.4)])
        .lane_speed(6)
        .wheel(&[("osc1_fm", 0.35)])
        .thin(2)
        .level(-4.2)
}

/// Growls backwards: everything is sucked up into the beat.
fn inhale() -> Patch {
    new("Inhale")
        .osc(1, "yeow", &[("level", 0.95), ("unison", 3.0), ("detune", 0.12)])
        .osc(2, "sync_saw", &[("level", 0.5), ("unison", 3.0), ("detune", 0.2)])
        .noise("White", "Effects", &[("level", 0.0), ("color", 0.3)])
        .filter(1, "Ladder 24", 160.0, 0.5, &[("drive", 0.45)])
        .lane(&[("1/4", "1/4", Up, 0.0, 1.0), ("1/4", "1/4", Up, 0.0, 1.0), ("1/4", "1/8", Up, 0.0, 0.8), ("1/4", "1/16", Up, 0.1, 1.0)])
        .dist(1, "Tube", 0.5, &[])
        .unit("reverb", &[("size", 0.4), ("decay", 1.0), ("lowcut", 400.0), ("duck", 0.6), ("mix", 0.03)])
        .scaled(Macro1, Wobble, &[("osc1_pos", 0.62), ("osc2_pos", 0.9), ("filter1_cutoff", 0.55), ("noise_level", 0.32)])
        .knob(1, "Inhale", 0.95, &[])
        .knob(2, "Rise", 0.25, &[])
        .scaled(Macro2, Wobble, &[("osc1_pitch", 0.5), ("osc2_pitch", 0.5)])
        .knob(3, "Dirt", 0.0, &[("dist1_drive", 0.45)])
        .knob(4, "Lungs", 0.0, &[("filter1_cutoff", 0.2), ("filter1_reso", 0.3)])
        .knob(5, "Space", 0.0, &[("reverb_mix", 0.55)])
        .lane_speed(6)
        .wheel(&[("filter1_reso", 0.3), ("filter1_cutoff", 0.15)])
        .thin(2)
        .level(-5.2)
}

/// A, E, I, O, U, fired one at a time.
fn vowel_cannon() -> Patch {
    new("Vowel Cannon")
        .osc(1, "vowels", &[("level", 1.0), ("unison", 2.0), ("detune", 0.08)])
        .fm(1, "Phase", "Osc 2", 0.05)
        .osc(2, "saw_square", &[("level", 0.4), ("unison", 3.0), ("detune", 0.16)])
        .filter(1, "Ladder 12", 700.0, 0.3, &[("drive", 0.5)])
        .steps("1/8", 0.12, &[0.0, 0.5, 0.25, 1.0, 0.75, 0.0, 0.5, 0.3])
        .song_lfo(1, "1/8", Curve::saw_down())
        .with("lfo1_smooth", 0.08)
        .song_lfo(2, "1/16", Curve::saw_down())
        .dist(1, "Hard clip", 0.45, &[])
        .fx_filter("Peak", 1500.0, 0.3, &[])
        .mods(&[(Steps, "fxfilter_cutoff", 0.16), (Velocity, "osc1_fm", 0.05)])
        .scaled(Macro1, Steps, &[("osc1_pos", 1.0)])
        .scaled(Macro2, Lfo1, &[("filter1_cutoff", 0.4), ("filter1_level", 0.2)])
        .knob(1, "Vowels", 1.0, &[])
        .knob(2, "Cannon", 0.8, &[])
        .knob(3, "Dirt", 0.0, &[("dist1_drive", 0.45), ("osc1_fm", 0.2)])
        .knob(4, "Slur", 0.0, &[("seq_smooth", 0.85)])
        .knob(5, "Width", 0.2, &[("osc1_detune", 0.35), ("master_width", 0.4)])
        .wheel(&[("osc1_fm", 0.35)])
        .thin(2)
        .with("env1_attack", 5.0)
        .level(-5.3)
}

/// An engine at a red light, and then it is green.
fn revving() -> Patch {
    new("Revving")
        .osc(1, "rrr", &[("level", 0.95), ("unison", 2.0), ("detune", 0.08)])
        .osc(2, "chainsaw", &[("level", 0.6), ("unison", 2.0), ("detune", 0.14)])
        .filter(1, "Ladder 12", 800.0, 0.35, &[("drive", 0.5)])
        .song_lfo(1, "1/1", shape(&[(0.0, 0.0, 0.3), (0.22, 0.55, 0.0), (0.25, 0.15, 0.3), (0.47, 0.75, 0.0), (0.5, 0.2, -0.3), (0.97, 1.0, 0.0), (1.0, 0.0, 0.0)]))
        .song_lfo(2, "1/16T", Curve::sine())
        .dist(1, "Tube", 0.55, &[])
        .unit("hyper", &[("mix", 0.25)])
        .scaled(Macro1, Lfo1, &[("osc1_pos", 0.95), ("osc2_pos", 0.9), ("filter1_cutoff", 0.32), ("osc1_pitch", 0.15), ("osc2_pitch", 0.15)])
        .scaled(Macro2, Lfo2, &[("filter1_cutoff", 0.25)])
        .knob(1, "Throttle", 0.9, &[])
        .knob(2, "Idle", 0.35, &[])
        .knob(3, "Dirt", 0.0, &[("dist1_drive", 0.4)])
        .knob(4, "Speed", 0.0, &[("lfo1_rate", 0.3)])
        .knob(5, "Width", 0.2, &[("hyper_mix", 0.5), ("master_width", 0.3)])
        .wheel(&[("osc1_pitch", 0.15), ("osc2_pitch", 0.15), ("filter1_cutoff", 0.15)])
        .thin(2)
        .level(-4.8)
}

/// Fingernails, tuned.
fn screech() -> Patch {
    new("Screech")
        .osc(1, "screech", &[("level", 0.9), ("octave", 1.0), ("unison", 5.0), ("detune", 0.22)])
        .warp(1, "Sync", 0.12)
        .filter(1, "Scream", 1500.0, 0.55, &[("drive", 0.3)])
        .dist(1, "Hard clip", 0.45, &[])
        .unit("reverb", &[("decay", 1.2), ("lowcut", 400.0), ("duck", 0.6), ("mix", 0.03)])
        .env(2, 0.5, 260.0, 0.0, 80.0)
        .lane(&[("1/4", "1/4", Down, 0.0, 1.0), ("1/4", "1/8T", Triangle, 0.1, 0.9), ("1/4", "1/8", Mouth, 0.0, 1.0), ("1/4", "1/16", Triangle, 0.2, 1.0)])
        .mods(&[(Env2, "osc1_warp", 0.3), (Env2, "filter1_cutoff", 0.12)])
        .scaled(Macro1, Wobble, &[("osc1_pos", 0.9), ("filter1_cutoff", 0.18), ("osc1_warp", 0.15)])
        .knob(1, "Claw", 0.9, &[])
        .knob(2, "Dive", 0.0, &[])
        .scaled(Macro2, Env2, &[("voice_tune", 0.25)])
        .knob(3, "Dirt", 0.0, &[("dist1_drive", 0.45)])
        .knob(4, "Howl", 0.3, &[("filter1_reso", 0.4)])
        .knob(5, "Space", 0.0, &[("reverb_mix", 0.55), ("reverb_decay", 0.15)])
        .lane_speed(6)
        .wheel(&[("osc1_warp", 0.35)])
        .with("env1_attack", 5.0)
        .with("squash_up", 0.5)
        .level(-7.3)
}

/// Rips the speaker cone off and shakes it.
fn tear_out() -> Patch {
    new("Tear Out")
        .osc(1, "tear", &[("level", 0.95), ("unison", 4.0), ("detune", 0.16)])
        .osc(2, "sine_saw", &[("level", 0.0), ("pos", 0.5), ("octave", 1.0)])
        .fm(1, "Phase", "Osc 2", 0.04)
        .filter(1, "Scream", 170.0, 0.4, &[("drive", 0.55), ("morph", 0.4)])
        .filter(2, "Comb +", 240.0, 0.45, &[("mix", 0.35)])
        .serial()
        .lane(&[("1/8", "1/8", Down, 0.0, 1.0), ("1/8", "1/16", Down, 0.0, 0.8), ("1/4", "1/4", Triangle, 0.0, 1.0), ("1/8", "1/8", Closed, 0.0, 0.0), ("1/8", "1/32", Down, 0.1, 1.0), ("1/4", "1/8T", Down, 0.0, 1.0)])
        .dist(1, "Foldback", 0.2, &[("mix", 0.45)])
        .dist(2, "Hard clip", 0.25, &[])
        .unit("eq", &[("mid_freq", 400.0), ("mid", -3.0), ("high", 2.0)])
        .scaled(Macro1, Wobble, &[("osc1_pos", 1.0), ("filter1_cutoff", 0.58), ("osc1_fm", 0.22), ("filter2_cutoff", 0.2)])
        .knob(1, "Rip", 0.95, &[])
        .knob(2, "Shred", 0.0, &[("osc1_fm", 0.45)])
        .knob(3, "Dirt", 0.0, &[("dist1_drive", 0.4), ("dist2_drive", 0.4)])
        .knob(4, "Body", 0.4, &[("eq_mid", 0.4)])
        .knob(5, "Width", 0.2, &[("osc1_detune", 0.3), ("master_width", 0.4)])
        .lane_speed(6)
        .wheel(&[("osc1_fm", 0.35)])
        .sub_owns_lows()
        .with("env1_attack", 5.0)
        .with("squash_up", 0.5)
        .level(-6.0)
}

/// Bursts of thirty-seconds with time to reload.
fn machine_gun() -> Patch {
    new("Machine Gun")
        .with("sub_level", 0.62)
        .osc(1, "bark", &[("level", 0.0), ("unison", 3.0), ("detune", 0.1)])
        .osc(2, "razor", &[("level", 0.0), ("octave", 1.0), ("unison", 2.0), ("detune", 0.14)])
        .filter(1, "Peak", 1100.0, 0.35, &[("drive", 0.5)])
        .lane(&[
            ("1/4", "1/16", Down, 0.0, 1.0), ("1/8", "1/32", Down, 0.0, 0.9), ("1/8", "1/8", Closed, 0.0, 0.0),
            ("1/4", "1/16T", Down, 0.0, 1.0), ("1/8", "1/16", Down, 0.0, 0.8), ("1/8", "1/32", Down, 0.0, 1.0),
        ])
        .with("wobble_smooth", 0.0)
        .song_lfo(1, "1/1", Curve::saw_up())
        .dist(1, "Hard clip", 0.4, &[])
        .unit("reverb", &[("size", 0.25), ("decay", 0.6), ("lowcut", 400.0), ("duck", 0.6), ("mix", 0.03)])
        .mods(&[(Wobble, "osc1_level", 0.95), (Wobble, "osc2_level", 0.75), (Lfo1, "osc1_pos", 0.8), (Wobble, "osc1_pos", 0.2), (Lfo1, "filter1_cutoff", 0.15)])
        .scaled(Macro1, Wobble, &[("osc1_pitch", 0.35), ("filter1_cutoff", 0.2)])
        .knob(1, "Recoil", 0.3, &[])
        .knob(2, "Calibre", 0.5, &[("osc2_level", -0.4), ("filter1_cutoff", -0.12)])
        .knob(3, "Dirt", 0.0, &[("dist1_drive", 0.5)])
        .knob(4, "Hold", 0.0, &[("osc1_level", 0.7), ("osc2_level", 0.4)])
        .knob(5, "Space", 0.0, &[("reverb_mix", 0.55), ("reverb_size", 0.3)])
        .wheel(&[("osc1_pos", 0.4), ("filter1_cutoff", 0.2)])
        .with("env1_attack", 5.0)
        .with("squash_up", 0.5)
        .level(-5.1)
}

/// Construction site FM: beams hit with other beams.
fn girder() -> Patch {
    new("Girder")
        .osc(1, "sine_saw", &[("level", 0.95), ("pos", 0.05), ("unison", 2.0), ("detune", 0.08)])
        .osc(2, "bell_fm", &[("level", 0.5), ("pitch", 0.0)])
        .osc(3, "sine_square", &[("level", 0.0), ("octave", 2.0), ("pitch", 1.0)])
        .fm(1, "Phase", "Osc 2", 0.05)
        .fm(2, "Phase", "Osc 3", 0.0)
        .filter(1, "High 12", 180.0, 0.1, &[])
        .filter(2, "Ladder 12", 500.0, 0.4, &[("drive", 0.4)])
        .serial()
        .steps("1/8.", 0.0, &[1.0, 0.45, 0.8, 0.2, 0.65, 0.9])
        .song_lfo(1, "1/8.", Curve::saw_down())
        .dist(1, "Tube", 0.35, &[])
        .unit("reverb", &[("size", 0.3), ("decay", 0.9), ("damp", 0.2), ("lowcut", 400.0), ("duck", 0.6), ("mix", 0.03)])
        .mods(&[(Steps, "osc2_pos", 0.7), (Steps, "osc3_pitch", 0.15), (Velocity, "osc1_fm", 0.05)])
        .scaled(Macro1, Lfo1, &[("osc1_fm", 0.34), ("filter2_cutoff", 0.45), ("osc2_fm", 0.08)])
        .knob(1, "Strike", 0.9, &[])
        .knob(2, "Alloy", 0.0, &[("osc2_pitch", 0.25), ("osc3_pitch", 0.2)])
        .knob(3, "Dirt", 0.0, &[("dist1_drive", 0.5)])
        .knob(4, "Speed", 0.0, &[("lfo1_rate", 0.35), ("seq_rate", 0.35)])
        .knob(5, "Space", 0.0, &[("reverb_mix", 0.55)])
        .wheel(&[("osc1_fm", 0.35)])
        .with("env1_attack", 5.0)
        .with("squash_up", 0.5)
        .level(-4.4)
}

/// Eleven teeth per turn, and a motor that labours in the wood.
fn lumberjack() -> Patch {
    new("Lumberjack")
        .osc(1, "chainsaw", &[("level", 0.95), ("unison", 3.0), ("detune", 0.18)])
        .osc(2, "scrape", &[("level", 0.5), ("unison", 2.0), ("detune", 0.2)])
        .osc(3, "saw_square", &[("level", 0.5), ("pos", 0.3), ("unison", 3.0), ("detune", 0.2)])
        .send("osc3", "Filter 2")
        .fm(1, "AM", "Osc 2", 0.3)
        .filter(1, "Band 12", 700.0, 0.35, &[("drive", 0.5), ("mix", 0.85)])
        .song_lfo(1, "1/2", shape(&[(0.0, 0.0, 0.5), (0.18, 0.9, 0.0), (0.5, 0.55, 0.0), (0.56, 1.0, 0.0), (0.85, 0.6, 0.4), (1.0, 0.0, 0.0)]))
        .free_lfo(2, 23.0, Curve::triangle())
        .dist(1, "Hard clip", 0.5, &[])
        .dist(2, "Tube", 0.3, &[])
        .scaled(Macro1, Lfo1, &[("osc1_pos", 0.9), ("filter1_cutoff", 0.35), ("osc2_pos", 0.8), ("osc1_pitch", 0.12), ("osc3_pitch", 0.12)])
        .scaled(Macro2, Lfo2, &[("osc1_pitch", 0.06), ("filter1_cutoff", 0.18)])
        .knob(1, "Cut", 0.9, &[])
        .knob(2, "Rattle", 0.4, &[("lfo2_hz", 0.1)])
        .knob(3, "Dirt", 0.0, &[("dist1_drive", 0.4), ("dist2_drive", 0.4)])
        .knob(4, "Speed", 0.0, &[("lfo1_rate", 0.35)])
        .knob(5, "Width", 0.2, &[("osc1_detune", 0.3), ("master_width", 0.4)])
        .wheel(&[("osc1_pitch", 0.15), ("filter1_cutoff", 0.15)])
        .thin(2)
        .with("env1_attack", 5.0)
        .level(-6.8)
}

/// Two machines agree on a speed. It takes them all night.
fn dial_up() -> Patch {
    new("Dial Up")
        .osc(1, "patterns", &[("level", 0.95), ("unison", 2.0), ("detune", 0.05)])
        .warp(1, "Formant", 0.35)
        .osc(2, "bits", &[("level", 0.6), ("octave", 1.0), ("pos", 0.6)])
        .filter(1, "Band 12", 1200.0, 0.3, &[("mix", 0.8)])
        .steps("1/16", 0.0, &[0.1, 0.7, 0.3, 0.9, 0.5, 0.5, 0.0, 1.0, 0.2, 0.8, 0.6, 0.1, 0.95, 0.4, 0.75, 0.0])
        .song_lfo(1, "1/1", Curve::triangle())
        .dist(1, "Bitcrush", 0.4, &[("mix", 0.6)])
        .dist(2, "Tube", 0.45, &[])
        .unit("delay", &[("time", 13.0), ("feedback", 0.3), ("pingpong", 1.0), ("tone", 0.3), ("mix", 0.14)])
        .mods(&[(Lfo1, "osc1_pos", 0.6)])
        .scaled(Macro1, Steps, &[("osc1_warp", 0.6), ("osc2_pos", 0.6), ("filter1_cutoff", 0.25)])
        .knob(1, "Baud", 0.9, &[])
        .knob(2, "Speed", 0.0, &[("seq_rate", 0.25)])
        .knob(3, "Dirt", 0.0, &[("dist1_mix", 0.4), ("dist1_drive", 0.35), ("dist2_drive", 0.3)])
        .knob(4, "Glide", 0.0, &[("seq_smooth", 0.9)])
        .knob(5, "Echo", 0.1, &[("delay_mix", 0.55)])
        .wheel(&[("osc1_warp", 0.35)])
        .level(-5.5)
}

/// Starts in the clouds and lands on the drop, on every note.
fn dive_bomb() -> Patch {
    new("Dive Bomb")
        .osc(1, "scream", &[("level", 0.9), ("unison", 5.0), ("detune", 0.2)])
        .osc(2, "saw_square", &[("level", 0.65), ("unison", 3.0), ("detune", 0.2)])
        .warp(2, "Sync", 0.1)
        .send("sub", "Clean")
        .filter(1, "Ladder 12", 1500.0, 0.35, &[("drive", 0.5)])
        .env(2, 0.5, 620.0, 0.0, 120.0)
        .with("env2_curve", 0.2)
        .lane(&[("1/1", "1/8", Mouth, 0.0, 1.0), ("1/2", "1/8T", Down, 0.0, 1.0), ("1/2", "1/16", Triangle, 0.0, 1.0)])
        .dist(1, "Hard clip", 0.45, &[])
        .unit("reverb", &[("size", 0.5), ("decay", 1.4), ("lowcut", 400.0), ("duck", 0.6), ("mix", 0.03)])
        .scaled(Macro1, Env2, &[("osc1_pitch", 1.0), ("osc2_pitch", 1.0), ("osc2_warp", 0.5)])
        .scaled(Macro2, Wobble, &[("osc1_pos", 0.9), ("osc2_warp", 0.4), ("filter1_cutoff", 0.25)])
        .knob(1, "Dive", 0.9, &[])
        .knob(2, "Crash", 0.55, &[])
        .knob(3, "Dirt", 0.0, &[("dist1_drive", 0.45)])
        .knob(4, "Length", 0.4, &[("env2_decay", 0.25)])
        .knob(5, "Space", 0.0, &[("reverb_mix", 0.55), ("reverb_decay", 0.2)])
        .wheel(&[("osc2_warp", 0.3), ("filter1_cutoff", 0.15)])
        .level(-6.4)
}

/// Zaps in patterns, each one bent out of the last.
fn laser_spitter() -> Patch {
    new("Laser Spitter")
        .osc(1, "laser", &[("level", 0.95), ("unison", 2.0), ("detune", 0.08)])
        .osc(2, "cz_resonance", &[("level", 0.8), ("unison", 2.0), ("detune", 0.1)])
        .filter(1, "High 12", 160.0, 0.1, &[("drive", 0.4)])
        .lane(&[
            ("1/8", "1/8", Down, 0.0, 1.0), ("1/16", "1/16", Down, 0.0, 0.7), ("1/16", "1/16", Down, 0.0, 0.9), ("1/4", "1/8T", Down, 0.0, 1.0),
            ("1/8", "1/32", Down, 0.2, 0.8), ("1/8", "1/8", Up, 0.0, 1.0), ("1/4", "1/4", Down, 0.0, 1.0),
        ])
        .dist(1, "Soft clip", 0.45, &[])
        .phaser("Flanger", &[("rate", 0.2), ("depth", 0.6), ("feedback", 0.5), ("mix", 0.12)])
        .unit("delay", &[("time", 10.0), ("feedback", 0.3), ("pingpong", 1.0), ("mix", 0.14)])
        .scaled(Macro1, Wobble, &[("osc2_pos", 0.95), ("osc1_pos", 0.9), ("osc1_pitch", 0.5)])
        .knob(1, "Zap", 0.9, &[])
        .knob(2, "Bend", 0.3, &[])
        .scaled(Macro2, Wobble, &[("osc2_pitch", 0.5)])
        .knob(3, "Dirt", 0.0, &[("dist1_drive", 0.5)])
        .knob(4, "Jet", 0.2, &[("phaser_mix", 0.5), ("phaser_feedback", 0.2)])
        .knob(5, "Echo", 0.1, &[("delay_mix", 0.55)])
        .wheel(&[("osc1_pitch", 0.25), ("osc2_pitch", 0.25)])
        .with("env1_attack", 5.0)
        .with("squash_up", 0.5)
        .level(-4.7)
}
