//! How loud the styles are against each other: nobody rides a fader while playing.

mod common;
#[path = "../examples/common/mod.rs"]
mod measure;

use common::{dry_take, every_take, styled};
use measure::{keys, loudness, SR};
use string_engine::{render, Kind};

/// Loudness of one key in a style at the usual touch, in LUFS.
fn level((kind, take): (Kind, usize), style: &str, keys: &[u8]) -> f64 {
    loudness(&render(&dry_take(kind, take), SR, &styled(kind, style, keys, 0.78), 120.0, 1.6))
}

#[test]
#[ignore = "prints"]
fn print_all_levels() {
    for at in every_take() {
        let (kind, take) = at;
        let plain = level(at, kind.styles()[if kind.is_guitar() { 1 } else { 0 }].key, keys(kind));
        let all: String = kind.styles().iter().map(|s| format!(" {} {:+.1}", s.key, level(at, s.key, keys(kind)) - plain)).collect();
        println!("S {kind:?} {take} {plain:.1}:{all}");
        if !kind.is_guitar() {
            let up: String = (28..72).step_by(4).map(|k| format!(" {k}:{:+.1}", level(at, "finger", &[k]) - plain)).collect();
            println!("S   up the neck{up}");
        }
    }
}

#[test]
fn the_styles_are_at_the_levels_they_were_meant_to_have() {
    // Wide enough for all takes. In Deep most of a note is under 100 Hz, where ghosts and knocks have nothing; in
    // Round a harmonic is where the desk is turned up. Bright has less noise in scratches and chucks and more string in a strum.
    let wanted: [(Kind, &str, &[(&str, f64, f64)]); 4] = [
        (Kind::Upright, "finger", &[("ghost", -10.5, -5.0), ("harmonic", -5.5, -1.5), ("knock", -10.5, -1.0), ("bow", -2.5, 5.0)]),
        (Kind::Offbeat, "strum", &[("tremolo", -1.0, 2.0), ("harmonic", -4.5, -0.5), ("scratch", -9.0, -4.0), ("chop", -4.0, -1.0)]),
        (Kind::Wacka, "strum", &[("harmonic", -4.0, 2.0), ("scratch", -12.5, -6.0), ("chuck", -7.0, -2.0), ("shake", 0.0, 4.5)]),
        (Kind::Roots, "finger", &[("harmonic", -4.5, 1.5), ("ghost", -14.0, -7.0), ("octave", 0.0, 3.5)]),
    ];
    std::thread::scope(|scope| {
        for at in every_take() {
            let (_, usual, styles) = wanted.into_iter().find(|w| w.0 == at.0).unwrap();
            scope.spawn(move || {
                let usual = level(at, usual, keys(at.0));
                for (style, low, high) in styles {
                    let off = level(at, style, keys(at.0)) - usual;
                    assert!((*low..=*high).contains(&off), "{at:?} {style}: {off:+.1} dB, wanted {low} to {high}");
                }
            });
        }
    });
}

#[test]
fn a_double_bass_is_heard_up_the_neck_too() {
    for take in 0..Kind::Upright.takes().len() {
        let at = (Kind::Upright, take);
        let low = level(at, "finger", &[33]);
        for key in (28..=68).step_by(4) {
            let off = level(at, "finger", &[key]) - low;
            // On the last fret the finger pulls with all it has. A close microphone takes the side of the lows.
            let least = if key == 68 { -5.5 } else { -4.0 } - if take == 0 { 4.0 } else { 0.0 };
            assert!((least..=3.5).contains(&off), "take {take}, key {key}: {off:+.1} dB against the open A");
        }
    }
}
