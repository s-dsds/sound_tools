//! The settings songs already use, to the last bit: whatever is added to Strip must not move them.

mod common;
use common::*;
use strip_engine::{Settings, Strip};

const BEFORE: [&str; 42] = [
    "As It Is", "Clean Master", "Loud Master", "Dub Master", "Rave Master", "Warm Tape Master", "Glue", "Drum Bus", "Drum Bus Crushed",
    "Break Glue", "Kick Round", "Kick Hard", "Snare Crack", "Snare Fat", "Hats Tidy", "Bass Mono Low End", "Bass Ducked by Key",
    "Bass Lightly Ducked by Key", "Bass Tube", "Sub Only", "Dub Bass", "Pad Ducked by Key", "Pump by Key", "Keys Warm", "Pluck Forward",
    "Skank Chop", "Air", "Wide Strings", "Echo Return", "Make Room", "Telephone", "Pocket Radio", "Old Loudspeaker", "Sweep Up Start",
    "Sweep Down Start", "Under Water", "Torn Apart", "Nothing but the Limiter", "Nothing but Mono Below 120", "Rumble Out", "Mono Check",
    "Even Level",
];

/// Blows of a drum over noise.
fn input() -> Stereo {
    [1, 2].map(|seed| {
        let hit = |i: usize| (i % 9000) as f64 / SR;
        let drum = |i: usize| (0.9 * (-hit(i) * 18.0).exp() * (std::f64::consts::TAU * 70.0 * hit(i)).cos()) as f32;
        pink(36_000, -24.0, seed).iter().enumerate().map(|(i, x)| x + drum(i)).collect()
    })
}

fn add(sum: &mut u64, y: &Stereo) {
    for x in y.iter().flatten() {
        *sum = (*sum ^ u64::from(x.to_bits())).wrapping_mul(0x100_0000_01b3);
    }
}

/// Every one of these sounds by itself, and then all in turn through one strip while it plays.
fn all() -> u64 {
    let (x, mut sum) = (input(), 0xcbf2_9ce4_8422_2325u64);
    let key = [x[1].clone(), x[0].clone()];
    let of = |name: &str| strip_engine::presets::find(name).unwrap_or_else(|| panic!("{name} is gone")).settings();
    for name in BEFORE {
        for rate in [44_100.0, 48_000.0] {
            add(&mut sum, &run_with(&mut Strip::new(rate), &of(name), &x, Some(&key), 256));
        }
    }
    let mut strip = Strip::new(SR);
    for name in BEFORE {
        add(&mut sum, &run_with(&mut strip, &of(name), &x, Some(&key), 333));
    }
    add(&mut sum, &run_with(&mut strip, &Settings::off(), &x, None, 64));
    sum
}

/// Sines and powers come from the system, so the number holds on the machine it was taken on:
/// `cargo test --release -p strip-engine --test unchanged -- --ignored`.
#[test]
#[ignore]
fn every_sound_is_what_it_was_before_shape_and_tamer() {
    assert_eq!(all(), 10_448_046_070_637_895_402);
}
