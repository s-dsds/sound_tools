//! How loud the styles are against each other: nobody rides a fader while playing.

mod common;
#[path = "../examples/common/mod.rs"]
mod measure;

use common::{dry, styled};
use measure::{keys, loudness, SR};
use string_engine::{render, Kind};

/// Loudness of one key in a style at the usual touch, in LUFS.
fn level(kind: Kind, style: &str, keys: &[u8]) -> f64 {
    loudness(&render(&dry(kind), SR, &styled(kind, style, keys, 0.78), 120.0, 1.6))
}

#[test]
#[ignore = "prints"]
fn print_all_levels() {
    for kind in Kind::INSTRUMENTS {
        let plain = level(kind, kind.styles()[if kind.is_guitar() { 1 } else { 0 }].key, keys(kind));
        let all: String = kind.styles().iter().map(|s| format!(" {} {:+.1}", s.key, level(kind, s.key, keys(kind)) - plain)).collect();
        println!("S {kind:?} {plain:.1}:{all}");
        if !kind.is_guitar() {
            let up: String = (28..72).step_by(4).map(|k| format!(" {k}:{:+.1}", level(kind, "finger", &[k]) - plain)).collect();
            println!("S   up the neck{up}");
        }
    }
}

#[test]
fn the_styles_are_at_the_levels_they_were_meant_to_have() {
    let wanted: [(Kind, &str, &[(&str, f64, f64)]); 4] = [
        (Kind::Upright, "finger", &[("ghost", -8.5, -5.0), ("harmonic", -4.5, -1.5), ("knock", -6.0, -1.0), ("bow", -2.5, 5.0)]),
        (Kind::Offbeat, "strum", &[("tremolo", -1.0, 2.0), ("harmonic", -4.5, -1.5), ("scratch", -9.0, -4.5), ("chop", -4.0, -1.0)]),
        (Kind::Wacka, "strum", &[("harmonic", -4.0, 2.0), ("scratch", -10.0, -6.0), ("chuck", -6.5, -2.5), ("shake", 0.0, 4.5)]),
        (Kind::Roots, "finger", &[("harmonic", -4.5, -1.5), ("ghost", -14.0, -7.0), ("octave", 0.0, 3.5)]),
    ];
    std::thread::scope(|scope| {
        for (kind, usual, styles) in wanted {
            scope.spawn(move || {
                let usual = level(kind, usual, keys(kind));
                for (style, low, high) in styles {
                    let off = level(kind, style, keys(kind)) - usual;
                    assert!((*low..=*high).contains(&off), "{kind:?} {style}: {off:+.1} dB, wanted {low} to {high}");
                }
            });
        }
    });
}

#[test]
fn a_double_bass_is_heard_up_the_neck_too() {
    let low = level(Kind::Upright, "finger", &[33]);
    for key in (28..=68).step_by(4) {
        let off = level(Kind::Upright, "finger", &[key]) - low;
        // On the last fret the finger pulls with all it has.
        let least = if key == 68 { -5.5 } else { -4.0 };
        assert!((least..=2.5).contains(&off), "key {key}: {off:+.1} dB against the open A");
    }
}
