//! The factory sounds: enough of them, all to be heard, none too loud, and all about as loud.

mod common;
use common::*;
use raver_engine::params::{index, CHORD_KIND};
use raver_engine::{presets, render, Patch};
use std::collections::BTreeSet;
use std::sync::LazyLock;

/// Every sound on its own phrase, rendered once for all the tests that listen.
static PLAYED: LazyLock<Vec<loudness::Sound>> = LazyLock::new(|| {
    let play = |p: &presets::Preset| render(&p.patch, SR, &p.phrase.notes(), p.phrase.bpm, p.phrase.seconds());
    presets::factory().iter().map(play).collect()
});

#[test]
fn there_are_enough_of_every_kind_and_their_names_differ() {
    let all = presets::factory();
    assert!(all.len() >= 48, "{}", all.len());
    let names: BTreeSet<&str> = all.iter().map(|p| p.patch.name.as_str()).collect();
    assert_eq!(names.len(), all.len());
    for group in presets::GROUPS {
        assert!(all.iter().filter(|p| p.patch.group == group).count() >= 6, "{group}");
    }
    // Two sounds that are the same but for their name and level would be one too many.
    let mut bodies = BTreeSet::new();
    for p in all {
        let mut v = p.patch.values;
        v[raver_engine::params::VOLUME] = 0.0;
        assert!(bodies.insert(v.map(f32::to_bits)), "{} is another sound again", p.patch.name);
    }
    assert!(all.iter().filter(|p| p.patch.group == "Stabs").all(|p| index(&p.patch.values, CHORD_KIND) > 0), "a stab is a chord");
}

#[test]
fn every_sound_is_heard_does_not_clip_and_is_about_as_loud_as_the_others() {
    let mut wrong = Vec::new();
    for (p, sound) in presets::factory().iter().zip(PLAYED.iter()) {
        assert!(sound.iter().flatten().all(|x| x.is_finite()));
        let (loud, top) = (loudness::loudness(sound), db(loudness::peak(sound)));
        // Kicks and plucks are held back by their peaks and may be softer to the meter.
        if !(-22.0..=-14.0).contains(&loud) || top > -1.0 || !(loud > -16.5 || top > -3.0) {
            wrong.push(format!("{}: {loud:.1} LUFS, peak {top:.1} dB", p.patch.name));
        }
        // And nothing stays behind.
        let tail = &sound[0][sound[0].len() - 480..];
        assert!(peak(tail) < 0.05, "{} still sounds at the end", p.patch.name);
        let dc = sound[0].iter().sum::<f32>() / sound[0].len() as f32;
        assert!(dc.abs() < 0.005, "{}: dc {dc}", p.patch.name);
    }
    assert!(wrong.is_empty(), "run the raver-levels example again:\n{}", wrong.join("\n"));
}

#[test]
fn every_sound_survives_its_file() {
    for p in presets::factory() {
        assert_eq!(Patch::from_json(p.patch.to_json().as_bytes()).as_ref(), Ok(&p.patch));
    }
}

#[test]
fn kicks_fall_to_their_note() {
    for p in presets::factory().iter().filter(|p| p.patch.group == "Kicks") {
        let x = hold(&p.patch, &[33], 0.6);
        let part = |hz: f64, from: usize| partial(&x[from..from + 7200], hz);
        // From a tenth of a second on, 55 Hz is the strongest thing in the bottom.
        let own = part(55.0, 4800);
        assert!(own > 0.01 && own > 1.5 * part(82.0, 4800) && own > 1.5 * part(36.0, 4800), "{}: {own}", p.patch.name);
    }
}

#[test]
fn wide_sounds_survive_mono() {
    for (p, [l, r]) in presets::factory().iter().zip(PLAYED.iter()) {
        let mono: Vec<f32> = l.iter().zip(r).map(|(l, r)| 0.5 * (l + r)).collect();
        let loss = db(rms(&mono)) - db((0.5 * (rms(l).powi(2) + rms(r).powi(2))).sqrt());
        assert!(loss > -4.0, "{} loses {loss:.1} dB in mono", p.patch.name);
    }
}
