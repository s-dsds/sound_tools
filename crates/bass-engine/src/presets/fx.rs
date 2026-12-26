//! Between the drops: things that rise, fall, hang and break.

use super::{base, shape};
use crate::patch::{Curve, Patch, Source::*, WobbleShape::*};

pub fn all() -> Vec<Patch> {
    vec![lift_off(), black_hole(), drop_hammer(), laser_fill(), red_alert(), abyss_drone(), broken_modem(), scrapyard()]
}

fn new(name: &str) -> Patch {
    base(name, "FX").with("sub_on", 0.0).unit("eq", &[("low_freq", 110.0), ("low", -10.0)])
}

/// Hold for four bars. Then the drop.
fn lift_off() -> Patch {
    new("Lift Off")
        .osc(1, "saw_square", &[("level", 0.8), ("unison", 7.0), ("detune", 0.35), ("spread", 1.0), ("phase_rand", 1.0)])
        .osc(2, "sync_saw", &[("level", 0.6), ("octave", 1.0), ("unison", 5.0), ("detune", 0.3), ("spread", 1.0)])
        .noise("White", "Filter 2", &[("level", 0.5)])
        .filter(1, "Ladder 12", 260.0, 0.35, &[("drive", 0.4)])
        .filter(2, "Band 12", 400.0, 0.4, &[])
        .note_lfo(1, "1/2.", shape(&[(0.0, 0.0, -0.25), (1.0, 1.0, 0.0)]))
        .pick("lfo1_mode", "One shot")
        .note_lfo(2, "1/4", Curve::saw_down())
        .dist(1, "Tube", 0.4, &[])
        .unit("reverb", &[("size", 0.8), ("decay", 2.0), ("lowcut", 500.0), ("duck", 0.6), ("mix", 0.12)])
        .with("env1_release", 200.0)
        .mods(&[(Lfo1, "filter1_cutoff", 0.5), (Lfo1, "filter2_cutoff", 0.45), (Lfo1, "osc2_pos", 1.0), (Lfo1, "lfo2_rate", 0.45)])
        .scaled(Macro1, Lfo1, &[("voice_tune", 0.25)])
        .scaled(Macro2, Lfo2, &[("filter1_level", 0.35), ("filter2_level", 0.35)])
        .with("filter1_level", -6.0)
        .with("filter2_level", -6.0)
        .knob(1, "Climb", 0.95, &[])
        .knob(2, "Pulse", 0.6, &[])
        .knob(3, "Length", 0.75, &[("lfo1_rate", -0.2)])
        .knob(4, "Noise", 0.4, &[("noise_level", 0.5)])
        .knob(5, "Space", 0.0, &[("reverb_mix", 0.6)])
        .wheel(&[("filter1_reso", 0.4), ("filter2_reso", 0.4)])
        .level(-2.2)
}

/// One bar of everything being pulled into the next one.
fn black_hole() -> Patch {
    new("Black Hole")
        .osc(1, "gong", &[("level", 0.9), ("octave", 1.0), ("unison", 5.0), ("detune", 0.3), ("spread", 1.0)])
        .osc(2, "yeow", &[("level", 0.7), ("unison", 4.0), ("detune", 0.25), ("spread", 1.0)])
        .noise("Pink", "Filter 1", &[("level", 0.5)])
        .filter(1, "Ladder 12", 110.0, 0.4, &[("drive", 0.4)])
        .note_lfo(1, "1/1", shape(&[(0.0, 0.0, -0.55), (0.985, 1.0, 0.0), (1.0, 0.0, 0.0)]))
        .pick("lfo1_mode", "One shot")
        .phaser("Barber pole", &[("rate", 0.5), ("depth", 1.0), ("feedback", 0.7), ("mix", 0.5)])
        .dist(1, "Tube", 0.4, &[])
        .unit("hyper", &[("size", 0.2), ("mix", 0.4)])
        .with("filter1_level", -20.0)
        .mods(&[(Lfo1, "filter1_level", 0.55), (Lfo1, "filter1_cutoff", 0.65), (Lfo1, "osc1_pos", 0.8), (Lfo1, "osc2_pos", 0.55)])
        .scaled(Macro1, Lfo1, &[("voice_tune", 0.25)])
        .knob(1, "Pull", 0.6, &[])
        .knob(2, "Length", 0.5, &[("lfo1_rate", -0.3)])
        .pick("lfo1_rate", "1/2")
        .knob(3, "Dirt", 0.0, &[("dist1_drive", 0.5)])
        .knob(4, "Spiral", 0.3, &[("phaser_mix", 0.5), ("phaser_rate", 0.3)])
        .wheel(&[("voice_tune", 0.25)])
        .level(-5.2)
}

