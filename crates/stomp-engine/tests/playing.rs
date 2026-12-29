//! Keys, blocks, levels: what a player and a host rely on.

mod common;
use common::*;
use stomp_engine::params::{self, COUNT, TABLE};
use stomp_engine::presets::factory;
use stomp_engine::render::engine;
use stomp_engine::{Engine, Expression, Note, Patch, Who};

/// A little performance with everything in it, in blocks of the sizes given, over and over.
fn perform(patch: &Patch, sizes: &[usize]) -> [Vec<f32>; 2] {
    let mut e = engine(patch, SR);
    let mut out = [Vec::new(), Vec::new()];
    let mut sizes = sizes.iter().cycle();
    e.tempo(133.0);
    for step in 0..10 {
        match step {
            0 => e.note_on(note(G2), 0.9),
            1 => e.note_on(note(AS2), 0.6),
            2 => e.set_value(params::SCREAM_TO, 3000.0),
            3 => off(&mut e, AS2),
            4 => e.express(Who::default(), Expression::Tuning(0.7)),
            5 => e.note_on(note(F2), 1.0),
            6 => e.set_value(params::WIDTH, 1.0),
            7 => e.pitch_bend(0.4),
            8 => e.all_notes_off(),
            _ => {}
        }
        // Odd lengths, so that events never fall on a boundary of the engine's own.
        let mut left = 1777 + 311 * step;
        while left > 0 {
            let n = left.min(*sizes.next().unwrap());
            let [l, r] = run(&mut e, n);
            out[0].extend(l);
            out[1].extend(r);
            left -= n;
        }
    }
    out
}

#[test]
fn every_sound_is_the_same_in_blocks_of_any_size() {
    for p in factory() {
        let whole = perform(&p.patch, &[1 << 20]);
        assert!(peak(&whole[0]) > 0.05, "{} sounds", p.patch.name);
        for sizes in [&[1][..], &[64], &[333], &[1000]] {
            assert!(perform(&p.patch, sizes) == whole, "{} in blocks of {sizes:?}", p.patch.name);
        }
    }
}

#[test]
fn two_equal_notes_are_the_same_to_the_last_bit_wherever_they_fall() {
    for p in factory() {
        let mut e = engine(&p.patch, SR);
        let mut heard = Vec::new();
        for gap in [0, 3, 16, 1001] {
            run(&mut e, 4800 + gap);
            assert!(e.is_idle(), "{}", p.patch.name);
            e.note_on(note(G2), 0.8);
            let mut x = run(&mut e, ms(300.0));
            off(&mut e, G2);
            let rest = run(&mut e, ms(500.0));
            x[0].extend(&rest[0]);
            heard.push(x);
        }
        assert!(heard.iter().all(|x| *x == heard[0]), "{}", p.patch.name);
    }
}

#[test]
fn before_a_note_and_after_it_there_is_nothing_at_all() {
    for p in factory() {
        let mut e = engine(&p.patch, SR);
        assert!(run(&mut e, 5000).iter().flatten().all(|x| *x == 0.0));
        e.note_on(note(G2), 1.0);
        assert!(run(&mut e, ms(250.0)).iter().flatten().all(|x| x.is_finite()));
        off(&mut e, G2);
        run(&mut e, ms(500.0));
        assert!(e.is_idle(), "{} goes on", p.patch.name);
        assert!(run(&mut e, 5000).iter().flatten().all(|x| *x == 0.0), "{}", p.patch.name);
    }
}

