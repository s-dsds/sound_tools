//! Note cables: which events pass, how they are changed, and that every note that began also ends.

mod common;

use common::*;
use hum_graph::*;
use plugin_host::{Event, EventKind, Expression, NoteAddress, Status};

const FROM: u32 = 1;
const TO: u32 = 2;

fn wired(rule: NoteRule) -> Layout {
    let mut song = layout(&[TO, FROM], &[]);
    song.notes = vec![NoteCable { rule, ..NoteCable::new(7, FROM, TO) }];
    song
}

/// A node that passes its events on, a cable with this rule, and somebody who writes down what arrives.
fn rig(rule: NoteRule) -> (Rig, Seen) {
    let (device, seen) = witness();
    (Rig::of(&wired(rule), vec![(FROM, echo()), (TO, device)]), seen)
}

fn note(channel: i16, key: i16, id: i32) -> NoteAddress {
    NoteAddress { port: 0, channel, key, id }
}

fn on(note: NoteAddress, velocity: f64) -> EventKind {
    EventKind::NoteOn { note, velocity }
}

fn off(note: NoteAddress) -> EventKind {
    EventKind::NoteOff { note, velocity: 0.0 }
}

/// Sends these in one block each and returns what arrives for each.
fn passed(rig: &mut Rig, seen: &Seen, events: &[EventKind]) -> Vec<Vec<EventKind>> {
    let mut all = Vec::new();
    for kind in events {
        rig.send(FROM, Event::new(3, *kind));
        rig.play(64);
        all.push(seen.lock().unwrap().drain(..).map(|(_, kind)| kind).collect());
    }
    all
}

#[test]
fn a_note_arrives_in_the_same_block_at_the_same_frame() {
    let (mut rig, seen) = rig(NoteRule::default());
    rig.play(100);
    let event = Event { live: true, ..Event::note_on(37, 60, 0.7) };
    rig.send(FROM, event);
    rig.send(FROM, Event::note_off(41, 60));
    // Its own events are in between.
    rig.send(TO, Event::note_on(39, 1, 0.5));
    rig.play(100);
    let times: Vec<u64> = seen.lock().unwrap().iter().map(|(time, _)| *time).collect();
    assert_eq!(times, [137, 139, 141]);
    assert_eq!(seen.lock().unwrap()[0].1, event.kind);
}

#[test]
fn only_keys_of_the_range_pass_and_the_range_is_that_before_the_transposition() {
    let (mut rig, seen) = rig(NoteRule { key_low: 40, key_high: 50, transpose: -12, ..NoteRule::default() });
    let keys = [39, 40, 50, 51];
    let got = passed(&mut rig, &seen, &keys.map(|key| on(note(0, key, 5), 1.0)));
    assert_eq!(got, [vec![], vec![on(note(0, 28, 5), 1.0)], vec![on(note(0, 38, 5), 1.0)], vec![]]);
}

#[test]
fn a_note_that_leaves_the_keyboard_does_not_pass() {
    let (mut rig, seen) = rig(NoteRule { transpose: 12, ..NoteRule::default() });
    let got = passed(&mut rig, &seen, &[on(note(0, 115, 1), 1.0), on(note(0, 116, 2), 1.0), off(note(0, 116, 2))]);
    assert_eq!(got, [vec![on(note(0, 127, 1), 1.0)], vec![], vec![]]);
}

#[test]
fn the_velocity_follows_its_curve_and_a_note_brought_to_nothing_stays_out() {
    // Not in order, as somebody may have drawn it.
    let curve = vec![(1.0, 0.5), (0.25, 0.0), (0.75, 1.0)];
    let (mut rig, seen) = rig(NoteRule { velocity: curve, ..NoteRule::default() });
    let velocities = [0.1, 0.25, 0.5, 0.75, 1.0].map(|velocity| on(note(0, 60, -1), velocity));
    let mut got = Vec::new();
    for kinds in passed(&mut rig, &seen, &velocities) {
        got.push(kinds.iter().find_map(|kind| match kind {
            EventKind::NoteOn { velocity, .. } => Some(*velocity),
            _ => None,
        }));
    }
    assert_eq!(got, [None, None, Some(0.5), Some(1.0), Some(0.5)]);
}

