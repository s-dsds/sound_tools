//! Cables, mutes and the points where a song can be tapped.

mod common;

use common::*;
use hum_engine::Engine;
use hum_link::{Point, Render};
use hum_song::{Builder, CableId, MachineId, MachineKind, NoteRule, Song, TrackSpec, Transfer};
use std::sync::Arc;

/// Two gates, the first with velocity 1 on both sides, the second with 0.5; both hold one note from start to end.
struct Two {
    b: Builder,
    gates: [MachineId; 2],
    cables: [CableId; 2],
}

fn two(engine: &mut Engine) -> Two {
    let mut b = Builder::new("Two", 120.0);
    let gates = [add_gate(engine, &mut b, "One"), add_gate(engine, &mut b, "Two")];
    let cables = gates.map(|gate| b.song.cables_out_of(gate).next().unwrap().id);
    let numbers = gates.map(|gate| b.instrument(gate));
    let tracks = [TrackSpec::notes("One", numbers[0], 1), TrackSpec::notes("Two", numbers[1], 1)];
    let pattern = b.pattern("A", 4, &tracks, "00: C-4 .. 7F | E-4 .. 40");
    b.play(pattern, 0.0);
    Two { b, gates, cables }
}

/// The levels in the middle of the song, where everything has settled.
#[track_caller]
fn levels(engine: &mut Engine, song: Song, point: Point) -> [f32; 2] {
    let sound = hear(engine, &Render { point, ..everything(&Arc::new(song)) });
    sound.map(|side| side[side.len() / 2])
}

#[track_caller]
fn assert_near(found: [f32; 2], expected: [f32; 2]) {
    assert!(found.iter().zip(expected).all(|(found, expected)| (found - expected).abs() < 1e-5), "{found:?} instead of {expected:?}");
}

const HALF: f32 = 0.1 * 64.0 / 127.0;

#[test]
fn a_cables_gain_and_pan_and_mute_are_heard() {
    let mut engine = engine();
    let Two { mut b, cables, .. } = two(&mut engine);
    assert_near(levels(&mut engine, b.song.clone(), Point::Master), [0.1 + HALF, -(0.1 + HALF)]);
    b.song.set_cable_gain(cables[0], 0.5).unwrap();
    assert_near(levels(&mut engine, b.song.clone(), Point::Master), [0.05 + HALF, -(0.05 + HALF)]);
    b.song.mute_cable(cables[1], true).unwrap();
    assert_near(levels(&mut engine, b.song.clone(), Point::Master), [0.05, -0.05]);
    b.song.set_cable_pan(cables[0], -1.0).unwrap();
    let [left, right] = levels(&mut engine, b.song.clone(), Point::Master);
    assert!(left >= 0.05 && right.abs() < 1e-6, "all on the left: {left} and {right}");
}

#[test]
fn a_rendered_machine_or_cable_is_that_signal_alone() {
    let mut engine = engine();
    let Two { mut b, gates, cables } = two(&mut engine);
    b.song.set_cable_gain(cables[0], 0.5).unwrap();
    let points = [
        (Point::Machine { machine: gates[0], port: HELD }, [0.1, -0.1]),
        (Point::Machine { machine: gates[1], port: HELD }, [HALF, -HALF]),
        (Point::Cable(cables[0]), [0.05, -0.05]),
        (Point::Cable(cables[1]), [HALF, -HALF]),
        (Point::Machine { machine: b.song.master_id(), port: 0 }, [0.05 + HALF, -0.05 - HALF]),
        (Point::Master, [0.05 + HALF, -0.05 - HALF]),
    ];
    for (point, expected) in points {
        assert_near(levels(&mut engine, b.song.clone(), point), expected);
    }
}

#[test]
fn a_signal_that_goes_to_two_machines_is_whole_at_each_of_its_cables() {
    let mut engine = engine();
    let Two { mut b, gates, cables } = two(&mut engine);
    let echo = add(&mut engine, &mut b, FIXTURE, "Behind");
    let into = b.song.connect_audio((gates[0], HELD), (echo, 0)).unwrap();
    b.song.set_cable_gain(into, 0.25).unwrap();
    assert_near(levels(&mut engine, b.song.clone(), Point::Cable(into)), [0.025, -0.025]);
    assert_near(levels(&mut engine, b.song.clone(), Point::Cable(cables[0])), [0.1, -0.1]);
    assert_near(levels(&mut engine, b.song.clone(), Point::Master), [0.125 + HALF, -0.125 - HALF]);
}

#[test]
fn a_muted_machine_is_silent_and_a_bypassed_effect_lets_the_sound_through() {
    let mut engine = engine();
    let Two { mut b, gates, .. } = two(&mut engine);
    b.song.machine_mut(gates[0]).unwrap().muted = true;
    assert_near(levels(&mut engine, b.song.clone(), Point::Master), [HALF, -HALF]);
    b.song.machine_mut(gates[0]).unwrap().muted = false;
    let effect = add(&mut engine, &mut b, FIXTURE, "Effect");
    b.set(effect, "Gain", 0.5);
    let cable = b.song.cables_out_of(gates[0]).next().unwrap().id;
    b.song.disconnect(cable).unwrap();
    b.song.connect_audio((gates[0], HELD), (effect, 0)).unwrap();
    assert_near(levels(&mut engine, b.song.clone(), Point::Master), [0.05 + HALF, -0.05 - HALF]);
    b.song.machine_mut(effect).unwrap().bypassed = true;
    assert_near(levels(&mut engine, b.song.clone(), Point::Master), [0.1 + HALF, -0.1 - HALF]);
}