/// The floor gives way: an impact, a long fall, a cloud of dust.
fn drop_hammer() -> Patch {
    new("Drop Hammer")
        .all(&[("sub_on", 1.0), ("sub_level", 0.85), ("sub_harmonics", 0.35)])
        .env(1, 0.5, 4200.0, 0.0, 600.0)
        .with("env1_curve", 0.25)
        .env(2, 0.5, 2400.0, 0.0, 800.0)
        .with("env2_curve", 0.6)
        .env(3, 0.5, 260.0, 0.0, 200.0)
        .osc(1, "clang", &[("level", 0.0), ("unison", 3.0), ("detune", 0.3), ("pos", 0.6)])
        .osc(2, "saw_square", &[("level", 0.6), ("unison", 7.0), ("detune", 0.3), ("spread", 1.0), ("phase_rand", 1.0)])
        .noise("White", "Filter 1", &[("level", 0.0)])
        .filter(1, "Ladder 12", 150.0, 0.25, &[("drive", 0.4)])
        .dist(1, "Tube", 0.5, &[])
        .unit("reverb", &[("size", 1.0), ("decay", 2.8), ("damp", 0.5), ("lowcut", 400.0), ("duck", 0.6), ("mix", 0.12)])
        .mods(&[(Env3, "noise_level", 0.85), (Env3, "osc1_level", 0.8), (Env2, "filter1_cutoff", 0.55)])
        .scaled(Macro1, Env2, &[("voice_tune", 0.42)])
        .knob(1, "Fall", 0.6, &[])
        .knob(2, "Length", 0.4, &[("env1_decay", 0.12), ("env2_decay", 0.18)])
        .knob(3, "Dirt", 0.0, &[("dist1_drive", 0.45)])
        .knob(4, "Dust", 0.1, &[("reverb_mix", 0.55), ("reverb_decay", 0.2)])
        .wheel(&[("filter1_cutoff", 0.25)])
        .level(-5.5)
}

/// One key per shot: fills the hole before the next phrase.
fn laser_fill() -> Patch {
    new("Laser Fill")
        .osc(1, "sine_saw", &[("level", 0.9), ("octave", 1.0), ("pos", 0.55), ("unison", 2.0), ("detune", 0.1)])
        .osc(2, "laser", &[("level", 0.7), ("octave", 1.0), ("pos", 0.8)])
        .fm(1, "Phase", "Osc 2", 0.1)
        .env(1, 0.5, 520.0, 0.0, 120.0)
        .env(2, 0.5, 330.0, 0.0, 120.0)
        .with("env2_curve", 0.35)
        .filter(1, "Peak", 1800.0, 0.5, &[("drive", 0.4)])
        .note_lfo(1, "1/32", Curve::saw_down())
        .dist(1, "Soft clip", 0.45, &[])
        .phaser("Flanger", &[("rate", 0.6), ("depth", 0.7), ("feedback", 0.6), ("mix", 0.4)])
        .unit("delay", &[("time", 13.0), ("feedback", 0.35), ("pingpong", 1.0), ("tone", 0.2), ("mix", 0.2)])
        .unit("reverb", &[("decay", 1.2), ("lowcut", 400.0), ("duck", 0.6), ("mix", 0.05)])
        .mods(&[(Env2, "filter1_cutoff", 0.25), (Env2, "osc2_pos", 0.2), (Velocity, "osc1_fm", 0.1)])
        .scaled(Macro1, Env2, &[("voice_tune", 0.6)])
        .scaled(Macro2, Lfo1, &[("voice_tune", 0.25)])
        .knob(1, "Zap", 0.8, &[])
        .knob(2, "Ricochet", 0.0, &[])
        .knob(3, "Length", 0.3, &[("env1_decay", 0.2), ("env2_decay", 0.2)])
        .knob(4, "Dirt", 0.0, &[("osc1_fm", 0.4), ("dist1_drive", 0.35)])
        .knob(5, "Echo", 0.1, &[("delay_mix", 0.45), ("delay_feedback", 0.3)])
        .wheel(&[("voice_tune", 0.25)])
        .level(0.5)
}

