//! Keys down, keys up, again and again, dampers and the pedal.

mod common;
use common::*;
use piano_engine::render::engine;
use piano_engine::{factory_patches, Engine, Patch, Who};

fn play(e: &mut Engine, seconds: f64) -> Vec<f32> {
    mono(&run(e, (seconds * SR) as usize))
}

#[test]
fn a_key_let_go_is_damped_as_by_felt_and_not_cut() {
    for name in ["Upright Dry", "Studio Grand"] {
        for key in [40u8, 60, 76] {
            let mut e = engine(&sound(name), SR);
            e.note_on(note(key), 0.8);
            let held = play(&mut e, 0.5);
            off(&mut e, key);
            let x = play(&mut e, 1.0);
            let before = level(&held, 0.45, 0.5);
            let down: Vec<f64> = [0.0, 0.02, 0.04, 0.08, 0.15, 0.3].iter().map(|t| before - level(&x, *t, t + 0.02)).collect();
            println!("{name} {key}: down by {down:.1?} dB after 0, 20, 40, 80, 150, 300 ms");
            assert!(down[1] < 17.0 && down[2] < 25.0, "it is no gate: {down:.1?}");
            assert!(down[4] > if key == 40 { 22.0 } else { 40.0 }, "but it is soon quiet: {down:.1?}");
            assert!(down.windows(2).all(|w| w[1] > w[0]), "{down:.1?}");
        }
    }
}

#[test]
fn felt_takes_the_high_partials_first() {
    let mut e = engine(&bare(0.0), SR);
    e.note_on(note(48), 0.9);
    let held = play(&mut e, 0.4);
    off(&mut e, 48);
    let x = play(&mut e, 0.3);
    let bright = |x: &[f32]| Spectrum::of(x, SR).middle();
    let (before, after) = (bright(part(&held, 0.3, 0.4)), bright(part(&x, 0.05, 0.15)));
    println!("mean frequency {before:.0} Hz held, {after:.0} Hz under the damper");
    assert!(after < 0.85 * before);
}

#[test]
fn the_shortest_strings_have_no_damper() {
    let left = |key: u8| {
        let mut e = engine(&bare(0.0), SR);
        e.note_on(note(key), 0.9);
        play(&mut e, 0.03);
        off(&mut e, key);
        let x = play(&mut e, 0.2);
        level(&x, 0.0, 0.01) - level(&x, 0.13, 0.15)
    };
    let (damped, free) = (left(89), left(90));
    println!("key 89 is {damped:.1} dB down after 130 ms, key 90 {free:.1}");
    assert!(damped > free + 20.0);
}

#[test]
fn no_two_notes_of_a_repeated_key_are_the_same() {
    for name in ["Upright Dry", "Dance Hall Upright"] {
        let mut e = engine(&sound(name), SR);
        let mut all = Vec::new();
        for _ in 0..6 {
            e.note_on(note(60), 0.7);
            let mut x = play(&mut e, 0.08);
            off(&mut e, 60);
            x.extend(play(&mut e, 0.8));
            all.push(x);
        }
        for i in 0..6 {
            for j in 0..i {
                let differ: Vec<f32> = all[i].iter().zip(&all[j]).map(|(a, b)| a - b).collect();
                let apart = level(&differ, 0.0, 0.1) - level(&all[j], 0.0, 0.1);
                let louder = level(&all[i], 0.0, 0.1) - level(&all[j], 0.0, 0.1);
                assert!((-45.0..-4.0).contains(&apart) && louder.abs() < 2.0, "{name} {i} {j}: {apart:.1} dB, {louder:.1} dB louder");
            }
        }
    }
}

#[test]
fn a_key_struck_again_while_it_rings_goes_on_from_there() {
    let mut e = engine(&sound("Upright Dry"), SR);
    e.note_on(note(52), 0.9);
    let before = play(&mut e, 0.4);
    e.note_on(note(52), 0.4);
    let after = play(&mut e, 0.2);
    let step = |x: &[f32]| x.windows(2).fold(0.0f32, |m, w| m.max((w[1] - w[0]).abs()));
    assert!((after[0] - before[before.len() - 1]).abs() < 1.5 * step(&before[before.len() - 4800..]));
    assert_eq!(e.telemetry().voices, 1);
}

