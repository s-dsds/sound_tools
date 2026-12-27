//! The factory's sounds: there are enough, they differ, and each plays its phrase as loud as the
//! others.

mod common;

use bubble_engine::params::TABLE;
use bubble_engine::{factory, render, Patch, Preset};
use common::{db, peak, rms, SR};
use std::collections::HashSet;

fn play(p: &Preset) -> [Vec<f32>; 2] {
    let line = p.phrase.line();
    render(&p.patch, SR, &line.notes, &line.changes, line.bpm, line.beats * 60.0 / line.bpm)
}

fn biquad([b0, b1, b2, a1, a2]: [f64; 5], x: &[f64]) -> Vec<f64> {
    let (mut z1, mut z2) = (0.0, 0.0);
    x.iter()
        .map(|x| {
            let y = b0 * x + z1;
            z1 = b1 * x - a1 * y + z2;
            z2 = b2 * x - a2 * y;
            y
        })
        .collect()
}

/// Loudness in LUFS after ITU-R BS.1770 (its coefficients are for 48 kHz), of the stretches of
/// 0.4 s that are at most 6 dB under the loudest one.
fn loudness(sound: &[Vec<f32>; 2]) -> f64 {
    const SHELF: [f64; 5] = [1.535_124_859_586_97, -2.691_696_189_406_38, 1.198_392_810_852_85, -1.690_659_293_182_41, 0.732_480_774_215_85];
    const HIGH: [f64; 5] = [1.0, -2.0, 1.0, -1.990_047_454_833_98, 0.990_072_250_366_21];
    let sides = sound.each_ref().map(|x| biquad(HIGH, &biquad(SHELF, &x.iter().map(|v| f64::from(*v)).collect::<Vec<_>>())));
    let blocks: Vec<f64> = (0..(sides[0].len() - 19_200) / 4800 + 1)
        .map(|i| sides.iter().map(|x| x[i * 4800..i * 4800 + 19_200].iter().map(|v| v * v).sum::<f64>() / 19_200.0).sum())
        .collect();
    let gate = 0.25 * blocks.iter().copied().fold(0.0, f64::max);
    let loud: Vec<f64> = blocks.into_iter().filter(|b| *b >= gate).collect();
    -0.691 + 10.0 * (loud.iter().sum::<f64>() / loud.len() as f64).log10()
}

#[test]
fn there_are_at_least_thirty_two_with_names_of_their_own_and_nothing_out_of_range() {
    assert!(factory().len() >= 32, "{}", factory().len());
    let names: HashSet<_> = factory().iter().map(|p| p.patch.name.to_lowercase()).collect();
    assert_eq!(names.len(), factory().len());
    for (i, p) in factory().iter().enumerate() {
        for (v, param) in p.patch.values.iter().zip(&TABLE) {
            assert_eq!(*v, param.spec.sanitize(*v), "{}: {}", p.patch.name, param.spec.key);
        }
        assert_eq!(Patch::from_json(p.patch.to_json().as_bytes()).unwrap(), p.patch);
        assert!(factory()[..i].iter().all(|q| q.patch.values != p.patch.values), "{} is there twice", p.patch.name);
    }
}

#[test]
fn every_preset_plays_its_phrase_within_three_decibels_of_the_same_loudness() {
    let mut wrong = Vec::new();
    for p in factory() {
        let x = play(p);
        let (loud, top) = (loudness(&x), x.iter().map(|x| peak(x)).fold(0.0, f32::max));
        println!("{:26} {loud:6.1} LUFS, peak {:5.1} dB", p.patch.name, db(f64::from(top)));
        if (loud + 18.0).abs() > 1.5 || top > 0.9 {
            wrong.push(format!("{}: {loud:.1} LUFS, peak {top:.2}", p.patch.name));
        }
        let middle = x[0].iter().map(|v| f64::from(*v)).sum::<f64>() / x[0].len() as f64;
        assert!(middle.abs() < 0.003, "{}: it leans by {middle}", p.patch.name);
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn a_bubble_is_short_and_a_pad_rings_on() {
    let tail = |name: &str| {
        let p = factory().iter().find(|p| p.patch.name == name).unwrap();
        let mut e = common::engine(&p.patch);
        e.note_on(60, 0.8);
        let on = common::run(&mut e, 0.6);
        e.note_off(60);
        common::run(&mut e, 0.05);
        db(rms(&common::run(&mut e, 0.1)) / rms(&on[19_200..]))
    };
    assert!(tail("The Bubble") < -40.0, "{}", tail("The Bubble"));
    assert!(tail("Dub Pad") > -8.0, "{}", tail("Dub Pad"));
}
