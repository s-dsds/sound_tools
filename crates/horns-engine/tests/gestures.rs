//! Each articulation does what it says, heard from outside.

mod common;
use common::*;
use horns_engine::measure::{centroid, db, rms};
use horns_engine::render::{render, RenderNote};
use horns_engine::{Articulation, Expression};

/// Trumpet, trombone and saxophone with a key in the middle of each.
const MIDDLE: [(usize, u8); 3] = [(0, 67), (1, 55), (2, 58)];

#[test]
fn a_fall_drops_in_pitch_and_level_after_the_note_is_let_go() {
    for (who, key) in MIDDLE {
        let patch = alone(who).with(&format!("{}_fall", WHO[who]), 8.0).with(&format!("{}_fall_time", WHO[who]), 500.0);
        let x = played(&patch, key, 0.8, 0.5, 1.4, Articulation::Fall);
        let at = |t: f64, near: f64| off(&x, key, t, near).unwrap_or(f64::NAN);
        let (held, early, late) = (at(0.45, 0.0), at(0.70, -1.5), at(0.84, -4.3));
        assert!(held.abs() < 0.1, "{}: {held}", WHO[who]);
        assert!((-3.5..-0.7).contains(&early) && (-7.0..-2.5).contains(&late), "{}: {early:.2} {late:.2}", WHO[who]);
        let level = |a, b| db(rms(part(&x, a, b)));
        assert!(level(0.92, 0.98) < level(0.4, 0.5) - 6.0 && level(1.2, 1.4) < -70.0, "{} {}", level(0.92, 0.98), level(1.2, 1.4));
    }
}

#[test]
fn a_doit_rises() {
    for (who, key) in MIDDLE {
        let patch = alone(who).with(&format!("{}_doit", WHO[who]), 5.0).with(&format!("{}_doit_time", WHO[who]), 400.0);
        let x = played(&patch, key, 0.8, 0.5, 1.2, Articulation::Doit);
        let up = off(&x, key, 0.75, 2.8).unwrap_or(f64::NAN);
        assert!((1.5..4.5).contains(&up), "{}: {up:.2}", WHO[who]);
    }
}

#[test]
fn a_scoop_comes_up_from_below() {
    for (who, key) in MIDDLE {
        let patch = alone(who).with(&format!("{}_scoop", WHO[who]), 2.0).with(&format!("{}_scoop_time", WHO[who]), 600.0);
        let x = played(&patch, key, 0.8, 1.0, 0.9, Articulation::Scoop);
        let (early, late) = (off(&x, key, 0.12, -1.4).unwrap_or(f64::NAN), off(&x, key, 0.8, 0.0).unwrap_or(f64::NAN));
        assert!((-2.0..-0.8).contains(&early) && late.abs() < 0.12, "{}: {early:.2} {late:.2}", WHO[who]);
    }
}

#[test]
fn a_stab_is_short_however_long_the_key_is_held() {
    for (who, key) in MIDDLE {
        let x = played(&alone(who).with("stab", 100.0), key, 0.9, 1.0, 1.0, Articulation::Stab);
        let level = |a, b| db(rms(part(&x, a, b)));
        assert!(level(0.03, 0.1) > level(0.16, 0.25) + 25.0, "{}: {} {}", WHO[who], level(0.03, 0.1), level(0.16, 0.25));
    }
}

#[test]
fn a_shake_goes_back_and_forth_between_two_notes() {
    let patch = alone(0).with("trumpet_shake", 2.0).with("trumpet_shake_rate", 5.0);
    let x = played(&patch, 67, 0.8, 1.5, 1.5, Articulation::Shake);
    let track: Vec<f64> = (0..50).filter_map(|i| off(&x, 67, 0.4 + 0.02 * f64::from(i), 1.0)).collect();
    let (low, high) = (track.iter().filter(|v| **v < 0.5).count(), track.iter().filter(|v| **v > 1.5).count());
    assert!(track.len() > 40 && low > 10 && high > 10, "{track:.1?}");
    let turns = track.windows(2).filter(|w| (w[0] < 1.0) != (w[1] < 1.0)).count();
    assert!((8..=11).contains(&turns), "five times a second: {turns}");
}

/// Strength of `hz` in the loudness of a held note, against its mean.
fn beat(x: &[f32], hz: f64) -> f64 {
    let l = levels(x, 0.002);
    let mean = l.iter().sum::<f64>() / l.len() as f64;
    let turn = |i: usize| std::f64::consts::TAU * hz * 0.002 * i as f64;
    let (re, im) = l.iter().enumerate().fold((0.0, 0.0), |(re, im), (i, v)| (re + (v - mean) * turn(i).cos(), im + (v - mean) * turn(i).sin()));
    2.0 * re.hypot(im) / l.len() as f64 / mean
}

#[test]
fn a_growl_flutters_at_its_rate() {
    for (who, key) in [(0, 67), (1, 55)] {
        let patch = alone(who).with(&format!("{}_growl", WHO[who]), 0.8).with(&format!("{}_growl_rate", WHO[who]), 25.0);
        let growl = played(&patch, key, 0.8, 1.5, 1.5, Articulation::Growl);
        let plain = played(&patch, key, 0.8, 1.5, 1.5, Articulation::Plain);
        // The rate wanders a little.
        let most = |x: &[f32]| (20..=31).map(|f| beat(part(x, 0.3, 0.55), f64::from(f))).fold(0.0, f64::max);
        assert!(most(&growl) > 0.15 && most(&plain) < 0.03, "{}: {:.3} {:.3}", WHO[who], most(&growl), most(&plain));
    }
}