#[test]
fn a_new_kick_on_top_of_the_last_does_not_click() {
    let mut seed = 77u32;
    let mut random = || {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        f64::from(seed) / f64::from(u32::MAX)
    };
    for name in ["Hardstyle Anthem", "Raw Bite", "Frenchcore Bounce", "Clean Club Kick", "Tail Bass"] {
        let patch = held(&sound(name)).with("tied", 1.0);
        let around = |x: &[f32], at: usize| {
            let x: Vec<f64> = x.iter().map(|x| f64::from(*x)).collect();
            energy_over(&x, 8000.0, at.saturating_sub(24) + Engine::LATENCY, at + 120 + Engine::LATENCY)
        };
        let mut fresh = vec![0.0; 1000];
        fresh.extend(&hit(&patch, G2, 100.0, 100.0)[0]);
        let first = around(&fresh, 1000);
        let mut e = engine(&patch, SR);
        let mut all = Vec::new();
        let mut starts = Vec::new();
        for _ in 0..100 {
            starts.push(all.len());
            e.note_on(note(G2), 1.0);
            all.extend(&run(&mut e, ms(40.0 + 360.0 * random()))[0]);
        }
        // A bright tail has energy up there of its own, most of it once or twice a turn: as much as
        // it had just before is allowed.
        let own = |at: usize| (1..=8).map(|i| around(&all, at.saturating_sub(150 * i))).fold(0.0, f64::max);
        let worst = starts[1..].iter().map(|s| 10.0 * (around(&all, *s) / (first + own(*s))).log10()).fold(f64::MIN, f64::max);
        println!("{name}: at most {worst:.1} dB over a fresh start");
        assert!(worst < 3.0, "{name}: {worst:.1} dB");
    }
}

/// Peak between the samples, from four times as many.
fn true_peak(x: &[f32]) -> f64 {
    let mut most = 0.0f64;
    for i in 16..x.len() - 16 {
        if x[i].abs() < 0.5 {
            continue;
        }
        for quarter in 0..4 {
            let at = f64::from(quarter) / 4.0;
            let y: f64 = (0..32)
                .map(|k| {
                    let t = f64::from(k) - 15.0 - at;
                    let sinc = if t == 0.0 { 1.0 } else { (std::f64::consts::PI * t).sin() / (std::f64::consts::PI * t) };
                    f64::from(x[i + k as usize - 15]) * sinc * (0.5 + 0.5 * (std::f64::consts::PI * t / 17.0).cos())
                })
                .sum();
            most = most.max(y.abs());
        }
    }
    db(most)
}

#[test]
fn no_peak_comes_over_the_ceiling() {
    for p in factory() {
        let loud = p.patch.clone().with("volume", p.patch.values[params::VOLUME].max(0.0));
        for (key, width) in [(24, 0.0), (G2, 0.0), (G2, 1.0), (G3, 0.5)] {
            for x in hit(&held(&loud).with("width", width), key, 380.0, 500.0) {
                let (top, between) = (db(f64::from(peak(&x))), true_peak(&x));
                assert!(top <= -0.29 && between <= 0.5, "{} at {key}: {top:.2} dB, {between:.2} between", p.patch.name);
            }
        }
    }
    // Whatever is set, and however notes fall on each other.
    let mut all = Patch::init().set_all(1.0).with("volume", 0.0).with("one_shot", 0.0).with("tied", 1.0);
    all = all.with("chop_depth", 0.0);
    let mut e = engine(&all, SR);
    for i in 0..60 {
        e.note_on(note(20 + i), 1.0);
        for x in run(&mut e, 431) {
            assert!(x.iter().all(|x| x.is_finite() && x.abs() <= 0.9661), "{}", peak(&x));
        }
    }
}

trait SetAll {
    fn set_all(self, at: f32) -> Self;
}

impl SetAll for Patch {
    fn set_all(mut self, at: f32) -> Self {
        self.values = std::array::from_fn(|i| TABLE[i].spec.from_normalized(at));
        self
    }
}

#[test]
fn harder_hits_are_louder_all_the_way() {
    for p in factory() {
        let level = |velocity: u8| {
            let mut e = engine(&p.patch, SR);
            e.note_on(note(G2), f32::from(velocity) / 127.0);
            let x = run(&mut e, ms(300.0));
            db(rms(&mid(&x)))
        };
        let levels: Vec<f64> = (40..=127).step_by(12).map(level).collect();
        assert!(levels.windows(2).all(|w| w[1] > w[0]), "{}: {levels:?}", p.patch.name);
        assert!(levels[levels.len() - 1] - levels[0] > 1.5, "{}", p.patch.name);
    }
}

