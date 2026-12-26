//! Classic dubstep, 2006 to 2010: one filter, one LFO, a dark room and a lot of patience.

use super::{base, shape};
use crate::patch::{Curve, Patch, Source::*, WobbleShape::*};

pub fn all() -> Vec<Patch> {
    vec![
        classic_wobble(), half_step(), triplet_walk(), wub(), hollow_box(), dungeon(), tin_temple(), low_ceremony(), night_bus(),
        slow_lurch(), flutter_step(), oil_drum(), yoy(),
    ]
}

fn new(name: &str) -> Patch {
    base(name, "Classic Dubstep")
}

/// The one everybody knows: quarter notes, then triplets.
fn classic_wobble() -> Patch {
    new("Classic Wobble")
        .osc(1, "saw_square", &[("level", 0.9), ("unison", 3.0), ("detune", 0.15)])
        .osc(2, "saw_square", &[("level", 0.75), ("octave", -1.0), ("pos", 1.0)])
        .osc(3, "saw_square", &[("level", 0.5), ("octave", 1.0), ("pos", 0.4), ("unison", 2.0), ("detune", 0.2)])
        .filter(1, "Ladder 24", 90.0, 0.38, &[("drive", 0.4), ("morph", 0.4)])
        .dist(1, "Tube", 0.45, &[])
        .unit("eq", &[("mid_freq", 1400.0), ("mid", 3.0), ("high", 3.0)])
        .lane(&[("1/2", "1/4", Sine, 0.0, 1.0), ("1/2", "1/8T", Sine, 0.0, 1.0)])
        .mods(&[(Velocity, "filter1_cutoff", 0.05)])
        .scaled(Macro3, Wobble, &[("filter1_cutoff", 0.6)])
        .knob(1, "Brighter", 0.0, &[("filter1_cutoff", 0.25)])
        .knob(2, "Dirt", 0.0, &[("dist1_drive", 0.5)])
        .knob(3, "Depth", 0.95, &[])
        .knob(4, "Resonance", 0.0, &[("filter1_reso", 0.45)])
        .lane_speed(5)
        .wheel(&[("filter1_cutoff", 0.25)])
        .thin(2)
        .level(-4.3)
}

/// A bar that answers itself: long, rest, quick, quicker.
fn half_step() -> Patch {
    new("Half Step")
        .osc(1, "saw_square", &[("level", 0.95), ("pos", 1.0), ("unison", 2.0), ("detune", 0.1)])
        .osc(2, "saw_square", &[("level", 0.6), ("octave", 1.0), ("pos", 0.2), ("unison", 3.0), ("detune", 0.2)])
        .filter(1, "Ladder 24", 85.0, 0.45, &[("drive", 0.5), ("morph", 0.5)])
        .dist(1, "Tube", 0.45, &[])
        .lane(&[
            ("1/4.", "1/4.", Down, 0.0, 1.0), ("1/8", "1/8", Closed, 0.0, 0.0), ("1/4", "1/8T", Sine, 0.0, 1.0), ("1/4", "1/16", Sine, 0.0, 0.85),
            ("1/2", "1/8", Sine, 0.0, 1.0), ("1/4", "1/4", Up, 0.0, 1.0), ("1/4", "1/8T", Down, 0.0, 0.9),
        ])
        .with("wobble_smooth", 0.2)
        .unit("delay", &[("feedback", 0.35), ("tone", -0.2), ("mix", 0.14)])
        .scaled(Macro1, Wobble, &[("filter1_cutoff", 0.62)])
        .knob(1, "Wobble", 0.9, &[])
        .knob(2, "Bright", 0.0, &[("filter1_cutoff", 0.25), ("osc2_level", 0.3)])
        .knob(3, "Dirt", 0.0, &[("dist1_drive", 0.45), ("filter1_drive", 0.35)])
        .knob(4, "Echo", 0.1, &[("delay_mix", 0.5), ("delay_feedback", 0.3)])
        .lane_speed(5)
        .wheel(&[("filter1_cutoff", 0.25)])
        .thin(2)
        .level(-4.7)
}

