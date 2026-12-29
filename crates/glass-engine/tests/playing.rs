//! Notes: their pitch, their tone, how they begin and end.

mod common;
use common::spectrum::Spectrum;
use common::*;
use glass_engine::engine::VOICES;
use glass_engine::render::engine;
use glass_engine::{factory_patches, Expression, Note, Patch, Who};

/// The frequency of the partial near `about`, to a hundredth of a cent: from how far its phase
/// turns between two windows.
fn exactly(x: &[f32], rate: f64, about: f64) -> f64 {
    let n = (0.25 * rate) as usize;
    let apart = (0.1 * rate) as usize;
    let phase = |from: usize| {
        let (mut re, mut im) = (0.0, 0.0);
        for i in 0..n {
            let w = 1.0 - (std::f64::consts::TAU * i as f64 / n as f64).cos();
            let t = std::f64::consts::TAU * about * (from + i) as f64 / rate;
            re += w * f64::from(x[from + i]) * t.cos();
            im -= w * f64::from(x[from + i]) * t.sin();
        }
        im.atan2(re) / std::f64::consts::TAU
    };
    let turn = phase(apart) - phase(0);
    about + (turn - turn.round()) * rate / apart as f64
}

fn cents(from: f64, to: f64) -> f64 {
    1200.0 * (to / from).log2()
}

/// The lowest partial of every sound stands on the key.
#[test]
fn every_sound_is_in_tune_to_a_tenth_of_a_cent_at_every_rate() {
    for patch in factory_patches().iter().map(organ) {
        for rate in [44_100.0, 48_000.0, 96_000.0] {
            for key in [33, 48, 60, 79, 91] {
                let x = hold(&patch, rate, key, 0.8, 0.8);
                let x = &x[(0.4 * rate) as usize..];
                let off = cents(hz(f64::from(key)), exactly(x, rate, hz(f64::from(key))));
                assert!(off.abs() < 0.1, "{} key {key} at {rate}: {off:.3} cents", patch.name);
            }
        }
    }
}

#[test]
fn detuning_tune_wheel_and_the_hosts_own_tuning_go_as_far_as_they_say() {
    let init = Patch::init();
    let found = |patch: &Patch, touch: &dyn Fn(&mut glass_engine::Engine), about: f64| {
        let mut e = engine(patch, SR);
        e.note_on(note(69), 1.0);
        touch(&mut e);
        let [l, _] = run(&mut e, 24_000);
        cents(440.0, exactly(&l[2400..], SR, about))
    };
    let near = |cents: f64| 440.0 * 2f64.powf(cents / 1200.0) + 0.5;
    assert!((found(&init.clone().with("op1_fine", 7.0), &|_| {}, near(7.0)) - 7.0).abs() < 0.02);
    assert!((found(&init.clone().with("op1_fine", 7.0).with("detune", 2.0), &|_| {}, near(14.0)) - 14.0).abs() < 0.02);
    assert!((found(&init.clone().with("tune", -3.0), &|_| {}, near(-300.0)) + 300.0).abs() < 0.02);
    assert!((found(&init, &|e| e.pitch_bend(1.0), near(200.0)) - 200.0).abs() < 0.02);
    assert!((found(&init, &|e| e.express(Who::key(69), Expression::Tuning(7.0)), near(700.0)) - 700.0).abs() < 0.02);
    let fixed = init.with("op1_fixed", 1.0).with("op1_hz", 300.0);
    assert!((found(&fixed, &|_| {}, 300.5) - cents(440.0, 300.0)).abs() < 0.02);
}

/// The first 170 ms of a note.
fn start(patch: &Patch, key: u8, velocity: f32) -> Spectrum {
    Spectrum::of(&hold(patch, SR, key, velocity, 0.18), SR)
}

