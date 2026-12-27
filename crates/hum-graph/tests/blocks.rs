//! The same work in blocks of any size gives the same result, to the last bit.

mod common;

use common::*;
use hum_graph::*;
use plugin_host::{Event, EventKind, Expression, NoteAddress, Status};
use std::collections::BTreeMap;

/// All block sizes that are tried meet here, so that the changes come at the same frame for all of them.
const SECTION: usize = 32_000;
const SECTIONS: usize = 6;

/// Notes sound for as long as they are held, each one with its own pitch, velocity and tuning; parameter 1 is the
/// level.
fn organ() -> Box<dyn NodeDevice> {
    let mut held: BTreeMap<i32, (f64, f64)> = BTreeMap::new();
    let (mut level, mut frame) = (1.0, 0u64);
    act(move |block| {
        let mut next = block.events.iter().peekable();
        for i in 0..block.frames {
            while let Some(event) = next.next_if(|event| event.frame as usize <= i) {
                match event.kind {
                    EventKind::NoteOn { note, velocity } => drop(held.insert(note.id, (f64::from(note.key), velocity))),
                    EventKind::NoteOff { note, .. } => {
                        if held.remove(&note.id).is_some() {
                            block.events_out.push(Event::new(i as u32, EventKind::NoteEnd { note }));
                        }
                    }
                    EventKind::NoteExpression { note, value, .. } => {
                        held.entry(note.id).and_modify(|(key, _)| *key += value);
                    }
                    EventKind::ParamValue { value, .. } => level = value,
                    _ => {}
                }
            }
            let tone = |(key, velocity): &(f64, f64)| (frame as f64 * key * 0.001).sin() * velocity;
            let sample = (held.values().map(tone).sum::<f64>() * level * 0.2) as f32;
            block.outputs[0][0][i] = sample;
            block.outputs[0][1][i] = -sample * 0.5;
            frame += 1;
        }
        Status::Continue
    })
}

/// Smooths what comes in, so that every sample hangs on all before it.
fn filter() -> Box<dyn NodeDevice> {
    let mut state = [0.0f32; 2];
    act(move |block| {
        for side in 0..2 {
            for i in 0..block.frames {
                state[side] += (block.inputs[0][side][i] - state[side]) * 0.1;
                block.outputs[0][side][i] = state[side];
            }
        }
        Status::Continue
    })
}

fn song(section: usize) -> Layout {
    let mut song = layout(&[1, 2, 3, 4, 5], &[(1, 3), (2, 3), (3, MASTER), (1, 4), (4, MASTER)]);
    song.audio[0].gain = 0.7;
    song.audio[1].pan = -0.3;
    song.notes = vec![NoteCable::new(100, 5, 1), NoteCable::new(101, 5, 2)];
    song.notes[1].rule = NoteRule { transpose: 7, key_low: 50, velocity: vec![(0.0, 1.0), (1.0, 0.2)], ..NoteRule::default() };
    match section {
        // A cable goes and another one comes, and the rule of a note cable changes.
        2 => {
            song.audio.remove(3);
            song.audio.push(AudioCable { gain: 1.3, ..AudioCable::new(50, 2, 4) });
            song.notes[1].rule.transpose = -5;
        }
        // Two nodes and a note cable go.
        4 => {
            song.nodes.remove(3);
            song.audio.truncate(3);
            song.notes.remove(0);
        }
        _ => {}
    }
    song
}

fn change(rig: &mut Rig, section: usize) {
    rig.apply(&song(section));
    let remote = &mut rig.remote;
    match section {
        0 => {
            for (node, device) in [(1, organ()), (2, organ()), (3, filter()), (4, delay(333)), (5, echo())] {
                remote.put(NodeId(node), device);
            }
        }
        1 => {
            remote.set_gain(CableKey(0), 0.2);
            remote.set_level(0.8);
            remote.set_bypassed(NodeId(3), true);
        }
        2 => {
            // Behind the change of the plan, and one behind the other.
            remote.put(NodeId(4), filter());
            remote.put(NodeId(4), delay(100));
            remote.set_pan(CableKey(50), 0.5);
        }
        3 => {
            remote.set_muted(NodeId(1), true);
            remote.set_cable_muted(CableKey(101), true);
        }
        5 => remote.take(NodeId(3)),
        _ => {}
    }
}