#[test]
fn a_point_of_the_curve_that_is_no_number_is_left_out_and_no_note_is_louder_than_1() {
    let curve = vec![(0.0, 3.0), (0.5, f32::NAN), (1.0, 3.0), (f32::NAN, 0.0)];
    let (mut rig, seen) = rig(NoteRule { velocity: curve, ..NoteRule::default() });
    assert_eq!(passed(&mut rig, &seen, &[on(note(0, 60, 1), 0.5)]), [vec![on(note(0, 60, 1), 1.0)]]);
}

#[test]
fn a_note_played_again_is_not_ended_first_and_one_without_an_id_is_known_by_its_key() {
    let (mut rig, seen) = rig(NoteRule::default());
    let again = on(note(0, 60, -1), 1.0);
    // The end names an id that the beginning did not have.
    let sent = [again, again, off(note(0, 61, 5)), off(note(0, 60, 5)), off(note(0, 60, 5))];
    assert_eq!(passed(&mut rig, &seen, &sent), [vec![again], vec![again], vec![], vec![off(note(0, 60, -1))], vec![]]);
}

#[test]
fn only_the_channel_of_the_rule_passes() {
    let (mut rig, seen) = rig(NoteRule { channel: Some(2), ..NoteRule::default() });
    let wheel = |channel: u8| EventKind::Midi { port: 0, data: [0xE0 | channel, 1, 2] };
    let sent = [on(note(1, 60, 1), 1.0), on(note(2, 60, 2), 1.0), wheel(1), wheel(2), off(NoteAddress::ALL)];
    let end = off(note(2, 60, 2));
    assert_eq!(passed(&mut rig, &seen, &sent), [vec![], vec![sent[1]], vec![], vec![sent[3]], vec![end]]);
}

#[test]
fn only_the_port_of_the_cable_passes_and_the_target_gets_its_own() {
    let mut song = wired(NoteRule::default());
    (song.notes[0].from_port, song.notes[0].to_port) = (1, 3);
    let (device, seen) = witness();
    let mut rig = Rig::of(&song, vec![(FROM, echo()), (TO, device)]);
    let port = |port: i16| NoteAddress { port, ..note(0, 60, 1) };
    let midi = |port: u16| EventKind::Midi { port, data: [0xB0, 1, 2] };
    let got = passed(&mut rig, &seen, &[on(port(0), 1.0), on(port(1), 1.0), midi(0), midi(1)]);
    assert_eq!(got, [vec![], vec![on(port(3), 1.0)], vec![], vec![midi(3)]]);
}

#[test]
fn what_is_for_the_main_thread_or_for_everyone_does_not_go_through_a_cable() {
    let (mut rig, seen) = rig(NoteRule::default());
    let kinds = [
        EventKind::ParamValue { id: 1, value: 1.0 },
        EventKind::ParamGestureBegin { id: 1 },
        EventKind::NoteEnd { note: note(0, 60, 1) },
        EventKind::Transport(plugin_host::Transport::default()),
    ];
    assert!(passed(&mut rig, &seen, &kinds).iter().all(Vec::is_empty));
}

#[test]
fn notes_of_midi_messages_go_on_as_notes_under_the_same_rule() {
    let (mut rig, seen) = rig(NoteRule { transpose: 1, key_high: 60, ..NoteRule::default() });
    let midi = |a, b, c| EventKind::Midi { port: 0, data: [a, b, c] };
    let first = [midi(0x93, 60, 127), midi(0xA3, 60, 127), midi(0x93, 60, 0)];
    let then = [midi(0x93, 61, 127), midi(0x93, 50, 127), midi(0x83, 50, 127)];
    let pressure = EventKind::NoteExpression { note: note(3, 61, -1), expression: Expression::Pressure, value: 1.0 };
    let expected = [
        vec![on(note(3, 61, -1), 1.0)],
        vec![pressure],
        vec![off(note(3, 61, -1))],
        vec![],
        vec![on(note(3, 51, -1), 1.0)],
        vec![EventKind::NoteOff { note: note(3, 51, -1), velocity: 1.0 }],
    ];
    assert_eq!(passed(&mut rig, &seen, &[first, then].concat()), expected);
}