#[test]
fn harder_notes_are_brighter_and_not_only_louder() {
    for patch in factory_patches() {
        let key = if patch.group == "Basses" { 36 } else { 60 };
        // Pads open slowly: they are judged later.
        let slow = patch.name.contains("Pad");
        let of = |velocity: f32| {
            let x = hold(&patch, SR, key, velocity, 1.4);
            let s = Spectrum::of(&x[if slow { 48_000 } else { 0 }..], SR);
            // How much there is over the first partial, against it.
            let f = hz(f64::from(key));
            let over: f64 = s.levels.iter().skip((1.5 * f / s.step) as usize).map(|v| v * v).sum::<f64>() / 2.0;
            let short = Spectrum::of(&x[if slow { 48_000 } else { 0 }..][..8192], SR);
            (short.middle(), 10.0 * over.log10() - s.at(f), rms(&x))
        };
        let steps = [0.1, 0.25, 0.4, 0.6, 0.8, 1.0].map(of);
        let shown: Vec<String> = steps.iter().map(|(hz, over, _)| format!("{hz:.0} Hz {over:.1} dB")).collect();
        println!("{:<22} {}", patch.name, shown.join(", "));
        for w in steps.windows(2) {
            assert!(w[1].0 >= w[0].0 * 0.9999, "{}: the middle falls: {shown:?}", patch.name);
            assert!(w[1].2 > w[0].2, "{}: louder too", patch.name);
        }
        assert!(steps[5].1 > steps[1].1 + 3.0, "{}: {shown:?}", patch.name);
    }
}

#[test]
fn the_tine_of_the_glass_piano_comes_with_force_and_goes_first() {
    let patch = still(&sound("Glass Piano"));
    let f = hz(60.0);
    // The bender at 14 times the key puts its partials at 13 and 15.
    let (soft, hard) = (start(&patch, 60, 0.25), start(&patch, 60, 1.0));
    for n in [13.0, 15.0] {
        assert!(hard.at(n * f) - soft.at(n * f) > 12.0, "{n}: {} to {}", soft.at(n * f), hard.at(n * f));
    }
    let x = hold(&patch, SR, 60, 1.0, 0.6);
    let at = |ms: usize| Spectrum::of(&x[ms * 48..][..2048], SR);
    let (first, later) = (at(5), at(255));
    // In a window this short neighbouring partials run into each other, but not across half an octave.
    let (tine, body) = (first.at(13.0 * f) - later.at(13.0 * f), first.at(f) - later.at(f));
    println!("in 250 ms the tine falls by {tine:.1} dB, the body by {body:.1}");
    assert!(tine > 30.0 && body < 6.0, "{tine} and {body}");
}

/// What is over 6 kHz against what is under 1 kHz, in dB.
fn splinters(x: &[f32]) -> f64 {
    let s = Spectrum::of(x, SR);
    s.most(6000.0, 20_000.0) - s.most(20.0, 1000.0)
}

#[test]
fn notes_begin_end_and_are_cut_without_a_click() {
    // Sines are asked: they hide nothing. A straight rise adds its own steps to those of a low note.
    let sine = Patch::init().with("op1_attack", 2.0).with("op1_release", 100.0).with("op1_vel", 0.0);
    let (mut most, mut loudest) = (0.0f32, -200.0f64);
    for key in [28, 40, 60, 79] {
        let mut e = engine(&sine, SR);
        e.note_on(note(key), 1.0);
        let begin = [vec![0.0; 2048], run(&mut e, 9600)[0].clone()].concat();
        let steady = steepest(&begin[6000..]);
        let mut judge = |x: &[f32], what: &str| {
            let (step, over) = (steepest(x) / steady, splinters(&x[..4096]));
            println!("key {key} {what}: {step:.2} times the steps, {over:.0} dB over 6 kHz");
            assert!(step < 1.5 && over < -60.0, "key {key} {what}: {step:.2} times the steps, {over:.0} dB over 6 kHz");
            (most, loudest) = (most.max(step), loudest.max(over));
        };
        judge(&begin[..6000], "begins");
        // Let go or choked, wherever in its turn it is.
        for way in ["let go", "choked"] {
            for later in [0, 13, 57, 131, 400] {
                let mut e = engine(&sine, SR);
                e.note_on(note(key), 1.0);
                run(&mut e, 4800 + later);
                let before = run(&mut e, 2048)[0].clone();
                if way == "choked" { e.choke(Who::key(key)) } else { off(&mut e, key) }
                judge(&[before, run(&mut e, 4800)[0].clone()].concat(), way);
            }
        }
    }
    println!("steps at most {most:.2} times those of the note standing, and {loudest:.0} dB over 6 kHz");
}

#[test]
fn a_note_is_as_late_as_the_engine_says() {
    // A sine that begins at its beginning: where it stands later says when that was.
    let sine = Patch::init().with("op1_attack", 2.0).with("op1_vel", 0.0);
    for rate in [44_100.0, 48_000.0, 88_200.0, 96_000.0] {
        let x = hold(&sine, rate, 69, 1.0, 0.6);
        let from = (0.2 * rate) as usize;
        let n = (0.2 * rate) as usize;
        let (mut re, mut im) = (0.0, 0.0);
        for (i, x) in x.iter().enumerate().skip(from).take(n) {
            let (s, c) = (std::f64::consts::TAU * 440.0 * i as f64 / rate).sin_cos();
            (re, im) = (re + f64::from(*x) * c, im + f64::from(*x) * s);
        }
        let late = -re.atan2(im) / std::f64::consts::TAU * rate / 440.0;
        let says = engine(&sine, rate).latency() as f64;
        println!("{rate} Hz: {late:.2} frames late, it says {says}");
        assert!((late - says).abs() < 0.5, "{late} and {says} at {rate}");
    }
}

