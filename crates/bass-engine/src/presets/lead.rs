//! What plays above the bass: rave, acid, sirens. Mostly without a sub.

use super::base;
use crate::patch::{Curve, Patch, Source::*, WobbleShape::*};

pub fn all() -> Vec<Patch> {
    vec![hoover(), rave_stab(), warehouse_chord(), acid_line(), siren_call(), paint_stripper(), razor_lead(), arcade(), reso_pluck()]
}

fn new(name: &str) -> Patch {
    base(name, "Lead & Stab").with("sub_on", 0.0).unit("eq", &[("low_freq", 140.0), ("low", -14.0)])
}

/// Pitch falls in from above, the pulses churn, the chorus drowns.
fn hoover() -> Patch {
    new("Hoover")
        .osc(1, "hoover", &[("level", 0.9), ("octave", 1.0), ("unison", 7.0), ("detune", 0.3), ("spread", 1.0)])
        .osc(2, "pwm", &[("level", 0.7), ("octave", 0.0), ("unison", 3.0), ("detune", 0.2)])
        .filter(1, "Ladder 12", 5200.0, 0.12, &[("drive", 0.3)])
        .env(2, 0.5, 260.0, 0.0, 80.0)
        .free_lfo(1, 3.1, Curve::triangle())
        .free_lfo(2, 0.7, Curve::sine())
        .dist(1, "Soft clip", 0.35, &[])
        .unit("hyper", &[("rate", 1.1), ("detune", 0.6), ("size", 0.1), ("mix", 0.4)])
        .unit("reverb", &[("decay", 1.2), ("lowcut", 400.0), ("duck", 0.6), ("mix", 0.04)])
        .glide(75.0)
        .with("env1_release", 120.0)
        .mods(&[(Lfo1, "osc1_pos", 0.8), (Lfo2, "osc2_pos", 0.6), (Velocity, "filter1_cutoff", 0.08)])
        .scaled(Macro1, Env2, &[("voice_tune", 0.13)])
        .scaled(Macro2, Lfo1, &[("filter1_cutoff", -0.25)])
        .knob(1, "Swoop", 0.6, &[])
        .knob(2, "Churn", 0.3, &[("lfo1_hz", 0.15)])
        .knob(3, "Dirt", 0.0, &[("dist1_drive", 0.5)])
        .knob(4, "Dark", 0.0, &[("filter1_cutoff", -0.35)])
        .knob(5, "Space", 0.0, &[("reverb_mix", 0.55), ("reverb_decay", 0.15)])
        .wheel(&[("osc1_detune", 0.4)])
        .level(-0.9)
}

/// One finger, one minor chord, 1991.
fn rave_stab() -> Patch {
    new("Rave Stab")
        .pick("voice_mode", "Poly")
        .env(1, 1.5, 620.0, 0.0, 160.0)
        .env(2, 0.5, 210.0, 0.0, 120.0)
        .osc(1, "saw_square", &[("level", 0.8), ("octave", 1.0), ("unison", 4.0), ("detune", 0.2), ("phase_rand", 1.0)])
        .osc(2, "saw_square", &[("level", 0.75), ("octave", 1.0), ("pitch", 3.0), ("unison", 3.0), ("detune", 0.2), ("phase_rand", 1.0)])
        .osc(3, "saw_square", &[("level", 0.75), ("octave", 1.0), ("pitch", 7.0), ("unison", 3.0), ("detune", 0.2), ("phase_rand", 1.0)])
        .filter(1, "Ladder 12", 1100.0, 0.25, &[("drive", 0.3), ("key", 0.4)])
        .dist(1, "Tube", 0.35, &[])
        .unit("squash", &[("depth", 0.5)])
        .unit("reverb", &[("size", 0.5), ("decay", 1.0), ("lowcut", 400.0), ("duck", 0.6), ("mix", 0.06)])
        .mods(&[(Env2, "filter1_cutoff", 0.3), (Velocity, "filter1_cutoff", 0.12)])
        .knob(1, "Open", 0.2, &[("filter1_cutoff", 0.35)])
        .knob(2, "Length", 0.2, &[("env1_decay", 0.2), ("env1_sustain", 0.7), ("env2_decay", 0.2)])
        .knob(3, "Major", 0.0, &[("osc2_pitch", 1.0 / 48.0)])
        .knob(4, "Dirt", 0.0, &[("dist1_drive", 0.5)])
        .knob(5, "Space", 0.0, &[("reverb_mix", 0.5), ("reverb_decay", 0.15)])
        .wheel(&[("filter1_cutoff", 0.25)])
        .with("master_clip", 1.0)
        .level(-1.6)
}