/// Everything in threes, limping proudly.
fn triplet_walk() -> Patch {
    new("Triplet Walk")
        .osc(1, "saw_octaves", &[("level", 0.95), ("pos", 0.5), ("unison", 2.0), ("detune", 0.12)])
        .osc(2, "pwm", &[("level", 0.7), ("pos", 0.35)])
        .filter(1, "Ladder 12", 100.0, 0.55, &[("drive", 0.4), ("morph", 0.4)])
        .dist(1, "Soft clip", 0.4, &[])
        .lane(&[
            ("1/4T", "1/4T", Sine, 0.0, 1.0), ("1/4T", "1/4T", Sine, 0.0, 0.7), ("1/4T", "1/8T", Sine, 0.0, 1.0),
            ("1/4T", "1/4T", Down, 0.0, 1.0), ("1/4T", "1/8T", Down, 0.0, 0.8), ("1/4T", "1/16T", Sine, 0.0, 1.0),
        ])
        .song_lfo(1, "1/1", Curve::sine())
        .mods(&[(Lfo1, "osc2_pos", 0.4)])
        .scaled(Macro1, Wobble, &[("filter1_cutoff", 0.55), ("osc1_pos", 0.3)])
        .knob(1, "Wobble", 0.9, &[])
        .knob(2, "Bright", 0.0, &[("filter1_cutoff", 0.25)])
        .knob(3, "Dirt", 0.0, &[("dist1_drive", 0.5)])
        .knob(4, "Whistle", 0.0, &[("filter1_reso", 0.35)])
        .lane_speed(5)
        .wheel(&[("filter1_cutoff", 0.25)])
        .thin(2)
        .level(-6.3)
}

/// Round as a ball: a warm mouth opening on every eighth.
fn wub() -> Patch {
    new("Wub")
        .with("sub_level", 0.7)
        .osc(1, "sine_square", &[("level", 1.0), ("pos", 0.55), ("unison", 2.0), ("detune", 0.06)])
        .osc(2, "sine_saw", &[("level", 0.6), ("octave", 1.0), ("pos", 0.35)])
        .filter(1, "Ladder 24", 95.0, 0.5, &[("drive", 0.5), ("morph", 0.7)])
        .dist(1, "Tube", 0.35, &[])
        .unit("eq", &[("mid_freq", 700.0), ("mid", 4.0)])
        .note_lfo(1, "1/8", shape(&[(0.0, 0.0, 0.5), (0.3, 1.0, 0.0), (0.45, 0.95, -0.2), (0.9, 0.0, 0.0), (1.0, 0.0, 0.0)]))
        .with("lfo1_smooth", 0.1)
        .scaled(Macro1, Lfo1, &[("filter1_cutoff", 0.48), ("osc1_pos", 0.3)])
        .knob(1, "Wub", 0.9, &[])
        .knob(2, "Speed", 0.3, &[("lfo1_rate", 0.5)])
        .pick("lfo1_rate", "1/4T")
        .knob(3, "Bright", 0.0, &[("filter1_cutoff", 0.28), ("osc1_pos", 0.3)])
        .knob(4, "Dirt", 0.0, &[("dist1_drive", 0.6)])
        .wheel(&[("lfo1_rate", 0.2)])
        .thin(2)
        .level(-4.7)
}