#[test]
fn expressions_and_chokes_find_their_note_also_when_it_was_released() {
    let (mut rig, seen) = rig(NoteRule { transpose: 5, ..NoteRule::default() });
    let tune = |note| EventKind::NoteExpression { note, expression: Expression::Tuning, value: 0.5 };
    let choke = |note| EventKind::NoteChoke { note };
    // By its id alone, as the song does it.
    let by_id = NoteAddress { id: 8, ..NoteAddress::ALL };
    let sent = [
        on(note(0, 60, 8), 1.0),
        on(note(0, 64, 9), 1.0),
        tune(by_id),
        tune(NoteAddress::ALL),
        off(by_id),
        tune(note(0, 60, 8)),
        choke(note(0, 60, 8)),
        choke(NoteAddress::ALL),
        tune(NoteAddress::ALL),
    ];
    let (first, second) = (note(0, 65, 8), note(0, 69, 9));
    let expected = [
        vec![on(first, 1.0)],
        vec![on(second, 1.0)],
        vec![tune(first)],
        vec![tune(first), tune(second)],
        vec![off(first)],
        vec![tune(first)],
        vec![choke(first)],
        vec![choke(second)],
        // Nothing is left that this cable began.
        vec![],
    ];
    assert_eq!(passed(&mut rig, &seen, &sent), expected);
}

#[test]
fn a_note_ends_the_way_it_began_after_the_rule_has_changed() {
    let (mut rig, seen) = rig(NoteRule { transpose: 7, ..NoteRule::default() });
    passed(&mut rig, &seen, &[on(note(0, 60, 1), 1.0), on(note(0, 62, -1), 1.0)]);
    rig.apply(&wired(NoteRule { transpose: -7, key_low: 61, ..NoteRule::default() }));
    let got = passed(&mut rig, &seen, &[off(note(0, 60, 1)), on(note(0, 62, -1), 1.0), off(note(0, 62, -1))]);
    let again = vec![off(note(0, 69, -1)), on(note(0, 55, -1), 1.0)];
    assert_eq!(got, [vec![off(note(0, 67, 1))], again, vec![off(note(0, 55, -1))]]);
}

/// Has a note sounding, does something, and returns what arrives by itself and then for a new note and its end.
fn after(change: impl Fn(&mut Rig)) -> [Vec<EventKind>; 3] {
    let (mut rig, seen) = rig(NoteRule { transpose: 2, ..NoteRule::default() });
    passed(&mut rig, &seen, &[on(note(0, 60, 1), 1.0)]);
    change(&mut rig);
    rig.play(600);
    let by_itself = seen.lock().unwrap().drain(..).map(|(_, kind)| kind).collect();
    let mut then = passed(&mut rig, &seen, &[on(note(0, 61, 2), 1.0), off(NoteAddress::ALL)]).into_iter();
    [by_itself, then.next().unwrap(), then.next().unwrap()]
}

