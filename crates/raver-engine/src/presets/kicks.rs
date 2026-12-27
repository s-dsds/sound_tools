//! Kicks. A sine falls to its note, and what happens to it on the way out decides which kind it
//! is. They end by themselves, so a long note is as good as a short one.

use super::phrases::{BREAK, GABBER, KICK};
use super::{new, Preset};
use crate::patch::Patch;

/// A falling sine that starts the same every time, one at a time.
fn falling(name: &str, from: f32, decay: f32) -> Patch {
    new(name)
        .osc(1, "Sine", 1.0, 0)
        .path(from, 22.0, 0.3 * from, 95.0, 0.6)
        .pick("filter", "Off")
        .env(1, 0.1, decay, 0.0, 60.0)
        .set(&[("restart", 1.0), ("drift", 0.0), ("amp_vel", 0.6)])
        .mono("Mono", 0.0)
}

/// A tick of noise at the front.
fn ticking(patch: Patch, level: f32, bright: f32, ms: f32) -> Patch {
    patch.osc(3, "Noise", 0.0, 0).width(3, bright).route("Free env", "Osc 3 level", level).env(3, 0.1, ms, 0.0, 10.0)
}

pub fn all() -> Vec<Preset> {
    vec![
        ticking(falling("Long Distorted Kick", 44.0, 620.0), 0.5, 0.6, 14.0)
            .with("env1_hold", 60.0)
            .filter("Ladder 24", 5200.0, 0.1, 0.55, 0.0)
            .with("filter_key", 0.0)
            .dist("Hard clip", 27.0, -0.25)
            .env(1, 0.1, 620.0, 0.0, 45.0)
            .plays(GABBER),
        ticking(falling("Hard Short Kick", 50.0, 190.0), 0.7, 0.7, 9.0)
            .path(50.0, 16.0, 13.0, 60.0, 0.6)
            .dist("Hard clip", 20.0, 0.0)
            .env(1, 0.1, 190.0, 0.0, 30.0)
            .plays(KICK),
        ticking(falling("Clean Deep Kick", 34.0, 420.0), 0.22, 0.4, 7.0).path(34.0, 18.0, 7.0, 80.0, 0.6).dist("Tube", 2.0, -0.2).plays(KICK),
        ticking(falling("Screaming Kick", 46.0, 560.0), 0.5, 0.7, 12.0)
            .with("env1_hold", 80.0)
            .osc(2, "Saw", 0.35, 1)
            .filter("Ladder 24", 1700.0, 0.62, 0.9, 1.6)
            .env(2, 0.5, 300.0, 0.0, 60.0)
            .with("filter_key", 0.0)
            .dist("Hard clip", 24.0, 0.15)
            .plays(GABBER),
        ticking(falling("Folded Kick", 40.0, 480.0), 0.3, 0.6, 10.0)
            .with("env1_hold", 30.0)
            .dist("Fold", 13.0, -0.35)
            .plays(GABBER),
        ticking(falling("Tube Kick", 40.0, 340.0), 0.4, 0.5, 10.0)
            .with("env1_hold", 20.0)
            .dist("Tube", 18.0, -0.2)
            .plays(KICK),
        ticking(falling("Break Kick", 26.0, 210.0), 0.45, 0.45, 18.0)
            .path(26.0, 26.0, 6.0, 60.0, 0.5)
            .osc(2, "Triangle", 0.35, 1)
            .filter("Ladder 12", 2600.0, 0.05, 0.4, 0.0)
            .dist("Tube", 8.0, 0.1)
            .plays(BREAK),
        ticking(falling("Rumbling Kick", 42.0, 900.0), 0.4, 0.6, 12.0)
            .with("env1_hold", 90.0)
            .sub("Triangle", 0.35, "-1 oct")
            .filter("Ladder 24", 900.0, 0.2, 0.8, 2.4)
            .env(2, 0.1, 110.0, 0.0, 60.0)
            .with("filter_key", 0.0)
            .dist("Tube", 26.0, -0.4)
            .plays(GABBER),
    ]
}
