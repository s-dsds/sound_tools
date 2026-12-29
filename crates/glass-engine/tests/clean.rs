//! What the synthesiser is for: nothing is heard that was not asked for.

mod common;
use common::spectrum::Spectrum;
use common::*;
use glass_engine::params::{self, op, OPS};
use glass_engine::render::engine;
use glass_engine::{factory_patches, Patch};

/// Held, with whole ratios only: what is over the key by a broken one goes to the next whole one.
fn harmonic(patch: &Patch) -> Patch {
    let mut patch = organ(patch);
    for n in 0..OPS {
        let ratio = &mut patch.values[params::operator(n) + op::RATIO];
        *ratio = ratio.round().max(1.0);
    }
    patch
}

/// The highest level off the harmonics under 20 kHz, against the strongest partial, in dB.
fn stray(patch: &Patch, rate: f64, key: u8) -> (f64, f64) {
    let x = hold(patch, rate, key, 1.0, 0.2 + 66_000.0 / rate);
    let s = Spectrum::of(&x[(0.2 * rate) as usize..], rate);
    let (at, level) = s.stray(hz(f64::from(key)), 20_000.0);
    (at, level - s.most(20.0, 20_000.0))
}

#[test]
fn every_sound_at_its_brightest_has_nothing_between_its_partials() {
    let mut wrong = Vec::new();
    for patch in factory_patches() {
        let patch = harmonic(&patch);
        let mut row = format!("{:<22}", patch.name);
        for (rate, least) in [(44_100.0, -100.0), (48_000.0, -100.0), (96_000.0, -100.0)] {
            for key in [36, 60, 72, 84, 96, 103, 108] {
                let (at, level) = stray(&patch, rate, key);
                row += &format!(" {level:.0}");
                if level > least {
                    wrong.push(format!("{} key {key} at {rate}: {level:.1} dB at {at:.0} Hz", patch.name));
                }
            }
            row += " |";
        }
        println!("{row}");
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn turned_up_all_the_way_it_still_does_not_fold() {
    // Harder than any sound of the factory: every macro at its top, and feedback.
    let mut wrong = Vec::new();
    for (algorithm, _) in glass_engine::algorithm::NAMES.iter().enumerate() {
        let mut patch = Patch::init().with("algorithm", algorithm as f32).with("feedback", 1.0).with("glass", 12.0);
        for n in 1..=OPS {
            patch = patch.with(&format!("op{n}_level"), -12.0).with(&format!("op{n}_ratio"), [1.0, 2.0, 1.0, 3.0, 5.0, 14.0][n - 1]);
        }
        for key in [48, 72, 84, 96, 108] {
            let (at, level) = stray(&patch, 48_000.0, key);
            print!(" {level:.0}");
            if level > -100.0 {
                wrong.push(format!("algorithm {algorithm} key {key}: {level:.1} dB at {at:.0} Hz"));
            }
        }
        println!();
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn a_folding_note_is_found_by_the_measurement() {
    // The same note without limits, made here at the plain rate: the test above would see it.
    let (key, rate) = (96, 48_000.0);
    let f = hz(f64::from(key));
    let tau = std::f64::consts::TAU;
    let x: Vec<f32> = (0..65_536).map(|i| f64::from(i) / rate).map(|t| (tau * f * t + 0.85 * (tau * 14.0 * f * t).sin()).sin() as f32).collect();
    let (_, level) = Spectrum::of(&x, rate).stray(f, 20_000.0);
    assert!(level > -20.0, "{level}");
}

#[test]
fn it_is_silent_before_and_after() {
    for patch in factory_patches() {
        let mut e = engine(&patch, SR);
        assert_eq!(peak(&run(&mut e, 4800)[0]), 0.0, "{}", patch.name);
        e.note_on(note(60), 1.0);
        run(&mut e, 24_000);
        off(&mut e, 60);
        // Long enough for the slowest release here, and for the filter against direct current.
        run(&mut e, 48_000 * 9);
        let rest = run(&mut e, 4800);
        assert_eq!(peak(&rest[0]).max(peak(&rest[1])), 0.0, "{}", patch.name);
        assert!(e.is_idle(), "{}", patch.name);
    }
}

#[test]
fn a_release_leaves_no_noise_behind() {
    // Glass Piano: 140 ms for 60 dB. After half a second only the slow end of the direct current filter is left.
    let mut e = engine(&sound("Glass Piano"), SR);
    e.note_on(note(60), 1.0);
    run(&mut e, 24_000);
    off(&mut e, 60);
    run(&mut e, 28_800);
    let rest = run(&mut e, 65_536)[0].clone();
    let s = Spectrum::of(&rest, SR);
    println!("0.6 s after the key: {:.0} dB over 30 Hz", s.most(30.0, 20_000.0));
    assert!(s.most(30.0, 20_000.0) < -140.0, "{}", s.most(30.0, 20_000.0));
}
