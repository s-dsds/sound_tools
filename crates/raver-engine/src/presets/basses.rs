//! Basses: saws drifting against each other, clean subs, a line that squelches, dub and funk.

use super::phrases::{ACID, DUB, FUNK, REESE, ROLLER};
use super::{new, Preset};
use crate::patch::Patch;

/// Two saws a little apart. The beating is the whole sound, so nothing else moves much; the sub
/// goes past everything and stays still.
fn reese(name: &str) -> Patch {
    new(name)
        .osc(1, "Saw", 0.8, 0)
        .osc(2, "Saw", 0.8, 0)
        .tuned(1, 0.0, -13.0)
        .tuned(2, 0.0, 13.0)
        .sub("Sine", 0.7, "Same")
        .with("sub_direct", 1.0)
        .unison(2, 5.0, 0.35)
        .mono("Legato", 45.0)
        .with("glide_tied", 1.0)
        .with("filter_key", 0.4)
        .env(1, 2.0, 300.0, 1.0, 90.0)
}

pub fn all() -> Vec<Preset> {
    vec![
        reese("Reese").filter("Ladder 24", 1500.0, 0.12, 0.45, 0.0).plays(REESE),
        reese("Dark Reese")
            .osc(3, "Pulse", 0.5, 0)
            .lfo(1, "Sine", 0.23)
            .pick("lfo1_mode", "Free")
            .route("LFO 1", "Osc 3 width", 0.35)
            .route("LFO 1", "Cutoff", 0.08)
            .filter("Ladder 24", 620.0, 0.2, 0.65, 0.0)
            .plays(REESE),
        reese("Notched Reese")
            .unison(3, 12.0, 0.6)
            .filter("Notch", 1300.0, 0.1, 0.4, 0.0)
            .synced(1, "Sine", "1/1", "Song")
            .route("LFO 1", "Cutoff", 0.2)
            .dist("Hard clip", 12.0, -0.45)
            .plays(REESE),
        reese("Snarling Reese")
            .osc(3, "Saw", 0.5, 1)
            .filter("Ladder 24", 900.0, 0.42, 0.8, 0.0)
            .synced(1, "Triangle", "1/2", "Song")
            .route("LFO 1", "Cutoff", 0.16)
            .dist("Tube", 20.0, -0.15)
            .plays(REESE),
        new("Rolling Sub")
            .osc(1, "Triangle", 0.55, 0)
            .osc(2, "Saw", 0.3, 0)
            .sub("Sine", 0.9, "Same")
            .with("sub_direct", 1.0)
            .mono("Mono", 0.0)
            .path(5.0, 18.0, 0.0, 20.0, 0.5)
            .filter("Ladder 24", 280.0, 0.3, 0.6, 3.4)
            .env(2, 0.5, 90.0, 0.0, 80.0)
            .env(1, 1.5, 500.0, 0.75, 60.0)
            .plays(ROLLER),
        new("Deep Sine").osc(1, "Sine", 0.9, 0).pick("filter", "Off").dist("Tube", 5.0, -0.5).mono("Legato", 60.0).env(1, 3.0, 300.0, 1.0, 80.0).plays(ROLLER),
        new("Squelching Line")
            .osc(1, "Saw", 0.95, 0)
            .mono("Legato", 62.0)
            .with("glide_tied", 1.0)
            .filter("Ladder 24", 260.0, 0.86, 0.5, 3.3)
            .with("filter_vel", 0.3)
            .env(2, 0.5, 210.0, 0.0, 120.0)
            .env(1, 0.5, 900.0, 0.5, 25.0)
            .dist("Tube", 11.0, 0.05)
            .route("Wheel", "Cutoff", 0.35)
            .plays(ACID),
        new("Square Squelch")
            .osc(1, "Pulse", 0.9, 0)
            .mono("Legato", 62.0)
            .with("glide_tied", 1.0)
            .filter("Ladder 24", 340.0, 0.9, 0.35, 2.7)
            .env(2, 0.5, 130.0, 0.0, 100.0)
            .env(1, 0.5, 900.0, 0.5, 25.0)
            .dist("Hard clip", 18.0, -0.1)
            .route("Wheel", "Cutoff", 0.35)
            .plays(ACID),
        new("Hollow Square")
            .osc(1, "Pulse", 0.8, 0)
            .osc(2, "Pulse", 0.4, 1)
            .sub("Sine", 0.4, "Same")
            .filter("Ladder 24", 700.0, 0.12, 0.3, 1.5)
            .env(2, 0.5, 160.0, 0.2, 80.0)
            .env(1, 1.0, 400.0, 0.7, 60.0)
            .mono("Mono", 0.0)
            .plays(ROLLER),
        new("Round Dub Bass")
            .osc(1, "Triangle", 0.8, 0)
            .osc(2, "Sine", 0.6, 0)
            .filter("Ladder 24", 420.0, 0.1, 0.5, 0.8)
            .env(2, 0.5, 220.0, 0.0, 100.0)
            .env(1, 4.0, 1400.0, 0.55, 90.0)
            .mono("Legato", 40.0)
            .with("glide_tied", 1.0)
            .plays(DUB),
        new("Rubber Funk Bass")
            .osc(1, "Saw", 0.7, 0)
            .osc(2, "Pulse", 0.5, 0)
            .width(2, 0.3)
            .sub("Sine", 0.5, "Same")
            .filter("Ladder 24", 320.0, 0.55, 0.4, 3.0)
            .env(2, 2.0, 170.0, 0.05, 90.0)
            .env(1, 1.0, 600.0, 0.5, 60.0)
            .with("filter_vel", 0.3)
            .mono("Legato", 35.0)
            .with("glide_tied", 1.0)
            .plays(FUNK),
        new("Bent Metal Bass")
            .osc(1, "Sine", 0.9, 0)
            .osc(2, "Sine", 0.0, 1)
            .with("fm", 0.18)
            .route("Filter env", "Bend 1 by 2", 0.42)
            .sub("Sine", 0.5, "Same")
            .with("sub_direct", 1.0)
            .pick("filter", "Off")
            .env(2, 0.5, 260.0, 0.1, 100.0)
            .env(1, 1.0, 500.0, 0.7, 70.0)
            .dist("Fold", 3.0, -0.3)
            .mono("Mono", 0.0)
            .plays(ROLLER),
    ]
}
