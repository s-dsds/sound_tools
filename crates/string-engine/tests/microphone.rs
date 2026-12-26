//! The second input of the rig: the microphones of the Upright, apart from its pickup. And how the two
//! are together again behind a rig that has both.

mod common;
use common::*;
use string_engine::rig::{Board, End, INPUTS};
use string_engine::{factory_take, render, Kind, Patch};

/// The string as it comes out of one input, with nothing behind it.
fn heard(patch: Patch, input: u8) -> [Vec<f32>; 2] {
    let mut board = Board::EMPTY;
    board.rig.connect(End::Input(input), End::Output, 1.0);
    let mut patch = patch.with("master_clip", 0.0);
    patch.set_board(&board);
    render(&patch, SR, &notes(keys(patch.kind), 0.1, 1.0, 0.8), 120.0, 0.8)
}

#[test]
fn the_microphones_know_nothing_of_the_pickup() {
    assert_eq!(INPUTS, 2);
    let blend = |v: f32| dry(Kind::Upright).with("body_blend", v);
    assert_eq!(heard(blend(0.0), 1), heard(blend(1.0), 1), "the blend is for the cable");
    assert_ne!(heard(blend(0.0), 0), heard(blend(1.0), 0));
    let [l, r] = heard(blend(1.0).with("master_width", 1.0).with("body_distance", 0.6), 1);
    assert!(peak(&l) > 0.01, "{:.1} dB", db(peak(&l)));
    assert_ne!(l, r, "there are two of them");
}

#[test]
fn an_instrument_without_microphones_is_heard_through_its_cable() {
    for kind in [Kind::Offbeat, Kind::Wacka, Kind::Roots] {
        assert_eq!(heard(dry(kind), 0), heard(dry(kind), 1), "{kind:?}");
    }
}

#[test]
fn the_microphone_and_the_amp_under_it_make_each_other_bigger() {
    // The first two takes have no amp.
    let init = factory_take(Kind::Upright, 0, Kind::Upright.take_named("open").unwrap()).clone();
    let small = init.clone().with("body_size", 0.1).with("strings_kind", 1.0);
    let rigs = [init.clone(), small, init.clone().rigged("Round Fifteen"), init.rigged("Late Set")];
    let mut thin = Vec::new();
    for (i, patch) in rigs.into_iter().enumerate() {
        // Neither a compressor nor a machine that would even out what is to be measured.
        let (mut patch, mut board) = (patch.clone().with("master_clip", 0.0), patch.board());
        for key in ["squeeze", "tape", "room"] {
            if let Some(place) = board.rig.find(|m| m.key == key) {
                board.knobs[place][0] = 0.0;
            }
        }
        patch.set_board(&board);
        // The rig without everything that begins at one of the inputs.
        let without = |input: u8| {
            let (mut patch, mut board) = (patch.clone(), patch.board());
            let ways = board.ways_out(End::Input(input));
            assert!(!ways.is_empty(), "rig {i} does without input {input}");
            ways.iter().for_each(|w| board.rig.cables[*w] = None);
            patch.set_board(&board);
            patch
        };
        let (amp, microphone) = (without(1), without(0));
        for key in (28..=52).step_by(4) {
            // Where two ways of one string may eat each other.
            let level = |p: &Patch| between(&render(p, SR, &notes(&[key], 0.1, 1.0, 0.8), 60.0, 1.2), 30.0, 150.0);
            let [both, amp, microphone] = [&patch, &amp, &microphone].map(level);
            let gain = both - amp.max(microphone);
            println!("rig {i} key {key}: together {both:.1} dB, amp {amp:.1}, microphone {microphone:.1}: {gain:+.1}");
            if gain < 1.0 {
                thin.push(format!("rig {i} key {key}: {gain:+.1} dB against the louder one alone"));
            }
        }
    }
    assert!(thin.is_empty(), "{thin:#?}");
}