/// Evacuate in an orderly manner.
fn red_alert() -> Patch {
    new("Red Alert")
        .osc(1, "siren", &[("level", 0.95), ("octave", 1.0), ("unison", 3.0), ("detune", 0.12)])
        .osc(2, "saw_square", &[("level", 0.7), ("octave", 1.0), ("pos", 0.9), ("unison", 3.0), ("detune", 0.2)])
        .filter(1, "Band 12", 1100.0, 0.35, &[("drive", 0.5)])
        .song_lfo(1, "1/2", shape(&[(0.0, 0.0, 0.4), (0.7, 1.0, 0.0), (0.78, 1.0, 0.0), (1.0, 0.0, 0.0)]))
        .dist(1, "Tube", 0.5, &[])
        .unit("squash", &[("depth", 0.4)])
        .unit("reverb", &[("size", 0.85), ("decay", 2.2), ("lowcut", 400.0), ("duck", 0.6), ("mix", 0.12)])
        .mods(&[(Lfo1, "osc1_pos", 0.9)])
        .scaled(Macro1, Lfo1, &[("voice_tune", 0.17), ("filter1_cutoff", 0.15)])
        .knob(1, "Wail", 0.75, &[])
        .knob(2, "Speed", 0.0, &[("lfo1_rate", 0.4)])
        .knob(3, "Dirt", 0.0, &[("dist1_drive", 0.45)])
        .knob(4, "Distance", 0.05, &[("reverb_mix", 0.6), ("filter1_cutoff", -0.1), ("reverb_size", 0.1)])
        .wheel(&[("voice_tune", 0.125)])
        .level(-6.2)
}

/// Eleven kilometres down, something breathes.
fn abyss_drone() -> Patch {
    new("Abyss Drone")
        .all(&[("sub_on", 1.0), ("sub_level", 0.6)])
        .env(1, 700.0, 1000.0, 1.0, 1500.0)
        .osc(1, "overtones", &[("level", 0.9), ("unison", 5.0), ("detune", 0.16), ("spread", 1.0), ("phase_rand", 1.0)])
        .osc(2, "gong", &[("level", 0.7), ("octave", 1.0), ("unison", 4.0), ("detune", 0.2), ("spread", 1.0), ("phase_rand", 1.0)])
        .osc(3, "choir", &[("level", 0.6), ("octave", 1.0), ("pitch", 7.0), ("unison", 5.0), ("detune", 0.25), ("spread", 1.0), ("phase_rand", 1.0)])
        .filter(1, "Ladder 12", 900.0, 0.25, &[("drive", 0.3)])
        .free_lfo(1, 0.11, Curve::sine())
        .free_lfo(2, 0.07, Curve::triangle())
        .free_lfo(3, 0.23, Curve::sine())
        .with("chaos_rate", 0.8)
        .with("chaos_smooth", 1.0)
        .unit("hyper", &[("rate", 0.2), ("size", 0.4), ("mix", 0.4)])
        .unit("reverb", &[("size", 1.0), ("decay", 6.0), ("damp", 0.5), ("lowcut", 400.0), ("duck", 0.4), ("mix", 0.25)])
        .mods(&[(Chaos, "filter1_cutoff", 0.06), (Lfo3, "osc3_pos", 0.8)])
        .scaled(Macro1, Lfo1, &[("osc1_pos", 0.7), ("filter1_cutoff", 0.25)])
        .scaled(Macro1, Lfo2, &[("osc2_pos", 1.0)])
        .knob(1, "Breathe", 0.9, &[])
        .knob(2, "Speed", 0.0, &[("lfo1_hz", 0.4), ("lfo2_hz", 0.4), ("lfo3_hz", 0.4)])
        .knob(3, "Depth", 0.0, &[("filter1_cutoff", -0.4)])
        .knob(4, "Voices", 0.4, &[("osc3_level", 0.4)])
        .knob(5, "Space", 0.1, &[("reverb_mix", 0.55)])
        .wheel(&[("filter1_cutoff", 0.25)])
        .level(-3.7)
}

