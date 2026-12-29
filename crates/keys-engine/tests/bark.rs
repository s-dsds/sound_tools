//! The reed driven through its slot: barks when hit, stays round when stroked.

mod common;
use common::*;
use keys_engine::Patch;

/// Velocities as a pattern writes them, 28 and 7F.
const SOFT: f32 = 40.0 / 127.0;

fn note(patch: &Patch, key: u8, velocity: f32) -> Vec<f32> {
    play(patch, &[(0.0, Do::On(key, velocity))], 0.8)
}

fn factory(name: &str) -> Patch {
    keys_engine::factory_patches().iter().find(|p| p.name == name).expect(name).clone()
}

/// Everything at least 40 Hz away from a harmonic against the note, dB: from 0.3 s on, when the overtones of
/// the bar itself are gone.
fn stray(x: &[f32], f: f64) -> f64 {
    let piece = &x[at(0.3)..at(0.7)];
    let mut most = 0.0f64;
    let mut hz = 45.0;
    while hz < 20_000.0 {
        if (hz - (hz / f).round() * f).abs() > 40.0 {
            most = most.max(tone(piece, hz));
        }
        hz += 5.0;
    }
    db(most) - db(tone(piece, f))
}

#[test]
fn reed_bark_barks_and_strokes_as_it_was_asked_to() {
    let patch = factory("Reed Bark");
    let all = [SOFT, 0.6, 0.8, 1.0].map(|v| second(&note(&patch, 60, v), 60));
    let off = stray(&note(&patch.clone().with("keys_noise", 0.0), 60, 1.0), hz(60.0));
    println!("Reed Bark on C-5: H2 {all:.1?} dB, off the harmonics {off:.1} dB");
    assert!(all[0] <= -22.0 && (-10.0..=-6.0).contains(&all[3]), "{all:.1?}");
    assert!(all.windows(2).all(|w| w[1] > w[0]));
    assert!(off < -70.0, "{off:.1}");
}

#[test]
fn the_clean_sounds_have_no_preamp_no_speaker_and_no_hiss() {
    for name in ["Reed Bark", "Clean Reed Stabs", "Clean Tine Comp", "Clean Damped Strings"] {
        let patch = factory(name);
        assert_eq!([patch.get("amp_on"), patch.get("amp_speaker"), patch.get("trem_on")], [0.0; 3], "{name}");
        let x = play(&patch, &[(0.0, Do::On(60, 0.8)), (0.2, Do::Off(60))], 1.6);
        let (loud, rest) = (db(rms(&x[at(0.02)..at(0.2)])), db(rms(&x[at(1.3)..])));
        println!("{name}: {loud:.1} dB, rest {rest:.1} dB");
        assert!(rest < -100.0, "{name}: {rest:.1}");
    }
}

/// The second harmonic against the first, dB.
fn second(x: &[f32], key: u8) -> f64 {
    let h = partials(x, hz(f64::from(key)), &[1.0, 2.0], 0.05, 0.25);
    h[1] - h[0]
}

#[test]
fn drive_lifts_the_harmonics_of_hard_blows_and_leaves_soft_ones_and_the_peak() {
    for key in [48, 60, 72] {
        let with = |drive: f32, velocity: f32| note(&bare(REED).with("reed_gap", 0.45).with("reed_drive", drive), key, velocity);
        let all = [SOFT, 0.5, 0.75, 1.0].map(|v| {
            let (plain, driven) = (with(0.0, v), with(1.0, v));
            (second(&plain, key), second(&driven, key), db(f64::from(peak(&driven))) - db(f64::from(peak(&plain))))
        });
        println!("{key}: H2 plain, driven, peak over the plain one: {all:.1?}");
        assert!((all[0].1 - all[0].0).abs() < 4.0, "soft ones stay");
        assert!(all[3].1 > all[3].0 + 3.0, "hard ones bark");
        assert!(all.iter().all(|a| a.2.abs() < 3.0), "and none gets louder");
    }
}

#[test]
fn a_key_struck_again_much_harder_does_not_click() {
    let patch = bare(REED).with("reed_drive", 1.0);
    let x = play(&patch, &[(0.0, Do::On(48, 0.2)), (0.5, Do::On(48, 0.25))], 0.8);
    let steep = |x: &[f32]| x.windows(2).fold(0.0f32, |m, w| m.max((w[1] - w[0]).abs()));
    let (before, across) = (steep(&x[at(0.05)..at(0.49)]), steep(&x[at(0.495)..at(0.51)]));
    assert!(across < 2.5 * before, "{across} {before}");
}