#[test]
fn a_note_taken_for_another_goes_without_a_click() {
    let patch = Patch::init().with("op1_vel", 0.0).with("op1_attack", 5.0);
    let mut e = engine(&patch, SR);
    for k in 0..VOICES as u8 {
        e.note_on(note(40 + k), 1.0);
    }
    let before = run(&mut e, 48_000)[0].clone();
    let steady = steepest(&before[2400..]);
    e.note_on(note(40 + VOICES as u8), 1.0);
    let after = run(&mut e, 4800)[0].clone();
    assert_eq!(e.telemetry().voices as usize, VOICES);
    assert!(!e.telemetry().key_sounds(40), "the oldest went");
    assert!(steepest(&after) < 1.1 * steady, "{} against {steady}", steepest(&after));
    // The step of the sum hides much. Over 6 kHz sixteen low sines leave nothing, a click would.
    let over = splinters(&[&before[48_000 - 4096..], &after[..4096]].concat());
    println!("over 6 kHz while a voice is taken: {over:.0} dB");
    assert!(over < -75.0);
}

#[test]
fn a_key_struck_again_lets_go_of_its_older_note_even_under_the_pedal() {
    let mut e = engine(&sound("Glass Piano"), SR);
    e.pedal(true);
    for _ in 0..5 {
        e.note_on(note(60), 0.8);
        run(&mut e, 4800);
        off(&mut e, 60);
        run(&mut e, 14_400);
    }
    assert_eq!(e.telemetry().voices, 1);
    e.pedal(false);
    run(&mut e, 24_000);
    assert_eq!(e.telemetry().voices, 0);
}

#[test]
fn notes_with_ids_and_channels_are_kept_apart() {
    let mut e = engine(&Patch::init(), SR);
    e.note_on(Note { key: 60, channel: 0, id: Some(1) }, 1.0);
    e.note_on(Note { key: 60, channel: 1, id: Some(2) }, 1.0);
    e.note_off(Who { key: Some(60), channel: None, id: Some(1) });
    run(&mut e, 24_000);
    assert_eq!(e.telemetry().voices, 1);
    e.note_off(Who { key: Some(60), channel: Some(1), id: None });
    run(&mut e, 24_000);
    assert_eq!(e.telemetry().voices, 0);
}

#[test]
fn the_macros_do_what_they_say() {
    let piano = still(&sound("Glass Piano"));
    let f = hz(60.0);
    let of = |key: &str, value: f32| start(&piano.clone().with(key, value), 60, 0.3);
    let plain = of("glass", 0.0);
    let (glass, bell, body) = (of("glass", 6.0), of("bell", 6.0), of("body", 6.0));
    let (h2, h13) = (|s: &Spectrum| s.at(2.0 * f) - plain.at(2.0 * f), |s: &Spectrum| s.at(13.0 * f) - plain.at(13.0 * f));
    assert!(h2(&glass) > 4.0 && h13(&glass) > 4.0);
    assert!(h2(&bell).abs() < 0.5 && h13(&bell) > 4.0);
    assert!(h2(&body) > 4.0 && h13(&body).abs() < 1.0);
    let still_velocity = piano.clone().with("velocity", 0.0);
    let (a, b) = (hold(&still_velocity, SR, 60, 0.2, 0.2), hold(&still_velocity, SR, 60, 1.0, 0.2));
    assert_eq!(a, b, "without velocity all notes are one");
    let render = |patch: &Patch| {
        let mut e = engine(patch, SR);
        e.note_on(note(72), 1.0);
        run(&mut e, 24_000)
    };
    for name in ["Glass Piano", "Ballad Glass", "Glass Pad", "Bright Evening Brass"] {
        let [l, r] = render(&sound(name));
        assert!(l != r, "{name} has two sides");
        let [l, r] = render(&sound(name).with("width", 0.0));
        assert!(l.iter().zip(&r).all(|(l, r)| (l - r).abs() < 1e-6), "{name} without width is mono");
    }
}

