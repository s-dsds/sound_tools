//! Electric pianos: a body that rings long, a tine that pings, and a third pair a little out of tune.

use super::phrases::{BALLAD, COMP};
use super::{new, Preset};
use crate::patch::Patch;

/// The three pairs of a glassy electric piano; the times are those of the C below middle C.
fn piano(name: &str) -> Patch {
    new(name, "Three pairs")
        // The body.
        .heard(1, 1.0, 0.0, 0.42)
        .bends(2, 1.0, 1.1, 0.72)
        .falls(&[1, 2], (2.0, 6000.0, 0.0, 6000.0, 0.0, 140.0))
        // The tine.
        .heard(3, 1.0, -9.0, 0.5)
        .bends(4, 14.0, 0.85, 0.72)
        .falls(&[3], (1.0, 1800.0, 0.0, 1800.0, 0.0, 140.0))
        .falls(&[4], (1.0, 800.0, 0.0, 800.0, 0.0, 140.0))
        // The third.
        .heard(5, 1.0, -5.0, 0.42)
        .bends(6, 1.0, 0.5, 0.72)
        .each(&[5, 6], "fine", 4.0)
        .falls(&[5, 6], (2.0, 6000.0, 0.0, 6000.0, 0.0, 140.0))
        .each(&[1, 2, 3, 4, 5, 6], "rate", 0.6)
        // High notes get rounder, or they would sting; low ones keep their edge without growling.
        .each(&[2, 6], "high", -2.0)
        .each(&[4], "high", -1.5)
        .each(&[2, 6], "low", 1.0)
        // Side by side the two bodies shimmer; on one spot they would swell and fade.
        .op(1, &[("pan", -0.3)])
        .op(5, &[("pan", 0.5)])
        .set(&[("key_pan", 0.2)])
}

pub fn all() -> Vec<Preset> {
    vec![
        piano("Glass Piano").plays(COMP),
        piano("Bell Tine Mix")
            .op(3, &[("level", -14.0)])
            .bends(4, 10.0, 1.2, 0.72)
            .falls(&[3], (1.0, 2400.0, 0.0, 2400.0, 0.0, 180.0))
            .falls(&[4], (1.0, 1200.0, 0.0, 1200.0, 0.0, 180.0))
            .plays(COMP),
        piano("Soft Glass")
            .bends(2, 1.0, 0.7, 0.8)
            .bends(4, 14.0, 0.3, 0.8)
            .bends(6, 2.0, 0.22, 0.8)
            .op(3, &[("level", -12.0)])
            .each(&[1, 2, 5, 6], "attack", 5.0)
            .each(&[1, 2, 3, 4, 5, 6], "release", 260.0)
            .plays(BALLAD),
        piano("Ballad Glass")
            .bends(2, 1.0, 0.95, 0.75)
            .bends(4, 14.0, 0.6, 0.75)
            .each(&[5, 6], "fine", 5.0)
            .each(&[1, 2, 5, 6], "decay1", 8000.0)
            .each(&[1, 2, 3, 4, 5, 6], "release", 420.0)
            .set(&[("tremolo_speed", 0.9), ("tremolo", 0.25), ("tremolo_angle", 180.0)])
            .plays(BALLAD),
    ]
}