/// Hold one key and it tells you everything it has forgotten.
fn broken_modem() -> Patch {
    new("Broken Modem")
        .osc(1, "patterns", &[("level", 0.9), ("unison", 2.0), ("detune", 0.1)])
        .warp(1, "Quantize", 0.2)
        .osc(2, "climb", &[("level", 0.8), ("octave", 1.0)])
        .noise("Digital", "Filter 1", &[("level", 0.3)])
        .filter(1, "Band 12", 700.0, 0.45, &[("level", 6.0)])
        .steps("1/16", 0.0, &[
            0.9, 0.9, 0.2, 0.5, 0.0, 0.0, 0.7, 0.7, 0.7, 0.1, 0.4, 0.0, 1.0, 0.3, 0.6, 0.6,
            0.0, 0.8, 0.0, 0.8, 0.0, 0.8, 0.35, 0.35, 0.15, 0.95, 0.55, 0.0, 0.0, 0.45, 0.25, 1.0,
        ])
        .lane(&[("1/8", "1/32", Square, 0.0, 1.0), ("1/16", "1/16", Open, 0.0, 1.0), ("1/16", "1/16", Closed, 0.0, 0.0), ("1/8.", "1/16T", Square, 0.0, 1.0), ("1/16", "1/64", Square, 0.0, 1.0)])
        .with("chaos_rate", 11.0).with("chaos_smooth", 0.0)
        .dist(1, "Downsample", 0.25, &[("mix", 0.4)])
        .dist(2, "Bitcrush", 0.35, &[("mix", 0.35)])
        .unit("delay", &[("time", 15.0), ("feedback", 0.4), ("pingpong", 1.0), ("tone", 0.2), ("mix", 0.15)])
        .scaled(Macro1, Steps, &[("osc1_pos", 1.0), ("osc2_pos", 1.0), ("filter1_cutoff", 0.35), ("dist1_drive", 0.3)])
        .scaled(Macro2, Wobble, &[("osc1_level", -0.9), ("osc2_level", -0.8), ("noise_level", 0.35)])
        .scaled(Macro3, Chaos, &[("voice_tune", 0.18), ("osc1_warp", 0.4)])
        .knob(1, "Data", 0.9, &[])
        .knob(2, "Dropouts", 0.7, &[])
        .knob(3, "Lost", 0.2, &[])
        .knob(4, "Speed", 0.25, &[("seq_rate", 0.3), ("wobble_shift", 0.25)])
        .knob(5, "Echo", 0.0, &[("delay_mix", 0.5), ("delay_feedback", 0.3)])
        .wheel(&[("dist1_drive", 0.4), ("dist2_drive", 0.3)])
        .level(-3.5)
}

/// Sheets of iron dragged over other sheets of iron, very slowly, in a hangar.
fn scrapyard() -> Patch {
    new("Scrapyard")
        .env(1, 40.0, 1000.0, 1.0, 900.0)
        .osc(1, "scrape", &[("level", 0.9), ("unison", 4.0), ("detune", 0.35), ("spread", 1.0)])
        .osc(2, "gong", &[("level", 0.8), ("octave", 1.0), ("pitch", 1.0), ("unison", 3.0), ("detune", 0.3), ("spread", 1.0)])
        .fm(1, "Ring", "Osc 2", 0.4)
        .noise("Metal", "Filter 1", &[("level", 0.25)])
        .filter(1, "Comb -", 330.0, 0.7, &[("morph", 0.15), ("mix", 0.7)])
        .song_lfo(1, "1/1", shape(&[(0.0, 0.1, -0.4), (0.4, 0.9, 0.0), (0.46, 0.35, 0.0), (0.8, 1.0, 0.0), (1.0, 0.1, 0.0)]))
        .with("chaos_rate", 7.0)
        .with("chaos_smooth", 0.4)
        .dist(1, "Diode", 0.4, &[])
        .unit("shifter", &[("shift", 60.0), ("feedback", 0.5), ("mix", 0.4)])
        .unit("reverb", &[("size", 0.9), ("decay", 2.6), ("damp", 0.3), ("lowcut", 400.0), ("duck", 0.5), ("mix", 0.15)])
        .scaled(Macro1, Lfo1, &[("osc1_pos", 1.0), ("filter1_cutoff", 0.3), ("shifter_shift", 0.12)])
        .scaled(Macro2, Chaos, &[("osc1_pos", 0.3), ("filter1_cutoff", 0.15), ("osc2_pos", 0.4)])
        .knob(1, "Drag", 0.9, &[])
        .knob(2, "Rattle", 0.4, &[])
        .knob(3, "Weight", 0.0, &[("voice_tune", -0.125), ("shifter_shift", -0.05)])
        .knob(4, "Dirt", 0.0, &[("dist1_drive", 0.5)])
        .knob(5, "Hangar", 0.0, &[("reverb_mix", 0.55), ("reverb_decay", 0.15)])
        .wheel(&[("shifter_shift", 0.15)])
        .level(-2.2)
}