#[test]
fn muted_and_solo_lanes_and_muted_tracks_are_silent() {
    let mut engine = engine();
    let mut b = Builder::new("Lanes", 120.0);
    let gate = add_gate(&mut engine, &mut b, "Gate");
    let number = b.instrument(gate);
    let tracks = [TrackSpec::notes("Low", number, 1), TrackSpec::notes("High", number, 1)];
    let (first, second) = (b.lane("One"), b.lane("Two"));
    for (lane, text) in [(first, "00: C-4 .. 7F | E-4 .. 40"), (second, "00: G-4 .. 20")] {
        let pattern = b.pattern("A", 4, &tracks, text);
        b.clip(lane, pattern, 0.0);
    }
    let quarter = 0.1 * 32.0 / 127.0;
    let mut hear = |b: &Builder| levels(&mut engine, b.song.clone(), Point::Master)[0];
    let near = |found: f32, expected: f32| assert!((found - expected).abs() < 1e-5, "{found} instead of {expected}");
    near(hear(&b), 0.1 + HALF + quarter);
    let pattern = b.song.patterns[0].id;
    b.song.pattern_mut(pattern).unwrap().tracks[1].muted = true;
    near(hear(&b), 0.1 + quarter);
    b.song.lane_mut(second).unwrap().solo = true;
    near(hear(&b), quarter);
    b.song.lane_mut(second).unwrap().solo = false;
    b.song.lane_mut(second).unwrap().muted = true;
    near(hear(&b), 0.1);
}

#[test]
fn the_masters_volume_is_that_of_the_song() {
    let mut engine = engine();
    let Two { mut b, .. } = two(&mut engine);
    b.volume(0.5);
    let song = Arc::new(b.build());
    let [left, _] = hear(&mut engine, &everything(&song));
    assert!((left[0] - 0.5 * (0.1 + HALF)).abs() < 1e-5, "from the first frame on: {}", left[0]);
}

/// A hub that hands the notes of one track to the two gates.
fn split(engine: &mut Engine, rules: [NoteRule; 2]) -> [f32; 2] {
    let mut b = Builder::new("Split", 120.0);
    let hub = b.song.add_machine("Hub", MachineKind::NoteHub, (0, 0)).unwrap();
    let gates = [add_gate(engine, &mut b, "One"), add_gate(engine, &mut b, "Two")];
    for (gate, rule) in gates.iter().zip(rules) {
        b.song.connect_notes(hub, *gate, rule).unwrap();
    }
    let number = b.instrument(hub);
    let pattern = b.pattern("A", 4, &[TrackSpec::notes("Hub", number, 2)], "00: C-3 .. 7F  C-6 .. 40");
    b.play(pattern, 0.0);
    let song = b.build();
    gates.map(|gate| levels(engine, song.clone(), Point::Machine { machine: gate, port: HELD })[0])
}

#[test]
fn a_note_cables_rule_says_which_notes_get_through_and_how_loud() {
    let mut engine = engine();
    let both = split(&mut engine, [NoteRule::default(), NoteRule::default()]);
    assert_near(both, [0.1 + HALF; 2]);
    // C-6 is key 72, C-3 is 36.
    let low = NoteRule { key_high: 59, ..NoteRule::default() };
    let high = NoteRule { key_low: 60, velocity: Transfer::range(1.0, 0.0), ..NoteRule::default() };
    let parted = split(&mut engine, [low, high]);
    assert_near(parted, [0.1, 0.1 * (1.0 - 64.0 / 127.0)]);
}

#[test]
fn a_note_cable_transposes() {
    let mut engine = engine();
    let mut b = Builder::new("Higher", 120.0);
    let hub = b.song.add_machine("Hub", MachineKind::NoteHub, (0, 0)).unwrap();
    let synth = add(&mut engine, &mut b, FIXTURE, "Synth");
    let direct = b.instrument(synth);
    let cable = b.song.connect_notes(hub, synth, NoteRule { transpose: 12, ..NoteRule::default() }).unwrap();
    let through_hub = b.instrument(hub);
    let one = b.pattern("A", 4, &[TrackSpec::notes("Hub", through_hub, 1)], "00: C-4 .. 7F");
    let two = b.pattern("B", 4, &[TrackSpec::notes("Direct", direct, 1)], "00: C-5 .. 7F");
    let song = Arc::new(b.song.clone());
    let [higher, same] = [one, two].map(|pattern| hear(&mut engine, &of_pattern(&song, pattern)));
    assert!(peak(&higher[0]) > 0.05);
    assert_same(&higher, &same);
    b.song.mute_cable(cable, true).unwrap();
    let muted = hear(&mut engine, &of_pattern(&Arc::new(b.build()), one));
    assert_eq!(peak(&muted[0]), 0.0);
}
