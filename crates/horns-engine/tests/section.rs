//! The three together, and the engine around them.

mod common;
use common::*;
use horns_engine::engine::SEATS;
use horns_engine::measure::{db, rms};
use horns_engine::params::{SAX, TROMBONE, TRUMPET};
use horns_engine::{Articulation, Engine, Expression, Patch};

fn section() -> Patch {
    Patch::init()
}

/// What the player `who` of `patch` does with a note while the others are away: when it starts and
/// how far it is off.
fn habit(patch: &Patch, who: usize, key: u8) -> (f64, f64) {
    let p = WHO.iter().enumerate().fold(patch.clone(), |p, (i, w)| p.with(&format!("{w}_on"), f32::from(u8::from(i == who))));
    let x = note(&p, key, 0.7, 1.0, 0.5);
    let start = x.iter().position(|v| v.abs() > 0.002).unwrap() as f64 / SR;
    (start, 100.0 * off(&x, key, 0.35, 0.0).unwrap())
}

#[test]
fn the_players_are_people_but_play_in_tune() {
    let patch = WHO.iter().fold(section().with("looseness", 1.0).with("air", 0.0), |p, w| p.with(&format!("{w}_vib_depth"), 0.0));
    let habits: Vec<(f64, f64)> = (0..3).map(|who| habit(&patch, who, 60)).collect();
    let tight: Vec<(f64, f64)> = (0..3).map(|who| habit(&patch.clone().with("looseness", 0.0), who, 60)).collect();
    println!("{habits:?} {tight:?}");
    for i in 0..3 {
        assert!(habits[i].1.abs() < 14.0 && habits[i].0 < 0.06, "{habits:?}");
        let j = (i + 1) % 3;
        assert!((habits[i].0 - habits[j].0).abs() > 0.0005 && (habits[i].1 - habits[j].1).abs() > 0.5, "they differ: {habits:?}");
        assert!(habits[i].0 > tight[i].0, "looseness is lateness");
    }
}

#[test]
fn the_players_stand_apart() {
    let mut e = playing(&section().with("trumpet_on", 0.0).with("trombone_pan", 1.0).with("sax_on", 0.0));
    e.note_on(55, 0.8);
    let [l, r] = run(&mut e, 0.5);
    assert!(rms(&r) > 0.02 && rms(&l) < 1e-3 * rms(&r), "{} {}", rms(&l), rms(&r));
    let mut e = playing(&section().with("trumpet_on", 0.0).with("trombone_pan", 1.0).with("sax_on", 0.0).with("spread", 0.0));
    e.note_on(55, 0.8);
    let [l, r] = run(&mut e, 0.5);
    assert!((rms(&l) / rms(&r) - 1.0).abs() < 0.01, "without spread all stand in the middle");
}

/// The keys the players sound: trumpet, trombone, saxophone.
fn keys(e: &Engine) -> [Option<u8>; 3] {
    e.telemetry().players.map(|p| p.key)
}

#[test]
fn a_voicing_gives_each_player_a_note_of_its_own() {
    for (voicing, key, want) in [("Octaves", 72, [72, 60, 60]), ("Major", 72, [72, 64, 67]), ("Seventh", 60, [70, 60, 64]), ("Ninth", 58, [72, 62, 68])] {
        let mut e = playing(&section().pick("voicing", voicing));
        e.note_on(key, 0.7);
        run(&mut e, 0.1);
        assert_eq!(keys(&e), want.map(Some), "{voicing}");
    }
}

#[test]
fn a_chord_struck_at_once_is_dealt_out_from_the_top() {
    let mut e = playing(&section().pick("voicing", "Divide"));
    for key in [60, 72, 65] {
        e.note_on(key, 0.7);
    }
    run(&mut e, 0.1);
    assert_eq!(keys(&e), [Some(72), Some(60), Some(65)]);
    // The one who is free takes the next key.
    e.note_off(65);
    e.note_on(67, 0.7);
    run(&mut e, 0.3);
    assert_eq!(keys(&e)[SAX], Some(67));
    assert_eq!((keys(&e)[TRUMPET], keys(&e)[TROMBONE]), (Some(72), Some(60)));
}

#[test]
fn the_size_of_the_blocks_changes_nothing() {
    let patch = section().pick("voicing", "Seventh").with("looseness", 0.7);
    let play = |sizes: &[usize]| {
        let mut e = playing(&patch);
        let events: [(usize, u8, f32); 9] =
            [(100, 60, 0.8), (3000, 63, 0.6), (9000, 60, 0.0), (9001, 67, 1.0), (12_000, 63, 0.0), (20_000, 67, 0.0), (20_000, 55, 0.7), (26_000, 200, 0.4), (30_000, 55, 0.0)];
        let (mut out, mut at, mut i) = ([Vec::new(), Vec::new()], 0, 0);
        for size in sizes.iter().cycle() {
            while let Some((_, key, v)) = events.get(i).filter(|n| n.0 == at) {
                match (*key, *v) {
                    (200, v) => e.expression(None, Expression::Tuning, v),
                    (key, 0.0) => e.note_off(key),
                    (key, v) => e.note_on(key, v),
                }
                i += 1;
            }
            let next = events.get(i).map_or(40_000, |n| n.0);
            let n = (*size).min(next - at);
            let (mut l, mut r) = (vec![1.0; n], vec![1.0; n]);
            e.process(&mut l, &mut r);
            out[0].extend(l);
            out[1].extend(r);
            at += n;
            if at == 40_000 {
                return out;
            }
        }
        unreachable!()
    };
    let whole = play(&[40_000]);
    assert!(rms(&whole[0]) > 0.01);
    assert!(play(&[1, 7, 64, 333]) == whole && play(&[128]) == whole);
}

