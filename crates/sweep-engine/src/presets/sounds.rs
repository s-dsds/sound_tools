//! The sixteen sounds, each with the key its phrase plays.

use crate::patch::Patch;

/// C4 as MIDI has it: 262 Hz.
const C: u8 = 60;
const F_LOW: u8 = 41;

pub(super) fn risers() -> Vec<(Patch, u8)> {
    vec![
        (
            Patch::named("Noise Riser", "Up", "32 beats")
                .noise(1.0, (250.0, 1200.0), (500.0, 13_000.0), 0.35, 0.6)
                .set(&[("push", 4.4), ("curve", 0.15), ("start_level", -34.0)]),
            C,
        ),
        (
            Patch::named("Saw Riser", "Up", "32 beats")
                .noise(0.35, (400.0, 2000.0), (1500.0, 14_000.0), 0.1, 0.7)
                .tone(("Saw", 0.9), (7.0, 16.0), 24.0, (700.0, 9000.0))
                .set(&[("push", 4.2), ("curve", 0.1), ("start_level", -30.0), ("low_cut", 280.0)]),
            C - 12,
        ),
        (
            Patch::named("Siren Riser", "Up", "16 beats")
                .noise(0.3, (500.0, 2500.0), (1200.0, 13_000.0), 0.1, 0.7)
                .tone(("Square", 0.45), (3.0, 8.0), 24.0, (900.0, 6500.0))
                .alarm(7.0, "1/2", 1.0)
                .set(&[("push", 4.2), ("start_level", -26.0)]),
            C,
        ),
        (
            Patch::named("Rush Riser", "Up", "32 beats")
                .noise(0.7, (300.0, 1500.0), (900.0, 13_000.0), 0.2, 0.6)
                .tone(("Saw", 0.7), (5.0, 14.0), 12.0, (900.0, 10_000.0))
                .pulse(0.85, "1/4", true)
                .set(&[("push", 5.6), ("curve", 0.1), ("start_level", -26.0)]),
            C,
        ),
        (
            Patch::named("Dark Swell", "Up", "16 beats")
                .noise(0.8, (200.0, 280.0), (300.0, 2200.0), 0.15, 0.8)
                .tone(("Saw", 0.55), (7.0, 12.0), 0.0, (250.0, 1600.0))
                .set(&[("push", 10.8), ("curve", 0.25), ("start_level", -36.0), ("low_cut", 280.0), ("width_from", 0.5)]),
            C - 12,
        ),
        (
            Patch::named("Short Lift", "Up", "1 beat")
                .noise(1.0, (400.0, 1800.0), (1500.0, 15_000.0), 0.25, 0.5)
                .set(&[("push", 9.4), ("start_level", -30.0), ("curve", 0.1)]),
            C,
        ),
        (
            Patch::named("Suck In", "Backwards", "1 beat")
                .noise(0.0, (300.0, 1000.0), (800.0, 12_000.0), 0.1, 0.5)
                .body(1.0, (300.0, 13_000.0), 2.5, 0.8)
                .set(&[("push", 14.5), ("low_cut", 350.0), ("ring_level", 0.0), ("width_from", 0.6)]),
            C,
        ),
        (
            Patch::named("Alarm", "Up", "8 beats")
                .noise(0.0, (300.0, 1000.0), (800.0, 12_000.0), 0.1, 0.5)
                .tone(("Square", 0.45), (3.0, 10.0), 12.0, (2500.0, 7000.0))
                .alarm(5.0, "1/8", 0.0)
                .set(&[("push", 4.6), ("start_level", -14.0), ("width_from", 0.6)]),
            C + 12,
        ),
    ]
}

pub(super) fn falls() -> Vec<(Patch, u8)> {
    vec![
        (
            Patch::named("Downlifter", "Down", "8 beats")
                .noise(0.9, (250.0, 900.0), (350.0, 13_000.0), 0.3, 0.6)
                .tone(("Saw", 0.4), (5.0, 14.0), 24.0, (300.0, 7000.0))
                .set(&[("push", 5.9), ("curve", 0.1), ("start_level", -50.0), ("cut_at_end", 0.0)]),
            C - 12,
        ),
        (
            Patch::named("Long Fall", "Down", "32 beats")
                .noise(1.0, (220.0, 700.0), (300.0, 12_000.0), 0.3, 0.7)
                .set(&[("push", 5.2), ("curve", 0.2), ("start_level", -54.0), ("cut_at_end", 0.0)]),
            C,
        ),
        (
            Patch::named("Air Fall", "Down", "16 beats")
                .noise(1.0, (1500.0, 4000.0), (3000.0, 17_000.0), 0.0, 0.5)
                .set(&[("push", 4.4), ("curve", 0.15), ("start_level", -48.0), ("cut_at_end", 0.0), ("width_from", 0.9)]),
            C,
        ),
    ]
}

/// None of the way's noise or tone.
fn hit(name: &str) -> Patch {
    Patch::named(name, "Hit", "4 beats").set(&[("noise_level", 0.0), ("tone_level", 0.0)])
}

pub(super) fn impacts() -> Vec<(Patch, u8)> {
    vec![
        (hit("Impact").sub(0.9, (110.0, 32.0), 0.8).body(0.8, (250.0, 12_000.0), 2.5, 0.6).set(&[("crack_level", 0.7)]), F_LOW),
        (
            hit("Deep Impact")
                .sub(1.0, (130.0, 32.0), 2.0)
                .body(0.6, (160.0, 7000.0), 5.0, 0.9)
                .set(&[("crack_level", 0.45), ("sub_key", 1.0), ("noise_smooth", 0.8)]),
            F_LOW,
        ),
        (
            hit("Metal Impact")
                .sub(0.5, (110.0, 36.0), 0.6)
                .body(0.4, (400.0, 14_000.0), 2.0, 0.7)
                .set(&[("ring_level", 1.0), ("ring_time", 5.0), ("crack_level", 0.7)]),
            F_LOW + 12,
        ),
        (hit("Sub Drop").sub(1.0, (160.0, 32.0), 1.6).set(&[("sub_key", 1.0)]), F_LOW),
        (
            hit("Crash Wash")
                .noise(0.7, (500.0, 1200.0), (2500.0, 17_000.0), 0.0, 0.35)
                .body(0.5, (1200.0, 18_000.0), 5.0, 1.0)
                .set(&[("crack_level", 0.25), ("width_from", 1.0)]),
            C,
        ),
    ]
}
