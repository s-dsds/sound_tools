//! The factory sounds: the sixteen of them, all to be heard, and all about as loud.

mod common;
use common::*;
use std::collections::BTreeSet;
use sweep_engine::params::VOLUME;
use sweep_engine::{presets, render, Patch};

#[test]
fn there_are_sixteen_and_no_two_are_the_same() {
    let all = presets::factory();
    assert_eq!(all.len(), 16);
    let names: BTreeSet<&str> = all.iter().map(|p| p.patch.name.as_str()).collect();
    assert_eq!(names.len(), all.len());
    let bodies: BTreeSet<_> = all.iter().map(|p| p.patch.clone().with("volume", 0.0).values.map(f32::to_bits)).collect();
    assert_eq!(bodies.len(), all.len());
    for p in all {
        assert_eq!(Patch::from_json(p.patch.to_json().as_bytes()).as_ref(), Ok(&p.patch));
        // The ceiling lies before the volume: so no tempo, key or number of notes takes a sound over -1 dBFS.
        assert!(p.patch.values[VOLUME] <= 0.0, "{}: more push, less volume", p.patch.name);
        assert!(presets::GROUPS.contains(&p.patch.group.as_str()));
    }
}

#[test]
fn they_are_all_about_as_loud_and_leave_nothing_behind() {
    let mut wrong = Vec::new();
    for p in presets::factory() {
        let sound = render(&p.patch, SR, &p.phrase.notes(), p.phrase.bpm, p.phrase.seconds());
        let (loud, top) = (loudness::loudness(&sound), db(f64::from(loudness::peak(&sound))));
        println!("{:<20} {loud:>6.1} LUFS, peak {top:>5.1} dB", p.patch.name);
        // A lone sine that falls to 32 Hz has no more loudness to give.
        // And one that swells for half a second is loud for a moment only.
        let apart = ["Sub Drop", "Suck In"].contains(&p.patch.name.as_str());
        if (!apart && (loud - LOUD).abs() > 1.5) || top > -1.0 || loud < LOUD - 8.0 {
            wrong.push(format!("{}: {loud:.1} LUFS, peak {top:.1} dB", p.patch.name));
        }
        assert!(sound[0][sound[0].len() - 480..].iter().all(|x| *x == 0.0), "{} still sounds at the end", p.patch.name);
        let dc = mid(&sound).iter().sum::<f64>() / sound[0].len() as f64;
        assert!(dc.abs() < 0.01, "{}: dc {dc}", p.patch.name);
    }
    assert!(wrong.is_empty(), "run the sweep-levels example again:\n{}", wrong.join("\n"));
}

/// As in `examples/levels.rs`.
const LOUD: f32 = -14.0;