#[test]
fn the_pedal_holds_notes_and_lets_every_other_string_ring_along() {
    // One short note; then all of it that has nothing to do with that key.
    let rest = |pedal: f32, ringing: f32| {
        let mut e = engine(&sound("Studio Grand").with("ringing", ringing), SR);
        e.pedal(pedal);
        e.note_on(note(48), 0.9);
        play(&mut e, 0.2);
        // Only this key is damped, by hand; the pedal stays.
        e.choke(Who::key(48));
        play(&mut e, 0.3);
        level(&play(&mut e, 0.5), 0.0, 0.5)
    };
    let mut e = engine(&sound("Studio Grand"), SR);
    e.note_on(note(48), 0.9);
    let direct = level(&play(&mut e, 0.5), 0.0, 0.5);
    let (down, up, none) = (rest(1.0, 0.5) - direct, rest(0.0, 0.5) - direct, rest(1.0, 0.0) - direct);
    println!("what other strings ring, against the note: {down:.1} dB with the pedal, {up:.1} without, {none:.1} without ringing");
    assert!((-42.0..-18.0).contains(&down), "{down:.1}");
    assert!(up < down - 20.0 && none < down - 20.0);

    // And the note itself goes on.
    let mut e = engine(&bare(1.0), SR);
    e.pedal(1.0);
    e.note_on(note(48), 0.9);
    let held = play(&mut e, 0.3);
    off(&mut e, 48);
    let on = play(&mut e, 0.5);
    assert!(level(&held, 0.2, 0.3) - level(&on, 0.4, 0.5) < 6.0);
    e.pedal(0.0);
    let gone = play(&mut e, 0.5);
    assert!(level(&held, 0.2, 0.3) - level(&gone, 0.4, 0.5) > 50.0);
}

#[test]
fn half_a_pedal_only_brushes() {
    let after = |pedal: f32| {
        let mut e = engine(&bare(0.0), SR);
        e.pedal(pedal);
        e.note_on(note(55), 0.8);
        let held = play(&mut e, 0.3);
        off(&mut e, 55);
        level(&held, 0.2, 0.3) - level(&play(&mut e, 0.6), 0.5, 0.6)
    };
    let (up, half, down) = (after(0.0), after(0.6), after(1.0));
    println!("half a second after the key: {up:.1} dB down, {half:.1} at .6 of the pedal, {down:.1} with all of it");
    assert!(up > half + 15.0 && half > down + 3.0);
}

#[test]
fn everything_ends_in_exact_silence() {
    for patch in factory_patches() {
        let mut e = engine(&patch, SR);
        assert!(play(&mut e, 0.1).iter().all(|x| *x == 0.0), "silence in, silence out");
        for key in [30, 60, 100] {
            e.note_on(note(key), 1.0);
        }
        play(&mut e, 0.2);
        e.all_notes_off();
        let x = play(&mut e, 12.0);
        assert!(e.is_idle(), "{} still sounds", patch.name);
        assert!(x[x.len() - 100..].iter().all(|x| *x == 0.0));
        let dc = x.iter().sum::<f32>() / x.len() as f32;
        assert!(dc.abs() < 1e-4);
    }
}

#[test]
fn cutting_and_stealing_do_not_click() {
    // What is over 8 kHz in a stretch where a low, soft note is cut off.
    let high = |x: &[f32]| {
        let s = Spectrum::of(x, SR);
        s.most(8000.0, 20_000.0)
    };
    let mut e = engine(&bare(1.0), SR);
    e.note_on(note(36), 0.3);
    let before = play(&mut e, 0.5);
    e.choke(Who::key(36));
    let mut x = before[before.len() - 2048..].to_vec();
    x.extend(play(&mut e, 0.05));
    let loud = Spectrum::of(&before[before.len() - 4096..], SR).most(30.0, 1000.0);
    println!("over 8 kHz: {:.1} dB under the note", loud - high(&x[..4096]));
    assert!(loud - high(&x[..4096]) > 55.0);
    assert_eq!(peak(&play(&mut e, 0.5)[20_000..]), 0.0);

    // More keys than there is room for.
    let mut e = engine(&Patch::init().with("pedal", 1.0), SR);
    for key in 24..104 {
        e.note_on(note(key), 0.5);
        play(&mut e, 0.01);
    }
    assert!(usize::from(e.telemetry().voices) <= piano_engine::engine::KEYS + 8);
}

#[test]
fn ten_held_notes_stay_within_their_partials() {
    let mut e = engine(&sound("Studio Grand"), SR);
    for key in [36, 43, 48, 52, 55, 60, 64, 67, 72, 76] {
        e.note_on(note(key), 0.9);
    }
    let mut awake = Vec::new();
    for _ in 0..5 {
        play(&mut e, 0.5);
        awake.push(e.partials());
    }
    println!("partials awake every half second: {awake:?}");
    assert!(awake[0] <= 640 && awake[1] < awake[0] && awake[4] < awake[1], "{awake:?}");
}