/// A square wave in a cardboard box, knocking.
fn hollow_box() -> Patch {
    new("Hollow Box")
        .osc(1, "sine_square", &[("level", 1.0), ("pos", 0.95), ("unison", 2.0), ("detune", 0.1)])
        .osc(2, "reese_hollow", &[("level", 0.65), ("octave", 1.0)])
        .filter(1, "Band 12", 170.0, 0.45, &[("drive", 0.5)])
        .lane(&[
            ("1/4", "1/8", Triangle, 0.0, 1.0), ("1/8", "1/8", Closed, 0.0, 0.0), ("1/8", "1/16", Triangle, 0.0, 0.8),
            ("1/4", "1/4", Mouth, 0.0, 1.0), ("1/4", "1/8T", Triangle, 0.0, 0.9),
        ])
        .song_lfo(1, "1/1", Curve::saw_up())
        .dist(1, "Tube", 0.4, &[])
        .unit("reverb", &[("size", 0.3), ("decay", 0.9), ("damp", 0.6), ("lowcut", 400.0), ("duck", 0.6), ("mix", 0.0)])
        .mods(&[(Lfo1, "osc2_pos", 1.0)])
        .scaled(Macro1, Wobble, &[("filter1_cutoff", 0.46)])
        .knob(1, "Wobble", 0.9, &[])
        .knob(2, "Box", 0.25, &[("filter1_reso", 0.4), ("reverb_mix", 0.12)])
        .knob(3, "Dirt", 0.0, &[("dist1_drive", 0.5)])
        .knob(4, "Bright", 0.0, &[("filter1_cutoff", 0.25)])
        .lane_speed(5)
        .wheel(&[("filter1_cutoff", 0.25)])
        .level(-4.9)
}

/// Half a bar per breath, stone walls, nobody home.
fn dungeon() -> Patch {
    new("Dungeon")
        .legato(110.0)
        .with("env1_release", 220.0)
        .osc(1, "reese_dark", &[("level", 0.95), ("unison", 3.0), ("detune", 0.2), ("spread", 1.0)])
        .osc(2, "monster", &[("level", 0.6), ("unison", 2.0), ("detune", 0.1)])
        .filter(1, "Ladder 24", 110.0, 0.5, &[("drive", 0.4), ("morph", 0.4)])
        .song_lfo(1, "1/2", Curve::sine())
        .song_lfo(2, "1/1", Curve::saw_up())
        .song_lfo(3, "4 bars", Curve::sine())
        .dist(1, "Tube", 0.4, &[])
        .unit("delay", &[("time", 7.0), ("feedback", 0.5), ("tone", -0.4), ("pingpong", 0.9), ("mix", 0.2)])
        .unit("reverb", &[("size", 0.9), ("decay", 3.0), ("damp", 0.65), ("lowcut", 400.0), ("duck", 0.7), ("mix", 0.0)])
        .mods(&[(Lfo2, "osc1_pos", 1.0), (Lfo3, "osc2_pos", 0.7)])
        .scaled(Macro1, Lfo1, &[("filter1_cutoff", 0.46)])
        .knob(1, "Breath", 0.9, &[])
        .knob(2, "Speed", 0.0, &[("lfo1_rate", 0.45)])
        .knob(3, "Dirt", 0.0, &[("dist1_drive", 0.5)])
        .knob(4, "Space", 0.4, &[("reverb_mix", 0.15), ("delay_mix", 0.3)])
        .knob(5, "Bright", 0.0, &[("filter1_cutoff", 0.25)])
        .wheel(&[("filter1_cutoff", 0.25)])
        .thin(2)
        .level(-5.2)
}