#[test]
fn tied_notes_slide_without_a_new_punch_and_go_back() {
    let patch = sound("Tail Bass").with("scream_gain", 0.0).with("width", 0.0);
    let mut e = engine(&patch, SR);
    let part = |e: &mut Engine| mid(&run(e, ms(400.0)));
    let out = |x: &[f64], key: u8| cents(pitch(x, hz(f64::from(key)), 100.0, 380.0), hz(f64::from(key)));
    e.note_on(note(G2), 1.0);
    let one = part(&mut e);
    e.note_on(note(AS2), 1.0);
    let two = part(&mut e);
    off(&mut e, AS2);
    let back = part(&mut e);
    for (x, key) in [(&one, G2), (&two, AS2), (&back, G2)] {
        assert!(out(x, key).abs() < 1.0, "key {key}: {:.2} cents", out(x, key));
    }
    off(&mut e, G2);
    run(&mut e, ms(100.0));
    assert!(e.is_idle());

    // Set to do so, or as a one shot, every key is a kick of its own.
    let kick = sound("Hardstyle Long");
    for patch in [kick.clone().with("tied", 1.0), kick.with("one_shot", 1.0)] {
        let first = hit(&patch, AS2, 60.0, 60.0);
        let mut e = engine(&patch, SR);
        e.note_on(note(G2), 1.0);
        run(&mut e, ms(200.0));
        e.note_on(note(AS2), 1.0);
        let again = run(&mut e, ms(60.0));
        let far = first[0][ms(8.0)..].iter().zip(&again[0][ms(8.0)..]).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max);
        assert!(far < 0.02, "{far}");
    }
}

#[test]
fn a_one_shot_is_as_long_as_it_says_whatever_the_key_does() {
    let patch = sound("Hardstyle Anthem").with("length", 250.0);
    let short = hit(&patch, G2, 5.0, 600.0);
    assert_eq!(short, hit(&patch, G2, 590.0, 600.0));
    let end = short[0].iter().rposition(|x| x.abs() > 1e-3).unwrap();
    assert!((ms(245.0)..ms(262.0)).contains(&end), "{end}");
}

#[test]
fn a_reverse_bass_rises_and_a_chopped_tail_stutters_in_time() {
    let x = mid(&hit(&sound("Reverse Bass"), G2, 300.0, 300.0));
    let level = |x: &[f64], at: f64| rms(&x[ms(at)..ms(at + 21.0)]);
    assert!(level(&x, 0.0) < 0.1 * level(&x, 150.0) && level(&x, 50.0) < 0.6 * level(&x, 150.0));

    let chopped = held(&sound("Raw Chopped")).with("sub_level", 0.0);
    let mut e = engine(&chopped, SR);
    e.tempo(150.0);
    e.note_on(note(G2), 1.0);
    let x = mid(&run(&mut e, ms(1000.0)));
    // A sixteenth at 150 is 100 ms: 50 open, 50 shut.
    for piece in 2..9 {
        let (open, shut) = (level(&x, 100.0 * f64::from(piece) + 10.0), level(&x, 100.0 * f64::from(piece) + 65.0));
        assert!(shut < 0.02 * open, "piece {piece}: {open} and {shut}");
    }
}