/// The dub techno cousin: a chord in fog, remembered by the echo.
fn warehouse_chord() -> Patch {
    new("Warehouse Chord")
        .pick("voice_mode", "Poly")
        .env(1, 2.0, 260.0, 0.0, 200.0)
        .env(2, 1.0, 170.0, 0.0, 150.0)
        .osc(1, "saw_square", &[("level", 0.85), ("octave", 2.0), ("unison", 2.0), ("detune", 0.15)])
        .osc(2, "saw_square", &[("level", 0.8), ("octave", 1.0), ("pitch", 7.0), ("pos", 0.5), ("unison", 2.0), ("detune", 0.12)])
        .osc(3, "saw_square", &[("level", 0.75), ("octave", 2.0), ("pitch", 3.0), ("pos", 1.0), ("unison", 2.0), ("detune", 0.15)])
        .noise("Pink", "Filter 1", &[("level", 0.25)])
        .filter(1, "Band 12", 700.0, 0.42, &[("drive", 0.3), ("level", 8.0)])
        .song_lfo(1, "4 bars", Curve::sine())
        .dist(1, "Tube", 0.3, &[])
        .unit("delay", &[("time", 10.0), ("feedback", 0.5), ("pingpong", 0.8), ("tone", 0.2), ("duck", 0.5), ("mix", 0.3)])
        .unit("reverb", &[("size", 0.8), ("decay", 2.2), ("lowcut", 400.0), ("duck", 0.6), ("mix", 0.12)])
        .phaser("Phaser", &[("rate", 0.1), ("depth", 0.6), ("mix", 0.35)])
        .mods(&[(Env2, "filter1_cutoff", 0.16), (Lfo1, "filter1_cutoff", 0.16), (Velocity, "filter1_cutoff", 0.1)])
        .knob(1, "Fog", 0.3, &[("filter1_cutoff", 0.3), ("filter1_reso", -0.2)])
        .knob(2, "Echo", 0.2, &[("delay_mix", 0.6), ("delay_feedback", 0.4)])
        .knob(3, "Length", 0.1, &[("env1_decay", 0.25), ("env2_decay", 0.25)])
        .knob(4, "Dirt", 0.0, &[("dist1_drive", 0.6)])
        .knob(5, "Space", 0.0, &[("reverb_mix", 0.5), ("reverb_decay", 0.2)])
        .wheel(&[("filter1_cutoff", 0.25)])
        .level(3.5)
}

/// Silver box, elastic slides, a resonance that spits.
fn acid_line() -> Patch {
    new("Acid Line")
        .glide(70.0)
        .env(1, 0.5, 900.0, 0.55, 30.0)
        .env(2, 0.5, 190.0, 0.0, 80.0)
        .osc(1, "saw_square", &[("level", 1.0), ("octave", 1.0)])
        .filter(1, "Acid", 300.0, 0.78, &[("drive", 0.4), ("key", 0.3)])
        .dist(1, "Tube", 0.45, &[])
        .unit("delay", &[("time", 10.0), ("feedback", 0.35), ("tone", 0.2), ("mix", 0.1)])
        .steps("1/16", 0.0, &[0.6, 0.1, 0.4, 1.0, 0.2, 0.7, 0.0, 0.5, 0.9, 0.3, 0.1, 0.8, 0.4, 1.0, 0.2, 0.6])
        .mods(&[(Velocity, "filter1_cutoff", 0.14), (Steps, "filter1_cutoff", 0.12)])
        .scaled(Macro2, Env2, &[("filter1_cutoff", 0.5)])
        .knob(1, "Cutoff", 0.15, &[("filter1_cutoff", 0.45)])
        .knob(2, "Squelch", 0.7, &[("filter1_reso", 0.1)])
        .knob(3, "Decay", 0.3, &[("env2_decay", 0.2)])
        .knob(4, "Dirt", 0.0, &[("dist1_drive", 0.5)])
        .knob(5, "Square", 0.0, &[("osc1_pos", 1.0)])
        .knob(6, "Echo", 0.0, &[("delay_mix", 0.5)])
        .wheel(&[("filter1_cutoff", 0.3)])
        .level(0.9)
}