/// Gongs on a string. The comb moves with the wobble, so the metal bends.
fn tin_temple() -> Patch {
    new("Tin Temple")
        .osc(1, "ring_mod", &[("level", 0.9), ("unison", 2.0), ("detune", 0.08)])
        .osc(2, "saw_square", &[("level", 0.7), ("pos", 0.7), ("unison", 2.0), ("detune", 0.12)])
        .filter(1, "Comb +", 196.0, 0.72, &[("key", 1.0), ("morph", 0.3), ("mix", 0.75)])
        .filter(2, "Ladder 24", 160.0, 0.35, &[("drive", 0.4), ("morph", 0.3)])
        .serial()
        .lane(&[("1/4", "1/4", Down, 0.0, 1.0), ("1/4", "1/8T", Sine, 0.0, 1.0), ("1/4.", "1/8.", Sine, 0.0, 0.9), ("1/8", "1/16", Down, 0.0, 1.0)])
        .song_lfo(1, "2 bars", Curve::triangle())
        .dist(1, "Tube", 0.35, &[])
        .unit("reverb", &[("size", 0.65), ("decay", 2.2), ("damp", 0.3), ("lowcut", 400.0), ("duck", 0.6), ("mix", 0.03)])
        .mods(&[(Lfo1, "filter1_cutoff", 0.1)])
        .scaled(Macro1, Wobble, &[("filter2_cutoff", 0.5), ("osc1_pos", 0.55)])
        .scaled(Macro2, Wobble, &[("filter1_cutoff", 0.16)])
        .knob(1, "Wobble", 0.9, &[])
        .knob(2, "Bend", 0.4, &[])
        .knob(3, "Metal", 0.3, &[("filter1_reso", 0.2), ("filter1_mix", 0.25), ("osc1_pos", 0.3)])
        .knob(4, "Dirt", 0.0, &[("dist1_drive", 0.5)])
        .knob(5, "Space", 0.0, &[("reverb_mix", 0.6)])
        .lane_speed(6)
        .wheel(&[("filter2_cutoff", 0.25)])
        .level(-5.0)
}

/// Meditation on a triplet: warm waves, vinyl dust, distant echoes.
fn low_ceremony() -> Patch {
    new("Low Ceremony")
        .with("sub_level", 0.68)
        .legato(70.0)
        .with("env1_release", 140.0)
        .osc(1, "sine_saw", &[("level", 1.0), ("pos", 0.5), ("unison", 2.0), ("detune", 0.07)])
        .osc(2, "choir", &[("level", 0.18), ("octave", 1.0), ("pitch", 7.0), ("unison", 3.0), ("detune", 0.15), ("spread", 1.0)])
        .send("osc2", "Effects")
        .filter(1, "Ladder 24", 75.0, 0.4, &[("drive", 0.4), ("morph", 0.7)])
        .thin(2)
        .noise("Crackle", "Effects", &[("level", 0.22)])
        .lane(&[("1/2.", "1/8T", Sine, 0.0, 1.0), ("1/4", "1/4", Sine, 0.0, 0.8), ("1/2", "1/4T", Sine, 0.0, 1.0), ("1/2", "1/8T", Sine, 0.0, 0.9)])
        .with("wobble_smooth", 0.35)
        .song_lfo(1, "4 bars", Curve::sine())
        .unit("delay", &[("feedback", 0.55), ("tone", -0.3), ("pingpong", 0.9), ("mix", 0.3)])
        .unit("reverb", &[("size", 0.8), ("decay", 3.5), ("damp", 0.7), ("lowcut", 400.0), ("duck", 0.7), ("mix", 0.0)])
        .mods(&[(Lfo1, "osc2_level", -0.12), (Lfo1, "osc2_pos", 0.8)])
        .scaled(Macro1, Wobble, &[("filter1_cutoff", 0.44)])
        .knob(1, "Wobble", 0.9, &[])
        .knob(2, "Voices", 0.3, &[("osc2_level", 0.4)])
        .knob(3, "Dust", 0.3, &[("noise_level", 0.4)])
        .knob(4, "Bright", 0.0, &[("filter1_cutoff", 0.28)])
        .knob(5, "Space", 0.3, &[("reverb_mix", 0.15), ("delay_mix", 0.3)])
        .lane_speed(6)
        .wheel(&[("filter1_cutoff", 0.25)])
        .level(-4.5)
}