#[test]
fn a_bend_ends_where_it_says_and_expressions_and_the_wheel_move_the_pitch() {
    let base = held(&sound("Hardstyle Long")).with("scream_gain", 0.0);
    let out = |x: &[f64], key: f64| cents(pitch(x, hz(key), 400.0, 700.0), hz(key));
    let bent = base.clone().with("bend", 7.0).with("bend_start", 80.0).with("bend_time", 220.0);
    let x = mid(&hit(&bent, G2, 800.0, 800.0));
    assert!(out(&x, f64::from(G2) + 7.0).abs() < 0.5);
    let mut e = engine(&base, SR);
    e.note_on(Note { key: G2, channel: 0, id: Some(5) }, 1.0);
    e.express(Who { id: Some(5), ..Who::default() }, Expression::Tuning(-1.5));
    e.pitch_bend(0.5);
    let x = mid(&run(&mut e, ms(800.0)));
    assert!(out(&x, f64::from(G2) - 0.5).abs() < 0.5);
}

#[test]
fn a_choke_is_silence_within_a_moment_and_the_pedal_holds() {
    let patch = sound("Hardstyle Long");
    let mut e = engine(&patch, SR);
    e.note_on(note(G2), 1.0);
    run(&mut e, ms(200.0));
    e.pedal(true);
    off(&mut e, G2);
    assert!(peak(&run(&mut e, ms(200.0))[0][ms(100.0)..]) > 0.1);
    e.pedal(false);
    run(&mut e, ms(8.0));
    assert!(peak(&run(&mut e, ms(50.0))[0][ms(3.0)..]) < 1e-3);
    e.note_on(note(G2), 1.0);
    run(&mut e, ms(200.0));
    e.choke(Who::default());
    assert!(peak(&run(&mut e, ms(50.0))[0][ms(4.0)..]) < 1e-3);
}

#[test]
fn it_sounds_the_same_at_every_rate() {
    for name in ["Hardstyle Anthem", "Raw Bite", "Reverse Bass"] {
        let level = |rate: f64| {
            let mut e = engine(&held(&sound(name)), rate);
            e.note_on(note(G2), 1.0);
            let (mut l, mut r) = (vec![0.0; (0.36 * rate) as usize], vec![0.0; (0.36 * rate) as usize]);
            e.process(&mut l, &mut r);
            assert!(l.iter().all(|x| x.is_finite()));
            db(rms(&l.iter().map(|x| f64::from(*x)).collect::<Vec<_>>()))
        };
        let home = level(SR);
        for rate in [44_100.0, 88_200.0, 96_000.0, 192_000.0] {
            assert!((level(rate) - home).abs() < 0.15, "{name} at {rate}: {} against {home}", level(rate));
        }
    }
}

#[test]
fn moving_any_parameter_while_it_sounds_makes_no_jump() {
    let base = held(&sound("Hardstyle Long"));
    let steepest = |x: &[f32]| x.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f32::max);
    for i in (0..COUNT).filter(|i| !TABLE[*i].spec.is_stepped()) {
        let spec = &TABLE[i].spec;
        // How steep the wave is when the parameter rests at a place.
        let resting = |at: f32| {
            let mut e = engine(&base.clone().with(spec.key, spec.from_normalized(at)), SR);
            e.note_on(note(G2), 1.0);
            steepest(&run(&mut e, ms(400.0))[0][ms(300.0)..])
        };
        let mut e = engine(&base, SR);
        e.note_on(note(G2), 1.0);
        let mut before = steepest(&run(&mut e, ms(400.0))[0][ms(300.0)..]);
        let mut from = spec.to_normalized(base.values[i]);
        for at in [0.1, 0.9, 0.3] {
            e.set_value(i, spec.from_normalized(at));
            let moving = steepest(&run(&mut e, ms(60.0))[0]);
            let after = steepest(&run(&mut e, ms(60.0))[0]);
            let mut most = before.max(after);
            if moving >= 1.4 * most + 0.03 {
                // On its way it passes places where the wave is steeper than at either end.
                most = (1..12).map(|n| resting(from + (at - from) * n as f32 / 12.0)).fold(most, f32::max);
            }
            assert!(moving < 1.4 * most + 0.03, "{} jumps by {moving}, at rest at most {most}", spec.name);
            (before, from) = (after, at);
        }
    }
}