#[test]
fn a_note_ends_when_its_way_is_cut_off() {
    let end = vec![off(note(0, 62, 1))];
    let next = [vec![on(note(0, 63, 2), 1.0)], vec![off(note(0, 63, 2))]];
    assert_eq!(after(|_| ())[1..], [next[0].clone(), vec![end[0], next[1][0]]], "nothing is done");

    let cut = [end.clone(), vec![], vec![]];
    assert_eq!(after(|rig| rig.remote.set_cable_muted(CableKey(7), true)), cut, "the cable is muted");
    assert_eq!(after(|rig| rig.remote.set_muted(NodeId(FROM), true)), cut, "its source is muted");
    assert_eq!(after(|rig| rig.remote.take(NodeId(FROM))), cut, "its source loses the device");
    assert_eq!(after(|rig| rig.apply(&layout(&[TO, FROM], &[]))), cut, "the cable is taken out");
    assert_eq!(after(|rig| rig.apply(&layout(&[TO], &[]))), cut, "the source is taken out");
    let failed = after(|rig| rig.remote.put(NodeId(FROM), act(|_| Status::Failed)));
    assert_eq!(failed, cut, "the source fails");

    let whole = [end, next[0].clone(), next[1].clone()];
    assert_eq!(after(|rig| rig.remote.put(NodeId(FROM), echo())), whole, "the source gets another device");
    let back = after(|rig| {
        rig.remote.set_cable_muted(CableKey(7), true);
        rig.play(10);
        rig.remote.set_cable_muted(CableKey(7), false);
    });
    assert_eq!(back, whole, "the cable is muted and opened again");
}

#[test]
fn the_notes_of_a_device_end_when_it_fails() {
    let fails = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let failing = fails.clone();
    let device = act(move |block| {
        block.events.iter().for_each(|event| assert!(block.events_out.push(*event)));
        if failing.load(std::sync::atomic::Ordering::SeqCst) {
            Status::Failed
        } else {
            Status::Continue
        }
    });
    let (listener, seen) = witness();
    let mut rig = Rig::of(&wired(NoteRule::default()), vec![(FROM, device), (TO, listener)]);
    let kind = on(note(0, 60, 1), 1.0);
    assert_eq!(passed(&mut rig, &seen, &[kind]), [vec![kind]]);
    fails.store(true, std::sync::atomic::Ordering::SeqCst);
    rig.play(64);
    let times: Vec<(u64, EventKind)> = seen.lock().unwrap().drain(..).collect();
    assert_eq!(times, [(64, off(note(0, 60, 1)))], "with the first frame that it does not make");
}

#[test]
fn after_a_reset_no_note_is_ended_twice() {
    let got = after(|rig| rig.graph.reset());
    assert_eq!(got, [vec![], vec![on(note(0, 63, 2), 1.0)], vec![off(note(0, 63, 2))]]);
}

#[test]
fn with_too_many_notes_on_a_cable_the_oldest_one_ends() {
    let (mut rig, seen) = rig(NoteRule::default());
    let many: Vec<EventKind> = (0..129).map(|id| on(note(0, 60, id), 1.0)).collect();
    let got = passed(&mut rig, &seen, &many);
    assert_eq!(got[127], [many[127]]);
    assert_eq!(got[128], [off(note(0, 60, 0)), many[128]]);
}

#[test]
fn an_ended_note_makes_way_for_a_new_one_at_the_same_frame() {
    let (mut rig, seen) = rig(NoteRule::default());
    let same = on(note(0, 60, -1), 1.0);
    passed(&mut rig, &seen, &[same]);
    rig.remote.set_cable_muted(CableKey(7), true);
    // The target gets the same key from somewhere else, exactly when the cable ends its own.
    rig.send(TO, Event::new(0, same));
    rig.play(64);
    let got: Vec<EventKind> = seen.lock().unwrap().iter().map(|(_, kind)| *kind).collect();
    assert_eq!(got, [off(note(0, 60, -1)), same]);
}

#[test]
fn the_meter_of_a_note_cable_shows_the_greatest_velocity() {
    let (mut rig, seen) = rig(NoteRule { key_high: 60, ..NoteRule::default() });
    passed(&mut rig, &seen, &[on(note(0, 60, 1), 0.5), on(note(0, 60, 2), 0.25), on(note(0, 61, 3), 1.0)]);
    assert_eq!(rig.remote.cable_peak(CableKey(7)), Some([0.5, 0.5]));
    assert_eq!(rig.remote.cable_peak(CableKey(7)), Some([0.0, 0.0]));
}