/// An organ of saws on the way home, windows shaking in resonance.
fn night_bus() -> Patch {
    new("Night Bus")
        .osc(1, "saw_fifths", &[("level", 0.95), ("pos", 0.65), ("unison", 3.0), ("detune", 0.14)])
        .osc(2, "saw_square", &[("level", 0.6), ("pos", 1.0)])
        .filter(1, "Ladder 24", 110.0, 0.72, &[("drive", 0.35), ("morph", 0.6)])
        .song_lfo(1, "1/4", Curve::saw_down())
        .with("lfo1_smooth", 0.12)
        .steps("1/4", 0.0, &[0.0, 0.0, 0.5, 0.0, 0.0, 0.5, 0.75, 0.5])
        .song_lfo(2, "2 bars", Curve::sine())
        .dist(1, "Tube", 0.35, &[])
        .unit("hyper", &[("mix", 0.3), ("size", 0.4)])
        .mods(&[(Steps, "lfo1_rate", 0.38), (Lfo2, "osc1_pos", 0.35)])
        .scaled(Macro1, Lfo1, &[("filter1_cutoff", 0.5)])
        .knob(1, "Wobble", 0.9, &[])
        .knob(2, "Speed", 0.0, &[("lfo1_rate", 0.3)])
        .knob(3, "Dirt", 0.0, &[("dist1_drive", 0.5)])
        .knob(4, "Bright", 0.0, &[("filter1_cutoff", 0.25)])
        .knob(5, "Width", 0.2, &[("hyper_mix", 0.5), ("master_width", 0.3)])
        .wheel(&[("filter1_cutoff", 0.25)])
        .thin(2)
        .level(-4.9)
}

/// Winds itself up through every bar, trips, starts over.
fn slow_lurch() -> Patch {
    new("Slow Lurch")
        .osc(1, "saw_square", &[("level", 0.95), ("pos", 0.3), ("unison", 3.0), ("detune", 0.16)])
        .osc(2, "acid_sweep", &[("level", 0.6), ("pos", 0.2)])
        .filter(1, "Ladder 24", 95.0, 0.45, &[("drive", 0.5), ("morph", 0.5)])
        .song_lfo(1, "1/2", Curve::sine())
        .song_lfo(2, "1/1", shape(&[(0.0, 0.0, -0.3), (0.88, 1.0, 0.0), (0.88, 0.0, 0.0), (1.0, 0.0, 0.0)]))
        .dist(1, "Tube", 0.45, &[])
        .scaled(Macro2, Lfo2, &[("lfo1_rate", 0.55)])
        .scaled(Macro1, Lfo1, &[("filter1_cutoff", 0.56), ("osc2_pos", 0.6)])
        .knob(1, "Wobble", 0.95, &[])
        .knob(2, "Wind Up", 0.85, &[])
        .knob(3, "Dirt", 0.0, &[("dist1_drive", 0.45), ("filter1_drive", 0.3)])
        .knob(4, "Bright", 0.0, &[("filter1_cutoff", 0.25)])
        .wheel(&[("filter1_cutoff", 0.25)])
        .thin(2)
        .level(-4.1)
}

/// Shutters and moths: sixteenths, thirty-seconds and holes.
fn flutter_step() -> Patch {
    new("Flutter Step")
        .osc(1, "pwm", &[("level", 1.0), ("pos", 0.15), ("unison", 3.0), ("detune", 0.14)])
        .osc(2, "saw_square", &[("level", 0.65), ("octave", 1.0), ("unison", 2.0), ("detune", 0.2)])
        .filter(1, "Ladder 12", 100.0, 0.5, &[("drive", 0.4), ("morph", 0.4)])
        .lane(&[
            ("1/8.", "1/8.", Down, 0.0, 1.0), ("1/16", "1/16", Closed, 0.0, 0.0), ("1/8", "1/32", Sine, 0.1, 0.9), ("1/8", "1/8", Mouth, 0.0, 1.0),
            ("1/4", "1/16", Down, 0.0, 0.9), ("1/8", "1/8", Closed, 0.0, 0.0), ("1/8", "1/16T", Sine, 0.0, 1.0),
        ])
        .dist(1, "Soft clip", 0.4, &[])
        .unit("delay", &[("time", 10.0), ("feedback", 0.3), ("tone", 0.2), ("pingpong", 1.0), ("mix", 0.16)])
        .song_lfo(1, "2 bars", Curve::sine())
        .mods(&[(Lfo1, "osc1_pos", 0.5)])
        .scaled(Macro1, Wobble, &[("filter1_cutoff", 0.55), ("osc1_level", 0.0)])
        .knob(1, "Flutter", 0.9, &[])
        .knob(2, "Bright", 0.0, &[("filter1_cutoff", 0.25)])
        .knob(3, "Dirt", 0.0, &[("dist1_drive", 0.5)])
        .knob(4, "Echo", 0.2, &[("delay_mix", 0.5), ("delay_feedback", 0.35)])
        .wheel(&[("filter1_cutoff", 0.25)])
        .thin(2)
        .level(-6.4)
}

