//! The parameter "Wobble Lane": ready-made lanes instead of the patch's own, switched by a song.

mod common;
use bass_engine::params::{index_of, wobble};
use bass_engine::patch::{Wobble, WobbleShape};
use bass_engine::render::engine;
use bass_engine::{lanes, Engine, Patch, Source};
use common::*;

/// Beats of 32 frames.
const STEP_BEATS: f64 = 32.0 * BPM / 60.0 / SR;

fn choice(name: &str) -> f32 {
    wobble::LANES.iter().position(|l| *l == name).unwrap() as f32
}

fn started(patch: &Patch) -> Engine {
    let mut e = engine(patch, SR);
    e.transport(BPM, Some(0.0));
    e.note_on(36, 1.0);
    e
}

/// The wobble from beat to beat, a value for every 32 frames; `lane` is what is chosen at a beat.
fn follow(e: &mut Engine, beats: f64, lane: &dyn Fn(f64) -> f32) -> Vec<f32> {
    let index = index_of("wobble_lane").unwrap();
    (0..(beats / STEP_BEATS) as usize)
        .map(|i| {
            e.values[index] = lane(i as f64 * STEP_BEATS);
            source(&run(e, 32.0 / SR), Source::Wobble)
        })
        .collect()
}

#[test]
fn a_chosen_lane_plays_exactly_as_if_it_were_drawn_in_the_patch() {
    for (i, name) in wobble::LANES.iter().enumerate().skip(1) {
        let chosen = Patch::init().with("wobble_lane", i as f32);
        let mut drawn = Patch::init();
        drawn.wobble = lanes::lane(i).unwrap().clone();
        let [a, b] = [&chosen, &drawn].map(|p| follow(&mut started(p), 4.0, &|_| p.get("wobble_lane").unwrap()));
        assert_eq!(a, b, "{name}");
    }
}

#[test]
fn a_new_lane_comes_in_on_a_sixteenth_or_with_a_note() {
    let mut p = Patch::init().with("wobble_smooth", 0.0);
    p.wobble = Wobble(vec![bass_engine::patch::WobbleStep { shape: WobbleShape::Closed, ..p.wobble.0[0] }]);
    let open = choice("Open");
    // Asked for between two sixteenths: it waits for the next one.
    let v = follow(&mut started(&p), 2.0, &|b| if b < 1.1 { 0.0 } else { open });
    let opened = v.iter().position(|v| *v > 0.01).unwrap() as f64 * STEP_BEATS;
    assert!((1.248..1.27).contains(&opened), "{opened}");
    // Asked for on the sixteenth itself, or a little late, as a row of a pattern does: at once.
    let late = 5.0 / 1000.0 * BPM / 60.0;
    let v = follow(&mut started(&p), 2.0, &|b| if b < 1.0 + late { 0.0 } else { open });
    let opened = v.iter().position(|v| *v > 0.01).unwrap() as f64 * STEP_BEATS;
    assert!((0.998..1.0 + late + 0.02).contains(&opened), "{opened}");
    // With a note: at once, wherever that is.
    let mut e = started(&p);
    follow(&mut e, 1.1, &|_| 0.0);
    e.note_on(40, 1.0);
    let v = follow(&mut e, 0.1, &|_| open);
    assert!(v[20] > 0.99, "{:?}", &v[..24]);
}

#[test]
fn changing_lanes_never_jumps() {
    // Between lanes that stand still, so that every movement is the change itself.
    let mut p = Patch::init().with("wobble_smooth", 0.0);
    p.wobble = Wobble(vec![bass_engine::patch::WobbleStep { shape: WobbleShape::Closed, ..p.wobble.0[0] }]);
    let v = follow(&mut started(&p), 3.0, &|b| if (b * 2.0) as usize % 2 == 0 { 0.0 } else { choice("Open") });
    let most = v.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f32::max);
    // The value moves in straight lines over 32 frames.
    let in_a_third_of_a_millisecond = most * (0.0003 * SR as f32) / 32.0;
    assert!(in_a_third_of_a_millisecond < 0.05, "{in_a_third_of_a_millisecond}");
    assert!(v.iter().any(|v| *v > 0.999) && v.iter().any(|v| *v < 0.001));
}

#[test]
fn lanes_do_not_depend_on_the_size_of_the_blocks() {
    let p = Patch::init().on(&["filter1"]).route(Source::Wobble, "filter1_cutoff", 0.4);
    let lane = index_of("wobble_lane").unwrap();
    let mut events = vec![(0, Do::On(29, 0.9))];
    events.extend((1..12).map(|i| (i * 5_000, Do::Set(lane, i as f32))));
    let play = |blocks: &[usize]| play_in(&mut engine(&p, SR), &events, 72_000, blocks, Some(0.0));
    let whole = play(&[1000]);
    for blocks in [&[1][..], &[64], &[333], &[7, 512, 31]] {
        assert!(play(blocks) == whole, "{blocks:?}");
    }
}