#[test]
fn vibrato_waits_and_tremolo_goes_from_side_to_side() {
    let patch = Patch::init().with("vibrato", 50.0).with("vibrato_speed", 5.0).with("vibrato_delay", 500.0);
    let x = hold(&patch, SR, 69, 1.0, 2.0);
    // The lowest and highest pitch, period by period, in cents from the key.
    let range = |x: &[f32]| {
        let ups: Vec<f64> = (1..x.len()).filter(|i| x[i - 1] < 0.0 && x[*i] >= 0.0).map(|i| i as f64 - f64::from(x[i] / (x[i] - x[i - 1]))).collect();
        let pitches: Vec<f64> = ups.windows(9).map(|w| cents(440.0, 8.0 * SR / (w[8] - w[0]))).collect();
        (pitches.iter().fold(f64::MAX, |m, v| m.min(*v)), pitches.iter().fold(f64::MIN, |m, v| m.max(*v)))
    };
    let (first, later) = (range(&x[2400..23_000]), range(&x[60_000..]));
    assert!(first.0 > -0.5 && first.1 < 0.5, "it waits: {first:?}");
    assert!((later.0 + 50.0).abs() < 2.0 && (later.1 - 50.0).abs() < 2.0, "{later:?}");

    let patch = Patch::init().with("tremolo", 0.5).with("tremolo_speed", 2.0).with("tremolo_angle", 180.0);
    let mut e = engine(&patch, SR);
    e.note_on(note(69), 1.0);
    let [l, r] = run(&mut e, 48_000);
    let part = |x: &[f32], ms: usize| rms(&x[ms * 48..(ms + 20) * 48]);
    // A quarter turn after the start they are furthest apart: 62 ms at 2 turns a second, and again half a turn on.
    let there: Vec<f32> = (0..24).map(|i| db(part(&l, 20 + i * 40)) - db(part(&r, 20 + i * 40))).collect();
    let (most, least) = (there.iter().fold(f32::MIN, |m, v| m.max(*v)), there.iter().fold(f32::MAX, |m, v| m.min(*v)));
    assert!((most - 6.0).abs() < 0.8 && (least + 6.0).abs() < 0.8, "{most} and {least}");
}

#[test]
fn the_timbre_is_the_same_at_every_rate() {
    let mut worst = (0.0f64, String::new());
    for patch in factory_patches().iter().map(still) {
        for key in [48, 72, 84] {
            let of = |rate: f64| {
                let x = hold(&patch, rate, key, 1.0, 0.7);
                // The same stretch of time at every rate.
                let long = |from: f64| {
                    // Where it plays at twice the rate inside, the way back delays it by half of 63 frames.
                    let late = if rate < 88_200.0 { 32 } else { 0 };
                    let x = &x[(from * rate) as usize + late..];
                    let n = (0.2 * rate) as usize;
                    let (x, f) = (x[..n].to_vec(), hz(f64::from(key)));
                    (1..=60).map(|h| f64::from(h) * f).take_while(|hz| *hz < 19_000.0).map(move |hz| goertzel(&x, rate, hz)).collect::<Vec<_>>()
                };
                [long(0.02), long(0.4)].concat()
            };
            let (a, b, c) = (of(44_100.0), of(48_000.0), of(96_000.0));
            let top = b.iter().fold(f64::MIN, |m, v| m.max(*v));
            for (i, level) in b.iter().enumerate().filter(|(_, level)| **level > top - 45.0) {
                let off = (a[i] - level).abs().max((c[i] - level).abs());
                if off > worst.0 {
                    worst = (off, format!("{} key {key} partial {i} at {:.0} dB", patch.name, level - top));
                }
            }
        }
    }
    println!("furthest apart at 44.1, 48 and 96 kHz: {:.2} dB, {}", worst.0, worst.1);
    assert!(worst.0 < 0.5, "{} dB: {}", worst.0, worst.1);
}

/// Level of a partial in dB, in a window of Hann.
fn goertzel(x: &[f32], rate: f64, hz: f64) -> f64 {
    let n = x.len() as f64;
    let (mut re, mut im) = (0.0, 0.0);
    for (i, y) in x.iter().enumerate() {
        let w = 1.0 - (std::f64::consts::TAU * i as f64 / n).cos();
        let t = std::f64::consts::TAU * hz * i as f64 / rate;
        re += w * f64::from(*y) * t.cos();
        im += w * f64::from(*y) * t.sin();
    }
    20.0 * (2.0 * re.hypot(im) / n).max(1e-9).log10()
}
