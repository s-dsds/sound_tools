//! Keys: the hard digital piano of the raves, soft electric ones, bells and organs.

use super::phrases::{BUBBLE, FUNK, PIANO, PLUCK, SOFT};
use super::{new, Preset};
use crate::patch::Patch;

/// A sine bent by another. The free envelope is how hard the hammer hits.
fn struck(name: &str, octave: i32, semi: f32, bend: f32, ms: f32) -> Patch {
    new(name)
        .osc(1, "Sine", 0.8, 0)
        .osc(2, "Sine", 0.0, octave)
        .tuned(2, semi, 0.0)
        .route("Free env", "Bend 1 by 2", bend)
        .env(3, 0.1, ms, 0.0, 200.0)
        .pick("filter", "Off")
        .with("amp_vel", 0.8)
}

/// Drawbars: the key, its third partial and its octave.
fn organ(name: &str) -> Patch {
    new(name)
        .osc(1, "Sine", 0.8, 0)
        .osc(2, "Sine", 0.45, 1)
        .tuned(2, 7.0, 0.0)
        .osc(3, "Sine", 0.45, 1)
        .sub("Sine", 0.55, "-1 oct")
        .pick("filter", "Off")
        .env(1, 1.5, 300.0, 1.0, 25.0)
        .with("amp_vel", 0.2)
}

pub fn all() -> Vec<Preset> {
    vec![
        struck("Hard Digital Piano", 0, 0.0, 0.5, 900.0)
            .with("fm", 0.16)
            .osc(3, "Pulse", 0.2, 0)
            .width(3, 0.16)
            .route("Filter env", "Osc 3 level", 0.4)
            .env(2, 0.1, 160.0, 0.0, 80.0)
            .env(1, 0.3, 2600.0, 0.0, 130.0)
            .filter("Low 12", 7500.0, 0.05, 0.1, 0.0)
            .dist("Tube", 6.0, 0.25)
            .ensemble("Slow", 0.3, 0.25)
            .plays(PIANO),
        struck("House Piano", 0, 0.0, 0.42, 700.0)
            .with("fm", 0.12)
            .osc(3, "Saw", 0.12, 1)
            .route("Filter env", "Osc 3 level", 0.25)
            .env(2, 0.1, 260.0, 0.0, 80.0)
            .env(1, 0.5, 3200.0, 0.0, 160.0)
            .filter("Low 12", 5200.0, 0.05, 0.1, 0.0)
            .plays(PIANO),
        struck("Soft Electric Piano", 0, 0.0, 0.3, 1400.0)
            .osc(3, "Sine", 0.0, 3)
            .tuned(3, 9.7, 0.0)
            .route("Filter env", "Osc 3 level", 0.16)
            .env(2, 0.1, 110.0, 0.0, 60.0)
            .env(1, 0.6, 4200.0, 0.0, 220.0)
            .ensemble("Slow", 0.35, 0.35)
            .plays(SOFT),
        struck("Barking Electric Piano", 0, 0.0, 0.55, 420.0)
            .with("fm", 0.14)
            .env(1, 0.5, 2600.0, 0.0, 140.0)
            .dist("Tube", 11.0, 0.0)
            .together()
            .synced(1, "Sine", "1/8", "Free")
            .route("LFO 1", "Pan", 0.4)
            .plays(SOFT),
        struck("Bell Keys", 1, 9.7, 0.34, 1600.0)
            .osc(3, "Sine", 0.3, 0)
            .tuned(3, 0.0, 5.0)
            .env(1, 0.3, 2800.0, 0.0, 900.0)
            .ensemble("Slow", 0.4, 0.4)
            .plays(PLUCK),
        struck("Glass Pluck", 2, 0.0, 0.36, 160.0).osc(3, "Triangle", 0.4, 1).env(1, 0.3, 480.0, 0.0, 260.0).ensemble("Fast", 0.4, 0.4).plays(PLUCK),
        organ("Bubbling Organ").dist("Tube", 6.0, 0.0).together().lfo(1, "Sine", 6.6).pick("lfo1_mode", "Free").bends("LFO 1", "Pitch", 0.12).ensemble("Fast", 0.4, 0.45).plays(BUBBLE),
        organ("Clicking Organ")
            .osc(3, "Sine", 0.2, 2)
            .tuned(3, 7.0, 0.0)
            .route("Free env", "Osc 3 level", 0.7)
            .env(3, 0.1, 130.0, 0.0, 40.0)
            .dist("Tube", 14.0, 0.1)
            .together()
            .ensemble("Ensemble", 0.35, 0.5)
            .plays(PIANO),
        new("Damped Clav")
            .osc(1, "Pulse", 0.7, 0)
            .width(1, 0.14)
            .osc(2, "Pulse", 0.5, 0)
            .width(2, 0.3)
            .tuned(2, 0.0, 3.0)
            .filter("Band 12", 1500.0, 0.3, 0.45, 1.4)
            .env(2, 0.1, 130.0, 0.1, 40.0)
            .env(1, 0.3, 700.0, 0.0, 35.0)
            .with("filter_vel", 0.3)
            .dist("Tube", 16.0, 0.0)
            .plays(FUNK),
    ]
}