#[test]
fn the_growl_of_the_saxophone_puts_a_voice_between_the_partials() {
    let patch = alone(2).with("sax_growl", 0.8).with("sax_growl_rate", 90.0);
    let rough = |how| {
        let x = played(&patch, 58, 0.8, 1.5, 1.5, how);
        beat(part(&x, 0.3, 0.7), 90.0).max(beat(part(&x, 0.3, 0.7), 86.0)).max(beat(part(&x, 0.3, 0.7), 94.0))
    };
    assert!(rough(Articulation::Growl) > 4.0 * rough(Articulation::Plain), "{} {}", rough(Articulation::Growl), rough(Articulation::Plain));
}

#[test]
fn vibrato_comes_in_late() {
    for (who, key) in MIDDLE {
        let set = |p: horns_engine::Patch, k: &str, v: f32| p.with(&format!("{}_{k}", WHO[who]), v);
        let patch = set(set(set(alone(who), "vib_depth", 40.0), "vib_delay", 500.0), "vib_rate", 5.0);
        let x = note(&patch, key, 0.7, 3.0, 2.2);
        let swing = |from: f64| {
            let v: Vec<f64> = (0..40).filter_map(|i| off(&x, key, from + 0.0075 * f64::from(i), 0.0)).collect();
            v.iter().copied().fold(f64::MIN, f64::max) - v.iter().copied().fold(f64::MAX, f64::min)
        };
        let (before, after) = (swing(0.17), swing(1.5));
        assert!(before < 0.15 && after > 0.4 && after < 1.1, "{}: {before:.2} {after:.2}", WHO[who]);
    }
}

#[test]
fn a_swell_drops_and_grows_again_brighter() {
    let patch = alone(0).with("swell_time", 800.0);
    let x = played(&patch, 65, 0.8, 1.5, 1.4, Articulation::Swell);
    let level = |a, b| db(rms(part(&x, a, b)));
    let (hit, dip, end) = (level(0.02, 0.07), level(0.2, 0.3), level(1.1, 1.3));
    assert!(dip < hit - 6.0 && end > dip + 10.0, "{hit:.1} {dip:.1} {end:.1}");
    let bright = |a, b| centroid(part(&x, a, b), horns_engine::horn::hz(65.0), SR);
    assert!(bright(1.1, 1.3) > 1.3 * bright(0.2, 0.35), "{} {}", bright(1.1, 1.3), bright(0.2, 0.35));
}

#[test]
fn a_crescendo_is_written_with_the_volume_expression() {
    let mut e = playing(&alone(0));
    e.note_on(65, 0.8);
    e.expression(Some(65), Expression::Volume, 0.25);
    let soft = run(&mut e, 0.6)[0].clone();
    for i in 0..=100 {
        e.expression(Some(65), Expression::Volume, 0.25 + 0.0075 * i as f32);
        run(&mut e, 0.005);
    }
    let loud = run(&mut e, 0.4)[0].clone();
    let (a, b) = (part(&soft, 0.3, 0.6), &loud[..]);
    assert!(db(rms(b)) > db(rms(a)) + 9.0, "{} {}", db(rms(a)), db(rms(b)));
    let f = horns_engine::horn::hz(65.0);
    assert!(centroid(b, f, SR) > 1.25 * centroid(a, f, SR), "brighter, not only louder");
}

#[test]
fn notes_that_overlap_in_solo_are_slurred_and_the_trombone_slides() {
    for (who, key) in MIDDLE {
        let patch = alone(who).pick("mode", "Solo").with("slide", 200.0).with("slur", 15.0);
        let line = |beats: f64| render(&patch, SR, &[RenderNote::new(0.0, beats, key, 0.7), RenderNote::new(0.5, 0.6, key + 5, 0.7)], 60.0, 1.1)[0].clone();
        let (tied, apart) = (line(0.55), line(0.44));
        let quietest = |x: &[f32]| levels(part(x, 0.40, 0.62), 0.01).into_iter().fold(f64::MAX, f64::min);
        assert!(quietest(&tied) > 5.0 * quietest(&apart), "{}: no gap: {} {}", WHO[who], quietest(&tied), quietest(&apart));
        let there = off(&tied, key, 0.95, 5.0).unwrap_or(f64::NAN);
        assert!((there - 5.0).abs() < 0.12, "{}: {there:.2}", WHO[who]);
        // Halfway through the slide the trombone is between the notes, the others have arrived.
        let halfway = off(&tied, key, 0.6, if who == 1 { 2.5 } else { 5.0 }).unwrap_or(f64::NAN);
        assert!(if who == 1 { (1.0..4.2).contains(&halfway) } else { (halfway - 5.0).abs() < 0.3 }, "{}: {halfway:.2}", WHO[who]);
    }
}

#[test]
fn letting_go_in_solo_goes_back_to_the_key_still_down() {
    let mut e = playing(&alone(0).pick("mode", "Solo"));
    e.note_on(60, 0.7);
    run(&mut e, 0.3);
    e.note_on(67, 0.7);
    run(&mut e, 0.3);
    e.note_off(67);
    let [x, _] = run(&mut e, 0.5);
    assert!(off(&x, 60, 0.4, 0.0).is_some_and(|o| o.abs() < 0.1));
    e.note_off(60);
    run(&mut e, 0.5);
    assert!(e.is_idle());
}
