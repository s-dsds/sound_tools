//! The factory's sounds: enough of them, each itself, all about as loud.

mod common;
use common::{db, peak, SR};
use keys_engine::presets::phrase;
use keys_engine::{factory_patches, render};
use std::collections::HashSet;

/// A second-order filter, b0 b1 b2 a1 a2.
fn filter(x: &[f32], [b0, b1, b2, a1, a2]: [f64; 5]) -> Vec<f32> {
    let (mut z1, mut z2) = (0.0f64, 0.0f64);
    x.iter()
        .map(|&x| {
            let x = f64::from(x);
            let y = b0 * x + z1;
            z1 = b1 * x - a1 * y + z2;
            z2 = b2 * x - a2 * y;
            y as f32
        })
        .collect()
}

/// Loudness in LUFS after ITU-R BS.1770 (its coefficients for 48 kHz), over the stretches of 0.4 s that
/// are at most 8 dB under the loudest: rests between chops do not count.
fn loudness(sound: &[Vec<f32>; 2]) -> f64 {
    const SHELF: [f64; 5] = [1.535_124_859_586_97, -2.691_696_189_406_38, 1.198_392_810_852_85, -1.690_659_293_182_41, 0.732_480_774_215_85];
    const HIGH: [f64; 5] = [1.0, -2.0, 1.0, -1.990_047_454_833_98, 0.990_072_250_366_21];
    let sides = sound.each_ref().map(|x| filter(&filter(x, SHELF), HIGH));
    let blocks: Vec<f64> = (0..(sides[0].len() - 19_200) / 4800)
        .map(|i| sides.iter().map(|x| common::rms(&x[i * 4800..i * 4800 + 19_200]).powi(2)).sum())
        .collect();
    let gate = blocks.iter().copied().fold(0.0, f64::max) * 10f64.powf(-0.8);
    let loud: Vec<f64> = blocks.into_iter().filter(|b| *b >= gate).collect();
    -0.691 + 10.0 * (loud.iter().sum::<f64>() / loud.len() as f64).max(1e-12).log10()
}

/// What all of them are set to.
const TARGET: f64 = -19.0;

/// Plays every preset of one instrument its phrase.
fn check(model: f32) {
    let mut bad = Vec::new();
    for patch in factory_patches().iter().filter(|p| p.get("keys_model") == model) {
        let p = phrase(patch);
        // The first bars tell; the rest repeats them.
        let sound = render(patch, SR, &p.notes, p.bpm, p.seconds.min(5.0));
        let (loud, top) = (loudness(&sound), peak(&sound[0]).max(peak(&sound[1])));
        let volume = patch.get("master_volume");
        println!("{:<20} {loud:6.1} LUFS, peak {:5.1} dB, volume {volume:.1} -> {:.1}", patch.name, db(f64::from(top)), f64::from(volume) + TARGET - loud);
        if (loud - TARGET).abs() > 1.0 || top > 0.9 {
            bad.push(&patch.name);
        }
    }
    assert!(bad.is_empty(), "{bad:?}");
}

#[test]
fn every_tine_preset_is_as_loud_as_the_others_and_none_clips() {
    check(common::TINE);
}

#[test]
fn every_reed_preset_is_as_loud_as_the_others_and_none_clips() {
    check(common::REED);
}

#[test]
fn every_string_preset_is_as_loud_as_the_others_and_none_clips() {
    check(common::STRINGS);
}

#[test]
fn there_are_enough_of_each_and_no_two_alike() {
    let all = factory_patches();
    assert!(all.len() > 30, "{}", all.len());
    assert_eq!(all.iter().map(|p| &p.name).collect::<HashSet<_>>().len(), all.len());
    for (model, least) in [(0.0, 10), (1.0, 8), (2.0, 10)] {
        assert!(all.iter().filter(|p| p.get("keys_model") == model).count() >= least);
    }
    for (i, a) in all.iter().enumerate() {
        assert!(all[i + 1..].iter().all(|b| a.values != b.values), "{}", a.name);
        let mut clean = a.clone();
        clean.sanitize();
        assert_eq!(&clean, a);
    }
}