/// The rewind signal: two tones, a long echo, everybody screams.
fn siren_call() -> Patch {
    new("Siren Call")
        .glide(30.0)
        .osc(1, "sine_square", &[("level", 0.8), ("octave", 3.0), ("pos", 0.55)])
        .osc(2, "sine_saw", &[("level", 0.5), ("octave", 3.0), ("pos", 0.4), ("pitch", 0.08)])
        .filter(1, "Band 12", 1500.0, 0.25, &[("drive", 0.4)])
        .song_lfo(1, "1/4", Curve::square())
        .with("lfo1_smooth", 0.12)
        .song_lfo(2, "2 bars", Curve::triangle())
        .dist(1, "Tube", 0.4, &[])
        .unit("delay", &[("time", 10.0), ("feedback", 0.55), ("pingpong", 0.6), ("tone", 0.1), ("duck", 0.5), ("mix", 0.3)])
        .unit("reverb", &[("size", 0.7), ("decay", 1.6), ("lowcut", 400.0), ("duck", 0.6), ("mix", 0.05)])
        .mods(&[(Lfo2, "voice_tune", 0.05), (Lfo2, "filter1_cutoff", 0.1)])
        .scaled(Macro1, Lfo1, &[("voice_tune", 0.13), ("filter1_cutoff", 0.08)])
        .knob(1, "Alarm", 0.55, &[])
        .knob(2, "Speed", 0.0, &[("lfo1_rate", 0.45)])
        .knob(3, "Panic", 0.0, &[("lfo1_smooth", 0.8), ("voice_tune", 0.06)])
        .knob(4, "Dirt", 0.0, &[("dist1_drive", 0.5), ("osc1_pos", 0.4)])
        .knob(5, "Echo", 0.2, &[("delay_mix", 0.45), ("delay_feedback", 0.28)])
        .wheel(&[("voice_tune", 0.13)])
        .level(-5.2)
}

/// A lead that removes the old lead.
fn paint_stripper() -> Patch {
    new("Paint Stripper")
        .glide(60.0)
        .osc(1, "scream", &[("level", 0.95), ("octave", 1.0), ("unison", 5.0), ("detune", 0.18)])
        .osc(2, "razor", &[("level", 0.6), ("octave", 1.0), ("unison", 3.0), ("detune", 0.2)])
        .filter(1, "Scream", 1100.0, 0.5, &[("drive", 0.4), ("key", 0.4)])
        .note_lfo(1, "1/8T", Curve::sine())
        .with("lfo1_rise", 260.0)
        .env(2, 0.5, 180.0, 0.0, 60.0)
        .song_lfo(2, "1/2", Curve::triangle())
        .dist(1, "Hard clip", 0.45, &[])
        .unit("squash", &[("depth", 0.5)])
        .unit("delay", &[("time", 10.0), ("feedback", 0.3), ("pingpong", 0.9), ("tone", 0.2), ("mix", 0.1)])
        .unit("reverb", &[("decay", 1.0), ("lowcut", 400.0), ("duck", 0.6), ("mix", 0.04)])
        .mods(&[(Env2, "voice_tune", 0.05), (Lfo2, "osc1_pos", 0.7), (Lfo2, "osc2_pos", 0.8)])
        .scaled(Macro1, Lfo1, &[("filter1_cutoff", 0.32), ("osc1_pos", 0.3)])
        .knob(1, "Yowl", 0.75, &[])
        .knob(2, "Speed", 0.0, &[("lfo1_rate", 0.25)])
        .knob(3, "Dirt", 0.0, &[("dist1_drive", 0.45)])
        .knob(4, "Heat", 0.3, &[("filter1_reso", 0.4)])
        .knob(5, "Space", 0.0, &[("reverb_mix", 0.45), ("delay_mix", 0.4)])
        .wheel(&[("filter1_cutoff", 0.2), ("osc1_pitch", 0.25)])
        .level(-5.1)
}

/// Hard sync, swept by hand or by the lane: a cut with a clean edge.
fn razor_lead() -> Patch {
    new("Razor Lead")
        .glide(50.0)
        .osc(1, "saw_square", &[("level", 0.9), ("octave", 1.0), ("unison", 3.0), ("detune", 0.12)])
        .warp(1, "Sync", 0.15)
        .osc(2, "saw_square", &[("level", 0.6), ("octave", 0.0), ("pos", 0.6)])
        .filter(1, "Ladder 12", 6500.0, 0.15, &[("drive", 0.4)])
        .env(2, 0.5, 520.0, 0.15, 120.0)
        .free_lfo(1, 5.4, Curve::sine())
        .with("lfo1_rise", 500.0)
        .lane(&[("1/4", "1/4", Down, 0.0, 1.0), ("1/4", "1/4", Up, 0.0, 0.8), ("1/2", "1/8", Triangle, 0.0, 0.7)])
        .dist(1, "Tube", 0.4, &[])
        .unit("hyper", &[("mix", 0.3), ("size", 0.1)])
        .unit("delay", &[("time", 10.0), ("feedback", 0.35), ("pingpong", 1.0), ("tone", 0.2), ("mix", 0.12)])
        .centered(Lfo1, "voice_tune", 0.005)
        .mods(&[(Velocity, "osc1_warp", 0.08)])
        .scaled(Macro1, Env2, &[("osc1_warp", 0.55)])
        .scaled(Macro2, Wobble, &[("osc1_warp", 0.45)])
        .knob(1, "Cut", 0.7, &[])
        .knob(2, "Saw", 0.25, &[])
        .knob(3, "Dirt", 0.0, &[("dist1_drive", 0.5)])
        .knob(4, "Width", 0.3, &[("hyper_mix", 0.5), ("osc1_detune", 0.25)])
        .knob(5, "Echo", 0.0, &[("delay_mix", 0.5)])
        .lane_speed(6)
        .wheel(&[("osc1_warp", 0.5)])
        .level(-0.5)
}

