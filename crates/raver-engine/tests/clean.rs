//! The clean distortion, the low cut and the air while notes begin, end, are cut and change.

mod common;

use common::*;
use raver_engine::params::index_of;
use raver_engine::render::engine;
use raver_engine::{presets, Patch};

/// The largest step from one sample to the next.
fn jump(x: &[f32]) -> f32 {
    x.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f32::max)
}

fn driven(kind: &str, place: &str) -> Patch {
    bare().pick("dist", kind).with("dist_drive", 40.0).pick("dist_place", place).pick("dist_quality", "Clean")
}

#[test]
fn a_bent_note_ends_without_a_step_although_the_distortion_is_late() {
    for rate in [44_100.0, 48_000.0, 96_000.0] {
        for place in ["Each note", "Together"] {
            // Quiet: only the end of its release is not clipped flat.
            let mut e = engine(&driven("Hard clip", place).with("env1_release", 5.0).with("osc1_level", 0.02), rate);
            e.note_on(note(45), 1.0);
            let [x, _] = run(&mut e, 9600);
            off(&mut e, 45);
            let [y, _] = run(&mut e, 9600);
            assert!(jump(&y) < 1.3 * jump(&x[2000..]), "{place} at {rate}: {} after {}", jump(&y), jump(&x[2000..]));
            assert_eq!(e.telemetry().voices, 0);
            assert!(peak(&y[(0.012 * rate) as usize..]) < 0.1 * peak(&x), "{place} at {rate}: goes on");
        }
    }
}

#[test]
fn stacked_chords_that_steal_voices_make_no_clicks() {
    // A little bend, so that the sum of forty sines stays a smooth wave whose steps say something.
    for (place, drive) in [("Each note", 6.0), ("Together", 0.0)] {
        let patch = driven("Tube", place).with("dist_drive", drive).with("low_cut", 180.0).with("air", 0.6).with("volume", -14.0);
        let patch = patch.with("osc1_level", 0.3).with("env1_attack", 3.0).with("env1_release", 30.0);
        let mut e = engine(&patch, SR);
        let mut held = 0.0f32;
        let mut out = Vec::new();
        for i in 0..24u8 {
            for add in [0, 4, 7, 11, 14] {
                e.note_on(note(50 + i % 7 + add), 1.0);
            }
            out.extend(run(&mut e, 1777).into_iter().next().unwrap());
            assert!(e.telemetry().voices <= 16);
            if i == 10 {
                // The same stack left alone.
                let [x, _] = run(&mut e, 48_000);
                held = jump(&x[4800..]);
                out.extend(x);
            }
        }
        let worst = jump(&out);
        assert!(worst < 2.0 * held, "{place}: steps of {worst} while notes are cut, {held} while they are held");
    }
}

#[test]
fn a_note_that_grows_wide_goes_on_without_a_step() {
    let mut e = engine(&driven("Tube", "Each note").with("dist_drive", 12.0).with("unison", 3.0).with("spread", 0.0), SR);
    e.note_on(note(57), 1.0);
    let [l, r] = run(&mut e, 9601);
    assert_eq!(l, r);
    e.set_value(index_of("spread").unwrap(), 0.9);
    let [x, y] = run(&mut e, 9600);
    assert_ne!(x, y);
    let mut right = r[4800..].to_vec();
    let before = jump(&right);
    right.extend(&y);
    assert!(jump(&right) < 1.4 * before, "{} after {before}", jump(&right));
}

#[test]
fn drive_and_mix_can_be_moved_while_it_sounds() {
    let moved = |quality: &str| {
        let mut e = engine(&driven("Tube", "Together").pick("dist_quality", quality).with("dist_drive", 6.0), SR);
        e.note_on(note(45), 1.0);
        let mut out = run(&mut e, 9600)[0][4800..].to_vec();
        for (key, value) in [("dist_drive", 24.0), ("dist_mix", 0.2), ("low_cut", 300.0), ("air", 1.0), ("low_cut", 20.0), ("air", 0.0)] {
            e.set_value(index_of(key).unwrap(), value);
            out.extend(run(&mut e, 4800).into_iter().next().unwrap());
        }
        // Clicks are heard over everything the note itself has.
        let rough: Vec<f32> = out.windows(4).map(|w| w[3] - 3.0 * w[2] + 3.0 * w[1] - w[0]).collect();
        peak(&rough)
    };
    let clean = moved("Clean");
    assert!(clean < 0.02, "{clean}, classic {}", moved("Classic"));
}

