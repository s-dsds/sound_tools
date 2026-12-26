//! What must hold for every device of the table, wherever it stands in somebody's graph.

mod common;
use common::*;
use dsp_kit::spec::Shape;
use std::collections::HashSet;

const SR: f64 = 48_000.0;

#[test]
fn the_table_can_be_trusted() {
    let mut keys = HashSet::new();
    for d in amp_kit::DEVICES {
        assert!(keys.insert(d.key), "{} is there twice", d.key);
        assert!(d.knobs.len() <= amp_kit::KNOBS, "{} has too many knobs", d.key);
        let (mut names, mut labels) = (HashSet::new(), HashSet::new());
        for k in d.knobs {
            assert!(names.insert(k.key), "{} has two knobs with the key {}", d.key, k.key);
            assert!(labels.insert(k.name), "{} has two knobs called {}", d.key, k.name);
            assert!(k.min < k.max && (k.min..=k.max).contains(&k.default), "{} {}", d.key, k.key);
            assert!(!k.name.is_empty() && k.hint.ends_with('.'), "{} {}: a sentence, please", d.key, k.key);
            if let Shape::Choice(labels) = k.shape {
                assert_eq!(labels.len(), k.max as usize + 1, "{} {}", d.key, k.key);
            }
        }
        assert!(d.hint.ends_with('.') && !d.name.is_empty());
        assert_eq!(amp_kit::Device::new(d.key, SR).unwrap().spec().key, d.key);
    }
    assert!(amp_kit::Device::new("nothing", SR).is_none());
}

/// A cable that goes back: 32 frames late, louder than it left, through a soft ceiling.
fn round_and_round(d: &mut amp_kit::Device, gain: f32, input: &[f32], back: &mut [[f32; 32]; 2]) -> f32 {
    let mut most = 0.0f32;
    for x in input.chunks_exact(32) {
        let mut sides = *back;
        for side in &mut sides {
            side.iter_mut().zip(x).for_each(|(v, x)| *v = (*v * gain).tanh() + x);
        }
        let [l, r] = &mut sides;
        d.process(l, r);
        most = most.max(peak(l)).max(peak(r));
        *back = sides;
    }
    most
}

#[test]
fn a_cable_back_into_a_device_howls_but_stays_in_the_room_and_ends_when_it_is_pulled() {
    let mut input = pluck(110.0, 0.5, SR, 24_000);
    input.resize(192_000, 0.0);
    for spec in amp_kit::DEVICES {
        for v in [0.0, 0.5, 1.0] {
            let mut d = amp_kit::Device::of(spec, SR);
            // Decays at their longest, repeats and singing under their own power.
            spec.knobs.iter().enumerate().for_each(|(i, k)| d.turn(i, k.from_normalized(v)));
            let mut back = [[0.0; 32]; 2];
            let most = round_and_round(&mut d, 1.2, &input, &mut back);
            // Some have 24 dB more behind them and three shelves wide open.
            assert!(most.is_finite() && most < 300.0, "{} at {v}: {most}", spec.key);
            // Without the cable, and with the repeats down, it comes to rest.
            for (i, k) in spec.knobs.iter().enumerate() {
                d.turn(i, k.default);
            }
            let mut seconds = 0;
            while !d.idle() {
                round_and_round(&mut d, 0.0, &vec![0.0; 48_000], &mut back);
                seconds += 1;
                assert!(seconds < 40, "{} at {v} never ends", spec.key);
            }
        }
    }
}

#[test]
fn devices_give_the_same_to_the_last_bit_however_blocks_are_cut() {
    for spec in amp_kit::DEVICES {
        let run = |cut: &dyn Fn(usize) -> usize| {
            let mut d = amp_kit::Device::of(spec, SR);
            let (mut l, mut r) = (pluck(98.0, 0.5, SR, 24_000), sine(97.0, 0.4, SR, 24_000));
            let (mut at, mut i) = (0, 0);
            while at < l.len() {
                let n = cut(i).min(l.len() - at);
                d.process(&mut l[at..at + n], &mut r[at..at + n]);
                (at, i) = (at + n, i + 1);
            }
            (l, r)
        };
        assert!(run(&|_| 512) == run(&|i| [1, 7, 31, 64, 200, 3][i % 6]), "{}", spec.key);
    }
}

#[test]
fn switches_and_choices_turn_over_without_a_click() {
    // Filters lifted out of the ground by a jump of a knob are heard, but a step in the wave is not.
    for spec in amp_kit::DEVICES {
        for (i, k) in spec.knobs.iter().enumerate() {
            let choices = match k.shape {
                Shape::Choice(labels) => labels.len(),
                Shape::Toggle => 2,
                _ => continue,
            };
            let mut d = amp_kit::Device::of(spec, SR);
            let mut l = sine(80.0, 0.1, SR, 96_000);
            let mut r = l.clone();
            for (b, (l, r)) in l.chunks_mut(32).zip(r.chunks_mut(32)).enumerate() {
                d.turn(i, (b / 300 % choices) as f32);
                d.process(l, r);
            }
            let click = click(&l[4800..]);
            assert!(click < 0.004, "{} {}: {click}", spec.key, k.key);
        }
    }
}

#[test]
fn a_boot_against_whatever_has_springs_is_heard() {
    for (key, off) in [("spring", ("mix", 0.0)), ("three_heads", ("spring", 0.0))] {
        let crash = |knobs: &[(&str, f32)]| {
            let mut d = device(key, knobs, SR);
            d.kick(1.0);
            rms(&through(&mut d, &vec![0.0; 24_000])[0])
        };
        assert!(crash(&[(off.0, 0.5)]) > 0.003, "{key}: {}", crash(&[(off.0, 0.5)]));
        assert!(crash(&[off]) == 0.0, "{key} turned down");
    }
}

#[test]
fn turning_mix_up_brings_the_effect_in_and_leaves_the_sound_where_it_is() {
    // Noise, since a tail of it has nothing in common with it.
    let mut rng = Rng(41);
    let mut x: Vec<f32> = (0..4800).map(|_| 0.3 * rng.noise()).collect();
    x.resize(48_000, 0.0);
    use amp_kit::Category::{Echoes, Spaces};
    for spec in amp_kit::DEVICES.iter().filter(|d| matches!(d.category, Spaces | Echoes)) {
        let at = |mix: f32| {
            let mut d = device(spec.key, &[("mix", mix)], SR);
            let [l, _] = through(&mut d, &x);
            l
        };
        assert!(at(0.0) == x, "{}: nothing at 0", spec.key);
        // Up to the middle the dry sound is whole: what comes on top starts later or lies under it.
        let alike = |y: &[f32]| y.iter().zip(&x).map(|(a, b)| f64::from(a * b)).sum::<f64>();
        let dry = alike(&at(0.5)) / alike(&x);
        assert!((0.8..1.35).contains(&dry), "{}: {dry:.2}", spec.key);
    }
}