/// Insert coin: chords by arpeggio, pulses, thirty-two levels of loudness.
fn arcade() -> Patch {
    new("Arcade")
        .osc(1, "pwm", &[("level", 0.95), ("octave", 2.0), ("pos", 0.45)])
        .osc(2, "bits", &[("level", 0.6), ("octave", 1.0), ("pos", 0.55)])
        .steps("1/16", 0.0, &[0.0, 0.0, 0.25, 0.25, 7.0 / 12.0, 7.0 / 12.0, 1.0, 1.0])
        .env(1, 0.5, 700.0, 0.6, 60.0)
        .note_lfo(1, "1/2", Curve::saw_up())
        .dist(1, "Bitcrush", 0.35, &[("mix", 0.7)])
        .dist(2, "Downsample", 0.15, &[("mix", 0.3)])
        .unit("delay", &[("time", 10.0), ("feedback", 0.4), ("pingpong", 1.0), ("tone", 0.2), ("mix", 0.18)])
        .mods(&[(Lfo1, "osc1_pos", 0.35), (Lfo1, "osc2_pos", 0.35)])
        .scaled(Macro1, Steps, &[("osc1_pitch", 0.25), ("osc2_pitch", 0.25)])
        .knob(1, "Arp", 1.0, &[])
        .knob(2, "Speed", 0.6, &[("seq_rate", 0.25)])
        .knob(3, "Coin", 0.0, &[("dist2_mix", 0.6), ("dist2_drive", 0.35)])
        .knob(4, "Pulse", 0.0, &[("osc1_pos", 0.45)])
        .knob(5, "Echo", 0.0, &[("delay_mix", 0.5), ("delay_feedback", 0.25)])
        .wheel(&[("seq_rate", 0.1), ("osc1_pitch", 0.25)])
        .level(-3.2)
}

/// Glass drops on a wire.
fn reso_pluck() -> Patch {
    new("Reso Pluck")
        .pick("voice_mode", "Poly")
        .env(1, 0.5, 520.0, 0.0, 280.0)
        .env(2, 0.5, 150.0, 0.0, 120.0)
        .osc(1, "cz_resonance", &[("level", 0.95), ("octave", 1.0), ("pos", 0.15), ("unison", 3.0), ("detune", 0.12)])
        .osc(2, "tin", &[("level", 0.4), ("octave", 1.0), ("pos", 0.3), ("unison", 2.0), ("detune", 0.1)])
        .filter(1, "Comb +", 261.6, 0.6, &[("key", 1.0), ("morph", 0.3), ("mix", 0.5)])
        .unit("delay", &[("time", 13.0), ("feedback", 0.45), ("pingpong", 1.0), ("tone", 0.2), ("mix", 0.18)])
        .unit("reverb", &[("size", 0.6), ("decay", 2.2), ("damp", 0.25), ("lowcut", 400.0), ("duck", 0.6), ("mix", 0.08)])
        .mods(&[(Velocity, "osc1_pos", 0.15), (Random, "osc1_pan", 0.4), (Random, "osc2_pos", 0.2)])
        .scaled(Macro1, Env2, &[("osc1_pos", 0.8)])
        .scaled(Macro1, Env2, &[("osc2_pos", 0.5)])
        .knob(1, "Pluck", 0.6, &[])
        .knob(2, "Length", 0.2, &[("env1_decay", 0.2), ("env2_decay", 0.2)])
        .knob(3, "Glass", 0.3, &[("osc2_level", 0.4), ("filter1_reso", 0.25)])
        .knob(4, "Echo", 0.1, &[("delay_mix", 0.5), ("delay_feedback", 0.25)])
        .knob(5, "Space", 0.0, &[("reverb_mix", 0.6), ("reverb_decay", 0.2)])
        .wheel(&[("osc1_pos", 0.5)])
        .with("master_clip", 0.55)
        .level(0.7)
}