#[test]
fn straight_through_the_clean_one_is_the_plain_sound_a_little_later() {
    let saw = Patch::init().with("drift", 0.0).with("cutoff", 6000.0);
    let plain = hold(&saw, &[57], 0.3);
    for place in ["Each note", "Together"] {
        let patch = saw.clone().pick("dist", "Hard clip").with("dist_mix", 0.0).pick("dist_place", place).pick("dist_quality", "Clean");
        let clean = hold(&patch, &[57], 0.3);
        for n in 1..=30 {
            let level = |x: &[f32]| partial(&x[4800..], f64::from(n) * hz(57.0));
            let change = 20.0 * (level(&clean) / level(&plain)).log10();
            assert!(change.abs() < 0.1, "{place}: partial {n} by {change} dB");
        }
    }
}

#[test]
fn the_new_sounds_end_in_exact_silence_and_play_at_every_rate() {
    for p in presets::factory().iter().filter(|p| p.patch.group == "Hard & Wide") {
        for rate in [44_100.0, 48_000.0, 96_000.0, 192_000.0] {
            let mut e = engine(&p.patch, rate);
            for key in [55, 62, 70] {
                e.note_on(note(key), 1.0);
            }
            let [l, r] = run(&mut e, (0.1 * rate) as usize);
            assert!(peak(&l) > 0.02 && peak(&l).max(peak(&r)) < 1.0, "{} at {rate}: {}", p.patch.name, peak(&l));
            e.all_notes_off();
            run(&mut e, (1.5 * rate) as usize);
            assert!(e.is_idle() && run(&mut e, 500).iter().flatten().all(|x| *x == 0.0), "{} at {rate}", p.patch.name);
        }
    }
}

/// Frames by which `b` comes after `a`.
fn late(a: &[f32], b: &[f32]) -> usize {
    let far = |by: usize| a.iter().zip(&b[by..]).map(|(a, b)| f64::from(a - b).powi(2)).sum::<f64>();
    (0..60).min_by(|a, b| far(*a).total_cmp(&far(*b))).unwrap()
}

#[test]
fn it_is_as_late_as_it_says_and_only_when_it_is_heard() {
    let saw = Patch::init().with("drift", 0.0).with("cutoff", 6000.0);
    for (rate, frames) in [(44_100.0, 18), (48_000.0, 18), (96_000.0, 36)] {
        let play = |patch: &Patch| {
            let mut e = engine(patch, rate);
            let told = e.latency();
            e.note_on(note(57), 1.0);
            (told, run(&mut e, 9600).into_iter().next().unwrap())
        };
        let (told, plain) = play(&saw);
        assert_eq!(told, 0);
        assert_eq!(engine(&saw.clone().pick("dist_quality", "Clean"), rate).latency(), 0, "no distortion, no delay");
        assert_eq!(engine(&saw.clone().pick("dist", "Hard clip"), rate).latency(), 0, "the classic one is as it was");
        for place in ["Each note", "Together"] {
            let patch = saw.clone().pick("dist", "Hard clip").with("dist_mix", 0.0).pick("dist_place", place).pick("dist_quality", "Clean");
            let (told, clean) = play(&patch);
            assert_eq!(told, frames, "{place} at {rate}");
            assert_eq!(late(&plain[..9000], &clean), frames, "{place} at {rate}");
        }
    }
}

#[test]
fn the_quality_can_change_while_a_note_sounds() {
    let quality = index_of("dist_quality").unwrap();
    for rate in [44_100.0, 48_000.0, 96_000.0] {
        for place in ["Each note", "Together"] {
            let patch = driven("Tube", place).pick("dist_quality", "Classic").with("dist_drive", 6.0);
            let mut e = engine(&patch, rate);
            e.note_on(note(57), 1.0);
            let still = run(&mut e, 9600)[0][4800..].to_vec();
            let mut out = still.clone();
            // Also back again while it is still on its way.
            for (value, frames) in [(1.0, 4800), (0.0, 4800), (1.0, 77), (0.0, 130), (1.0, 5), (0.0, 4800), (1.0, 300), (0.0, 4800)] {
                e.set_value(quality, value);
                out.extend(run(&mut e, frames).into_iter().next().unwrap());
            }
            let rough = |x: &[f32]| peak(&x.windows(4).map(|w| w[3] - 3.0 * w[2] + 3.0 * w[1] - w[0]).collect::<Vec<_>>());
            let (still, moved) = (rough(&still), rough(&out));
            // Turned around on its way there is a small bend; without the change over there would be steps of 0.1 and more.
            assert!(moved < 1.5 * still + 3e-4, "{place} at {rate}: {moved}, {still} when nothing moves");
        }
    }
}
