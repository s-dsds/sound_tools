//! A boot against one box of the rig: `Engine::kick`.

mod common;
use common::*;
use string_engine::render::engine;
use string_engine::rig::{models, Board, End, Gesture, BOXES};
use string_engine::{Engine, Kind, Patch};

/// A rig of the one device between the instrument and the output, at place 0.
fn single(device: &str) -> Patch {
    let mut board = Board::EMPTY;
    let place = board.put(device, (1.0, 0.0), &[]).unwrap();
    board.rig.connect(End::Input(0), End::Box(place), 1.0);
    board.rig.connect(End::Box(place), End::Output, 1.0);
    with(&board)
}

fn with(board: &Board) -> Patch {
    let mut patch = Patch::init(Kind::Offbeat).with("pickup_hum", 0.0);
    patch.set_board(board);
    patch
}

fn loudest(e: &mut Engine, seconds: f64) -> f64 {
    let [l, r] = run(e, seconds);
    peak(&l).max(peak(&r))
}

/// Nobody notices: it sleeps on, and is silent.
fn nothing(e: &mut Engine, what: &str) {
    assert!(e.is_idle(), "{what}: it woke up");
    assert_eq!(loudest(e, 0.3), 0.0, "{what}");
}

#[test]
fn a_kick_wakes_it_up_is_heard_and_rings_out() {
    let kicked: Vec<&str> = models().filter(|m| m.wants(Gesture::Kick)).map(|m| m.key).collect();
    assert!(kicked.contains(&"spring") && kicked.len() >= 2, "{kicked:?}");
    for device in kicked {
        let mut e = engine(&single(device), SR);
        assert!(e.is_idle());
        e.kick(0, 1.0);
        assert!(!e.is_idle(), "{device}: asleep right after it");
        let mut heard = 0.0f64;
        for step in 0..10 {
            heard = heard.max(loudest(&mut e, 0.02));
            assert!(!e.is_idle() || step > 5, "{device}: asleep {step} times 20 ms after it");
        }
        assert!(heard > 0.003, "{device}: {:.1} dB", db(heard));
        assert!(until_idle(&mut e, 30.0).is_some(), "{device} rings for ever");
        // And again, from its sleep.
        e.kick(0, 1.0);
        assert!(loudest(&mut e, 0.2) > 0.5 * heard, "{device}: only once");
    }
}

#[test]
fn a_kick_right_after_a_change_of_the_values_is_not_lost() {
    let patch = single("spring");
    let mut e = engine(&patch, SR);
    // It sleeps, so the rig starts afresh with the next sound.
    e.set_values(&patch.clone().with("master_volume", -3.0).values);
    e.kick(0, 1.0);
    assert!(loudest(&mut e, 0.2) > 0.003);
}

#[test]
fn a_harder_kick_is_louder_and_more_than_all_of_it_is_all_of_it() {
    let heard = |strength: f32| {
        let mut e = engine(&single("spring"), SR);
        e.kick(0, strength);
        loudest(&mut e, 0.3)
    };
    assert!(heard(1.0) > 1.5 * heard(0.4));
    assert_eq!(heard(1.0), heard(1e30));
}

#[test]
fn an_empty_place_and_one_that_is_not_there_do_nothing() {
    let mut e = engine(&single("spring"), SR);
    for place in [1, BOXES as u8 - 1, BOXES as u8, 200, 255] {
        e.kick(place, 1.0);
        nothing(&mut e, &format!("place {place}"));
    }
}

#[test]
fn a_box_without_springs_does_nothing() {
    for m in models().filter(|m| !m.wants(Gesture::Kick)) {
        let mut e = engine(&single(m.key), SR);
        e.kick(0, 1.0);
        nothing(&mut e, m.key);
    }
}

#[test]
fn a_box_that_is_off_does_nothing() {
    let mut patch = single("spring");
    patch.values[string_engine::params::box_at(0, 0)] = 0.0;
    let mut e = engine(&patch, SR);
    e.kick(0, 1.0);
    nothing(&mut e, "off");
}

#[test]
fn a_strength_that_is_no_number_or_none_at_all_does_nothing() {
    for strength in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -1.0, 0.0] {
        let mut e = engine(&single("spring"), SR);
        e.kick(0, strength);
        nothing(&mut e, &format!("{strength}"));
    }
}

#[test]
fn a_box_with_no_way_to_the_output_does_not_keep_it_awake() {
    let mut board = Board::EMPTY;
    let place = board.put("spring", (1.0, 0.0), &[]).unwrap();
    board.rig.connect(End::Input(0), End::Box(place), 1.0);
    board.rig.connect(End::Input(0), End::Output, 1.0);
    let mut e = engine(&with(&board), SR);
    e.kick(place, 1.0);
    nothing(&mut e, "asleep");
    // Nor while something else sounds.
    e.note_on(57, 0.8);
    run(&mut e, 0.1);
    e.kick(place, 1.0);
    e.note_off(57);
    assert!(until_idle(&mut e, 5.0).is_some());
}

#[test]
fn a_kick_after_the_box_has_been_plugged_in_is_heard() {
    let mut loose = Board::EMPTY;
    let place = loose.put("spring", (1.0, 0.0), &[]).unwrap();
    loose.rig.connect(End::Input(0), End::Output, 1.0);
    let mut plugged = loose;
    plugged.rig.connect(End::Box(place), End::Output, 1.0);
    let mut e = engine(&with(&loose), SR);
    run(&mut e, 0.1);
    e.load(&with(&plugged));
    e.kick(place, 1.0);
    assert!(loudest(&mut e, 0.2) > 0.003);
}
