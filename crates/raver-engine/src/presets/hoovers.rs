//! Hoovers: saws cut open and shut by a moving width, a square an octave down, the pitch thrown
//! about, and the ensemble without which they are just saws.

use super::phrases::{HOOVER, PAD, SLIDES};
use super::{new, Preset};
use crate::patch::Patch;

/// The common body: three waves over two octaves with their widths in motion.
fn body(name: &str) -> Patch {
    new(name)
        .osc(1, "Cut saw", 0.8, 0)
        .osc(2, "Cut saw", 0.65, 1)
        .osc(3, "Pulse", 0.4, 0)
        .sub("Square", 0.45, "-1 oct")
        .width(1, 0.6)
        .width(2, 0.55)
        .width(3, 0.5)
        .lfo(1, "Triangle", 5.2)
        .pick("lfo1_mode", "Free")
        .lfo(2, "Sine", 0.6)
        .pick("lfo2_mode", "Free")
        .route("LFO 1", "Osc 1 width", 0.3)
        .route("LFO 1", "Osc 2 width", -0.32)
        .route("LFO 2", "Osc 3 width", 0.3)
        .unison(2, 9.0, 0.5)
        .filter("Ladder 24", 7500.0, 0.08, 0.35, 0.0)
        .env(1, 2.0, 300.0, 1.0, 260.0)
        .ensemble("Ensemble", 0.6, 0.55)
}

pub fn all() -> Vec<Preset> {
    vec![
        body("Diving Hoover").path(9.0, 45.0, -2.0, 160.0, 0.4).fall(-19.0, 420.0).env(1, 1.0, 300.0, 1.0, 330.0).plays(HOOVER),
        body("Rising Hoover").path(-24.0, 230.0, 1.5, 110.0, 0.25).fall(12.0, 260.0).env(1, 8.0, 300.0, 1.0, 180.0).plays(HOOVER),
        body("Dark Hoover")
            .osc(2, "Cut saw", 0.5, 0)
            .tuned(2, -5.0, 6.0)
            .osc(3, "Pulse", 0.5, -1)
            .sub("Square", 0.6, "-1 oct")
            .path(-5.0, 90.0, 0.0, 60.0, 0.4)
            .fall(-12.0, 500.0)
            .filter("Ladder 24", 1300.0, 0.28, 0.6, 1.2)
            .env(2, 60.0, 900.0, 0.3, 300.0)
            .env(1, 4.0, 300.0, 1.0, 420.0)
            .plays(HOOVER),
        body("Sliding Hoover").mono("Legato", 130.0).path(5.0, 70.0, 0.0, 60.0, 0.4).fall(-7.0, 260.0).plays(SLIDES),
        body("Swarm Hoover").unison(7, 34.0, 0.9).path(12.0, 60.0, 0.0, 90.0, 0.5).fall(-24.0, 700.0).env(1, 1.0, 300.0, 1.0, 520.0).plays(HOOVER),
        body("Hoover Chord").chord("Minor").unison(1, 0.0, 0.0).path(-2.0, 60.0, 0.0, 60.0, 0.3).fall(-12.0, 400.0).together().dist("Tube", 6.0, 0.0).plays(HOOVER),
        body("Bent Hoover")
            .path(0.0, 60.0, 0.0, 60.0, 0.3)
            .lfo(2, "Sine", 0.9)
            .pick("lfo2_mode", "Note")
            .bends("LFO 2", "Pitch", 2.4)
            .filter("Ladder 24", 5200.0, 0.3, 0.5, 0.0)
            .plays(HOOVER),
        body("Torn Hoover")
            .path(14.0, 80.0, -3.0, 200.0, 0.5)
            .fall(-30.0, 380.0)
            .dist("Hard clip", 14.0, 0.15)
            .filter("Ladder 24", 4200.0, 0.4, 0.7, 1.0)
            .env(2, 1.0, 600.0, 0.2, 300.0)
            .plays(HOOVER),
        body("Hoover Pad")
            .path(-0.6, 300.0, 0.0, 60.0, 0.3)
            .unison(4, 16.0, 0.9)
            .env(1, 420.0, 300.0, 1.0, 1400.0)
            .filter("Ladder 24", 2200.0, 0.12, 0.2, 1.0)
            .env(2, 1800.0, 3000.0, 0.5, 1500.0)
            .plays(PAD),
    ]
}