/// Struck, not played: a dent, a ring, a slow resonant wobble in the steel.
fn oil_drum() -> Patch {
    new("Oil Drum")
        .osc(1, "sine_fold", &[("level", 0.9), ("pos", 0.3)])
        .osc(2, "gong", &[("level", 0.6), ("pos", 0.2), ("unison", 2.0), ("detune", 0.1)])
        .fm(1, "Ring", "Osc 2", 0.3)
        .filter(1, "Acid", 160.0, 0.72, &[("drive", 0.5), ("morph", 0.6)])
        .env(2, 0.5, 260.0, 0.0, 80.0)
        .env(3, 0.5, 45.0, 0.0, 30.0)
        .lane(&[("1/4", "1/4", Down, 0.0, 1.0), ("1/2", "1/8.", Sine, 0.0, 0.85), ("1/4", "1/8T", Sine, 0.0, 1.0)])
        .dist(1, "Tube", 0.4, &[])
        .unit("reverb", &[("size", 0.5), ("decay", 1.8), ("damp", 0.35), ("lowcut", 400.0), ("duck", 0.6), ("mix", 0.03)])
        .mods(&[(Env3, "voice_tune", 0.06), (Env2, "osc2_pos", 0.6), (Env2, "osc1_fm", 0.4)])
        .scaled(Macro1, Wobble, &[("filter1_cutoff", 0.5), ("osc1_pos", 0.35), ("osc2_pos", 0.3)])
        .knob(1, "Wobble", 0.9, &[])
        .knob(2, "Dent", 0.2, &[("osc1_fm", 0.5), ("osc2_level", 0.3)])
        .knob(3, "Dirt", 0.0, &[("dist1_drive", 0.5)])
        .knob(4, "Space", 0.0, &[("reverb_mix", 0.6)])
        .lane_speed(5)
        .wheel(&[("filter1_cutoff", 0.25)])
        .thin(2)
        .level(-6.2)
}

/// A wobble with lips, from before anyone called it a growl.
fn yoy() -> Patch {
    new("Yoy")
        .osc(1, "saw_square", &[("level", 0.95), ("pos", 0.2), ("unison", 3.0), ("detune", 0.13)])
        .osc(2, "saw_square", &[("level", 0.7), ("pos", 1.0), ("octave", 1.0)])
        .filter(1, "Vowel", 640.0, 0.85, &[("morph", 1.0)])
        .filter(2, "Ladder 24", 150.0, 0.3, &[("drive", 0.4), ("morph", 0.4)])
        .serial()
        .lane(&[("1/4", "1/4", Sine, 0.0, 1.0), ("1/4", "1/8", Sine, 0.0, 1.0), ("1/4", "1/4", Sine, 0.0, 1.0), ("1/4", "1/8T", Sine, 0.0, 1.0)])
        .with("wobble_smooth", 0.2)
        .dist(1, "Tube", 0.22, &[])
        .scaled(Macro1, Wobble, &[("filter1_morph", -0.8), ("filter2_cutoff", 0.52)])
        .knob(1, "Yoy", 0.95, &[])
        .knob(2, "Bright", 0.0, &[("filter2_cutoff", 0.3)])
        .knob(3, "Dirt", 0.0, &[("dist1_drive", 0.45)])
        .knob(4, "Head", 0.4, &[("filter1_cutoff", 0.16)])
        .with("filter1_cutoff", 460.0)
        .lane_speed(5)
        .wheel(&[("filter1_morph", -0.4), ("filter2_cutoff", 0.15)])
        .level(-6.2)
}