struct Result {
    out: [Vec<f32>; 2],
    taps: [Vec<[f32; 2]>; 2],
    notes: Vec<PassedNote>,
    ends: Vec<(u32, u64)>,
}

/// The events of the whole song, for node 5 or straight for node 1, at frames that no block size is made for.
fn events() -> Vec<(usize, u32, EventKind)> {
    let mut all = Vec::new();
    for i in 0..400usize {
        let at = i * 479 + 11;
        let note = NoteAddress { port: 0, channel: 0, key: (40 + i * 7 % 40) as i16, id: i as i32 };
        all.push((at, 5, EventKind::NoteOn { note, velocity: 0.3 + (i % 5) as f64 * 0.1 }));
        all.push((at + 200, 5, EventKind::NoteExpression { note, expression: Expression::Tuning, value: 0.5 }));
        all.push((at + 1500, 5, EventKind::NoteOff { note, velocity: 0.0 }));
        all.push((at, 1, EventKind::ParamValue { id: 1, value: 0.5 + (i % 3) as f64 * 0.2 }));
    }
    all.sort_by_key(|event| event.0);
    all
}

fn render(block: usize, settings: Settings) -> Result {
    let mut rig = Rig::with(settings);
    let room = SECTION * SECTIONS;
    let points = [TapPoint::Cable(CableKey(0)), TapPoint::Output { node: NodeId(4), port: 0 }];
    let mut taps = points.map(|point| rig.remote.tap(point, room).unwrap());
    let mut notes = rig.remote.tap_notes(CableKey(101), 4096).unwrap();
    let mut out: [Vec<f32>; 2] = Default::default();
    let events = events();
    let mut events = events.iter().peekable();
    rig.block = block;
    while out[0].len() < room {
        let at = out[0].len();
        if at % SECTION == 0 {
            change(&mut rig, at / SECTION);
        }
        let frames = block.min(SECTION - at % SECTION);
        while let Some((frame, node, kind)) = events.next_if(|event| event.0 < at + frames) {
            rig.send(*node, Event::new((frame - at) as u32, *kind));
        }
        let [left, right] = rig.play(frames);
        out[0].extend(left);
        out[1].extend(right);
    }
    assert_eq!(rig.remote.lost(), Lost::default());
    let ends = rig.messages.iter().map(|message| match message {
        Message::Event { node, time, .. } => (node.0, *time),
        _ => panic!("something went wrong"),
    });
    Result {
        ends: ends.collect(),
        out,
        taps: [0, 1].map(|i| {
            let mut all = vec![[0.0; 2]; room];
            assert_eq!(taps[i].read(&mut all), room);
            all
        }),
        notes: std::iter::from_fn(|| notes.read()).collect(),
    }
}

/// Asserting on whole vectors would print them.
fn assert_same<T: PartialEq + std::fmt::Debug>(what: &str, one: &[T], other: &[T]) {
    assert_eq!(one.len(), other.len(), "{what}");
    let first = one.iter().zip(other).position(|(a, b)| a != b);
    assert!(first.is_none(), "{what} differs at {first:?}: {:?}", first.map(|i| (&one[i], &other[i])));
}

#[test]
fn the_size_of_the_blocks_does_not_matter() {
    let settings = Settings::new(RATE, 1000);
    let one = render(1000, settings);
    assert!(one.out[0].iter().any(|sample| sample.abs() > 0.05) && one.taps[1].iter().any(|frame| frame[0] != 0.0));
    assert!(one.notes.len() > 100 && one.ends.len() > 100);
    // The last one leaves it to the graph to cut the blocks.
    let small = Settings { max_frames: 37, ..settings };
    for (block, settings) in [(64, settings), (256, settings), (7, settings), (SECTION, settings), (1000, small)] {
        let other = render(block, settings);
        for i in 0..2 {
            assert_same(&format!("side {i} in blocks of {block}"), &one.out[i], &other.out[i]);
            assert_same(&format!("tap {i} in blocks of {block}"), &one.taps[i], &other.taps[i]);
        }
        assert_same(&format!("notes in blocks of {block}"), &one.notes, &other.notes);
        // Within one frame or block the nodes speak one after the other.
        let sorted = |result: &Result| {
            let mut ends = result.ends.clone();
            ends.sort();
            ends
        };
        assert_same(&format!("messages in blocks of {block}"), &sorted(&one), &sorted(&other));
    }
}