#[test]
fn after_a_reset_the_same_notes_sound_the_same() {
    let mut e = playing(&section());
    let mut take = || {
        e.note_on(60, 0.8);
        let first = run(&mut e, 0.2);
        e.pitch_bend(0.5);
        e.note_on(64, 0.8);
        let second = run(&mut e, 0.2);
        e.reset();
        [first, second]
    };
    assert!(take() == take());
}

#[test]
fn every_way_to_end_a_note_ends_in_silence() {
    let end = |stop: &dyn Fn(&mut Engine), within: f64| {
        let mut e = playing(&section());
        e.note_on(60, 0.8);
        e.note_on(64, 0.8);
        run(&mut e, 0.3);
        stop(&mut e);
        run(&mut e, within);
        let [l, r] = run(&mut e, 0.1);
        assert!(e.is_idle() && l.iter().chain(&r).all(|x| *x == 0.0));
    };
    end(&|e| [60, 64].iter().for_each(|k| e.note_off(*k)), 0.5);
    end(&Engine::all_notes_off, 0.5);
    end(&Engine::all_off, 0.02);
    end(&|e| [60, 64].iter().for_each(|k| e.choke(*k)), 0.02);
    // Switched off while playing.
    end(&|e| ["trumpet_on", "trombone_on", "sax_on"].iter().for_each(|k| e.values[horns_engine::params::index_of(k).unwrap()] = 0.0), 0.02);
}

#[test]
fn cutting_a_note_does_not_click() {
    let mut e = playing(&section());
    e.note_on(60, 0.8);
    let [before, _] = run(&mut e, 0.5);
    e.all_off();
    let [after, _] = run(&mut e, 0.1);
    let jump = |x: &[f32]| x.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0f32, f32::max);
    assert!(jump(&after) <= 1.2 * jump(&before[12_000..]), "{} {}", jump(&after), jump(&before[12_000..]));
}

#[test]
fn more_keys_than_seats_and_the_same_key_again_are_no_trouble() {
    let mut e = playing(&section());
    for round in 0..3 {
        for key in 50..50 + 2 * SEATS as u8 {
            e.note_on(key, 0.6);
            e.note_on(key, 0.9);
            let [l, _] = run(&mut e, 0.02);
            assert!(l.iter().all(|x| x.is_finite() && x.abs() < 8.0), "{round}");
        }
        (0..128).for_each(|key| e.note_off(key));
        run(&mut e, 0.6);
        assert!(e.is_idle(), "{round}");
    }
    e.note_on(60, f32::NAN);
    e.note_off(60);
    run(&mut e, 0.6);
    assert!(e.is_idle(), "a note let go before it began");
}

#[test]
fn the_articulation_is_the_one_set_when_the_note_was_given() {
    let how = horns_engine::params::index_of("articulation").unwrap();
    let mut e = playing(&alone(0).with("stab", 60.0));
    e.values[how] = Articulation::Stab as usize as f32;
    e.note_on(60, 0.8);
    e.values[how] = Articulation::Plain as usize as f32;
    let [x, _] = run(&mut e, 0.5);
    assert!(db(rms(part(&x, 0.3, 0.5))) < -60.0, "a stab, though the knob has moved on");
    e.note_on(62, 0.8);
    let [x, _] = run(&mut e, 0.5);
    assert!(db(rms(part(&x, 0.3, 0.5))) > -40.0);
}

#[test]
fn wheels_and_expressions_bend_push_and_place() {
    let hear = |act: &dyn Fn(&mut Engine)| {
        let mut e = playing(&alone(0));
        e.note_on(65, 0.5);
        act(&mut e);
        run(&mut e, 0.7)
    };
    let level = |x: &[f32]| db(rms(part(x, 0.3, 0.7)));
    let plain = hear(&|_| {});
    let up = |x: [Vec<f32>; 2], near: f64| off(&x[0], 65, 0.5, near).unwrap_or(f64::NAN);
    assert!((up(hear(&|e| e.pitch_bend(1.0)), 2.0) - 2.0).abs() < 0.1);
    let down = up(hear(&|e| e.expression(Some(65), Expression::Tuning, -3.0)), -3.0);
    assert!((down + 3.0).abs() < 0.1, "{down}");
    assert!(up(hear(&|e| e.expression(Some(64), Expression::Tuning, -3.0)), 0.0).abs() < 0.1, "another key's");
    assert!(level(&hear(&|e| e.pressure(1.0))[0]) > level(&plain[0]) + 4.0);
    assert!(level(&hear(&|e| e.pedal(0.4))[0]) < level(&plain[0]) - 5.0);
    let [l, r] = hear(&|e| e.expression(None, Expression::Pan, 1.0));
    assert!(rms(&l) < 0.01 * rms(&r));
}
