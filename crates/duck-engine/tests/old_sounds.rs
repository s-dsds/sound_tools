//! The sounds that songs already use stay what they were, to the last bit.
//!
//! The checksums were taken before Duck took notes. If a change is meant to alter an old sound: it is not. Make a new
//! sound beside it.

mod common;
use common::*;
use duck_engine::params::*;
use duck_engine::{presets, Duck, Settings, Song};

/// How many sounds there were.
const OLD: usize = 14;

/// FNV-1a over the bits of the samples.
fn sum(hash: u64, sound: &[f32]) -> u64 {
    let bytes = sound.iter().flat_map(|x| x.to_bits().to_le_bytes());
    bytes.fold(hash, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3))
}

/// A second and a half of a bass and noise at 174, with kicks of several strengths, a roll and hats in the key.
fn checksum(s: &Settings) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325;
    for rate in [44_100.0, 48_000.0] {
        let frames = (1.5 * rate) as usize;
        let mut x = [noise(frames, -20.0, 5), noise(frames, -20.0, 6)];
        x.iter_mut().for_each(|x| put(x, 0, &sine(55.0, -8.0, frames, rate)));
        let mut key = vec![0.0; frames];
        for (at, level) in [(0.05, 0.0), (0.35, -12.0), (0.6, -24.0), (0.8, -3.0), (0.9, -3.0), (1.0, -3.0), (1.25, -40.0)] {
            put(&mut key, (at * rate) as usize, &kick(level, 0.12, rate));
        }
        for i in 0..7 {
            put(&mut key, (f64::from(i) * 0.21 * rate) as usize, &hat(-14.0, i as u64 + 1, rate));
        }
        let mut duck = Duck::new(rate);
        let y = run_with(&mut duck, s, &x, Some(&key), Some(174.0), rate, 333);
        // Then while things move, and the song stands still.
        let moved = s.with(HIGH.depth, 12.0).with(SPLIT, 240.0).with(WAIT, 90.0).with(THRESHOLD, -30.0);
        duck.set(&moved);
        let (mut l, mut r) = (x[1].clone(), x[0].clone());
        duck.process(&mut l, &mut r, Some([&key, &key]), &Song::default());
        hash = [&y[0], &y[1], &l, &r].into_iter().fold(hash, |h, part| sum(h, part));
    }
    hash
}

#[test]
fn every_old_sound_is_the_same_to_the_last_bit() {
    let mut now: Vec<(&str, u64)> = presets()[..OLD].iter().map(|p| (p.name, checksum(&p.settings()))).collect();
    let both = Settings::default().with(TRIGGER, 2.0).with(BY_LEVEL, 0.5);
    now.push(("Key and beat, by level", checksum(&both)));
    if now != SUMS {
        now.iter().for_each(|(name, sum)| println!("    ({name:?}, {sum:#018x}),"));
    }
    assert!(now == SUMS, "an old sound changed");
}

const SUMS: &[(&str, u64)] = &[
    ("Sub Out of the Way", 0x10aa3cdc5c98c0d5),
    ("Neuro Bass", 0x2f5661e347344500),
    ("Reese and Pads", 0x060d821ae2c2c988),
    ("Gentle Bass Guitar", 0x9af12f14792aa93a),
    ("Hard Dance Pump", 0xf6834b139b91b7b4),
    ("Fast Kick Pump", 0xb5e64832d22c41f1),
    ("House Swell", 0xee090f3d826bc4b3),
    ("Snare Makes Room", 0xd20bc2f7bf0db64f),
    ("Reverb Return", 0x9c7b4013e857bd33),
    ("Harder Hits Duck Deeper", 0x138d1b63d2e61ac1),
    ("Every Beat without a Key", 0x5ea7ed947a4246fb),
    ("Swell on Every Beat", 0x01326e932dfdc121),
    ("Two and Four", 0x495c3e339d9df325),
    ("Chopped Eighths", 0x30c845bc757974c3),
    ("Key and beat, by level", 0xb3aa91a3b2efec5f),
];
