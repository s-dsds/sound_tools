//! Looking at what passes: taps and meters.

mod common;

use common::*;
use hum_graph::*;
use plugin_host::{Event, EventKind};
use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
use std::sync::Arc;

const CABLE: TapPoint = TapPoint::Cable(CableKey(0));

fn frames(tap: &mut Tap) -> Vec<[f32; 2]> {
    let mut all = Vec::new();
    // An odd length, so that reading and writing are never in step.
    let mut some = [[0.0; 2]; 37];
    loop {
        match tap.read(&mut some) {
            0 => return all,
            count => all.extend(&some[..count]),
        }
    }
}

fn expected(first: u64, count: usize, gains: [f32; 2]) -> Vec<[f32; 2]> {
    (first..first + count as u64).map(|i| [0, 1].map(|side| number(i, side) * gains[side])).collect()
}

fn rig() -> Rig {
    Rig::of(&layout(&[1], &[(1, MASTER)]), vec![(1, numbers())])
}

#[test]
fn a_tap_on_a_cable_gives_back_exactly_what_passed() {
    let mut song = layout(&[1, 2], &[(1, MASTER), (2, MASTER)]);
    (song.audio[0].gain, song.audio[0].pan) = (0.5, -0.75);
    let devices = || vec![(1, numbers()), (2, constant(1.0))];
    let mut rig = Rig::of(&song, devices());
    let mut tap = rig.remote.tap(CABLE, 1000).unwrap();
    let mut another = rig.remote.tap(CABLE, 1000).unwrap();
    let out = rig.play(700);
    assert_eq!(tap.available(), 700);
    let got = frames(&mut tap);
    assert_eq!(got, expected(0, 700, [0.5, 0.125]), "alone, before it is summed");
    assert_eq!(frames(&mut another), got);
    assert_eq!(out, Rig::of(&song, devices()).play(700), "and nobody hears the difference");
}

#[test]
fn a_tap_on_an_output_comes_after_its_switches_and_at_the_master_after_the_level() {
    let mut rig = rig();
    rig.remote.set_level(0.25);
    let mut node = rig.remote.tap(TapPoint::Output { node: NodeId(1), port: 0 }, 5000).unwrap();
    let mut master = rig.remote.tap(TapPoint::Output { node: NodeId(MASTER), port: 0 }, 5000).unwrap();
    rig.play(300);
    assert_eq!(frames(&mut node), expected(0, 300, [1.0, 1.0]));
    assert_eq!(frames(&mut master), expected(0, 300, [0.25, 0.25]));
    rig.remote.set_muted(NodeId(1), true);
    rig.play(400);
    assert_eq!(frames(&mut node)[RAMP..], [[0.0; 2]; 160]);
}

#[test]
fn a_tap_knows_when_it_began() {
    let mut rig = rig();
    rig.play(123);
    let mut tap = rig.remote.tap(CABLE, 100).unwrap();
    assert_eq!(tap.start(), None);
    rig.play(100);
    assert_eq!((tap.start(), frames(&mut tap)), (Some(123), expected(123, 100, [1.0, 1.0])));
    rig.play(10);
    assert_eq!(tap.start(), Some(123));
}

#[test]
fn time_also_passes_in_a_tap_where_nothing_sounds() {
    let mut rig = rig();
    let port = |node, port| TapPoint::Output { node: NodeId(node), port };
    let silent = [TapPoint::Cable(CableKey(55)), port(55, 0), port(1, 3)];
    let mut silent = silent.map(|point| rig.remote.tap(point, 1000).unwrap());
    let mut later = rig.remote.tap(TapPoint::Cable(CableKey(1)), 1000).unwrap();
    rig.play(300);
    // The cable comes, and goes again.
    rig.apply(&layout(&[1], &[(1, MASTER), (1, MASTER)]));
    rig.play(300);
    rig.apply(&layout(&[1], &[(1, MASTER)]));
    rig.play(300);
    silent.iter_mut().for_each(|tap| assert_eq!(frames(tap), [[0.0; 2]; 900]));
    let got = frames(&mut later);
    assert_eq!(got.len(), 900);
    assert_eq!(got[..300], [[0.0; 2]; 300]);
    assert_eq!(got[300 + RAMP..600], expected(300 + RAMP as u64, 60, [1.0, 1.0]));
    assert_eq!(got[600 + RAMP..], [[0.0; 2]; 60]);
}

#[test]
fn a_full_tap_keeps_what_it_has_and_counts_the_rest() {
    let mut rig = rig();
    let mut tap = rig.remote.tap(CABLE, 256).unwrap();
    rig.play(700);
    assert_eq!((tap.lost(), frames(&mut tap)), (444, expected(0, 256, [1.0, 1.0])));
    rig.play(100);
    assert_eq!((tap.lost(), frames(&mut tap)), (444, expected(700, 100, [1.0, 1.0])));
}

#[test]
fn there_is_room_for_64_taps_and_for_a_new_one_when_one_is_dropped() {
    let mut rig = rig();
    let mut taps: Vec<Tap> = (0..64).map(|_| rig.remote.tap(CABLE, 1000).unwrap()).collect();
    assert!(rig.remote.tap(CABLE, 1000).is_none() && rig.remote.tap_notes(CableKey(7), 9).is_none());
    rig.play(10);
    taps.truncate(1);
    rig.play(10);
    let mut new = rig.remote.tap(CABLE, 1000).unwrap();
    rig.play(10);
    assert_eq!((frames(&mut taps[0]), frames(&mut new)), (expected(0, 30, [1.0, 1.0]), expected(20, 10, [1.0, 1.0])));
}

#[test]
fn a_recorder_in_another_thread_gets_all_of_it() {
    const ALL: usize = 60_000;
    let mut rig = rig();
    let mut tap = rig.remote.tap(CABLE, 4096).unwrap();
    let taken = Arc::new(AtomicUsize::new(0));
    let count = taken.clone();
    let recorder = std::thread::spawn(move || {
        let mut all = Vec::new();
        while all.len() < ALL {
            all.extend(frames(&mut tap));
            count.store(all.len(), SeqCst);
            std::thread::yield_now();
        }
        assert_eq!(tap.lost(), 0);
        all
    });
    for at in (0..ALL).step_by(250) {
        rig.play(250);
        // Never faster than the recorder can be, on however busy a machine.
        while at + 250 - taken.load(SeqCst) > 3500 && !recorder.is_finished() {
            std::thread::yield_now();
        }
    }
    assert_eq!(recorder.join().unwrap(), expected(0, ALL, [1.0, 1.0]));
}

#[test]
fn whoever_has_frames_in_another_thread_also_knows_when_they_began() {
    let mut rig = rig();
    for _ in 0..300 {
        let mut tap = rig.remote.tap(CABLE, 64).unwrap();
        let (began, reader) = (rig.graph.now(), std::sync::mpsc::channel());
        let (ready, waits) = reader;
        let thread = std::thread::spawn(move || {
            ready.send(()).unwrap();
            while tap.available() == 0 {
                std::hint::spin_loop();
            }
            (tap.start(), tap.read(&mut [[0.0; 2]; 1]))
        });
        waits.recv().unwrap();
        rig.play(8);
        assert_eq!(thread.join().unwrap(), (Some(began), 1));
        rig.play(1);
    }
}

#[test]
fn a_tap_on_a_note_cable_shows_what_came_out_of_its_rule() {
    let mut song = layout(&[1, 2], &[]);
    song.notes = vec![NoteCable { rule: NoteRule { transpose: 3, ..NoteRule::default() }, ..NoteCable::new(7, 1, 2) }];
    let mut rig = Rig::of(&song, vec![(1, echo())]);
    let mut tap = rig.remote.tap_notes(CableKey(7), 2).unwrap();
    let mut sound = rig.remote.tap(TapPoint::Cable(CableKey(7)), 1000).unwrap();
    rig.play(256);
    rig.send(1, Event::note_on(9, 60, 1.0));
    rig.play(100);
    rig.remote.set_cable_muted(CableKey(7), true);
    rig.play(100);
    let kinds = [Event::note_on(0, 63, 1.0).kind, Event::note_off(0, 63).kind];
    assert_eq!(tap.read(), Some(PassedNote { time: 265, kind: kinds[0] }));
    assert_eq!(tap.read(), Some(PassedNote { time: 356, kind: kinds[1] }), "ended by the cable itself");
    assert_eq!(tap.read(), None);
    rig.remote.set_cable_muted(CableKey(7), false);
    (0..5).for_each(|i| rig.send(1, Event::midi(i, [0xB0, 1, i as u8])));
    rig.play(100);
    assert_eq!((tap.lost(), tap.read().unwrap().kind), (3, EventKind::Midi { port: 0, data: [0xB0, 1, 0] }));
    assert_eq!(frames(&mut sound), [[0.0; 2]; 556], "there is no sound on it, but time");
}

#[test]
fn meters_show_the_greatest_level_since_they_were_read() {
    let mut song = layout(&[1, 2], &[(1, 2), (2, MASTER)]);
    song.audio[0].gain = 0.5;
    // Loud for a single frame in the first of many blocks.
    let peak = source(|frame, side| if frame == 45 { [-0.75, 0.25][side] } else { 0.125 });
    let mut rig = Rig::of(&song, vec![(1, peak), (2, gain(4.0))]);
    rig.block = 64;
    rig.remote.set_level(0.5);
    rig.play(1000);
    let (one, two, master) = (NodeId(1), NodeId(2), NodeId(MASTER));
    assert_eq!(rig.remote.output_peak(one, 0), Some([0.75, 0.25]));
    assert_eq!(rig.remote.cable_peak(CableKey(0)), Some([0.375, 0.125]));
    assert_eq!(rig.remote.output_peak(two, 0), Some([1.5, 0.5]));
    assert_eq!(rig.remote.output_peak(master, 0), Some([0.75, 0.25]), "after the level");
    assert_eq!(rig.remote.output_peak(one, 0), Some([0.0, 0.0]));
    rig.play(64);
    assert_eq!(rig.remote.output_peak(one, 0), Some([0.125, 0.125]));
    rig.remote.set_muted(two, true);
    rig.play(300);
    assert_eq!(rig.remote.output_peak(two, 0).map(|_| ()), Some(()));
    rig.play(300);
    assert_eq!(rig.remote.output_peak(two, 0), Some([0.0, 0.0]), "muted");
    assert_eq!(rig.remote.cable_peak(CableKey(0)), Some([0.0625, 0.0625]), "but its input is not");
}

#[test]
fn the_load_shows_which_node_takes_the_time() {
    let lazy = act(|block| {
        block.silence();
        let end = std::time::Instant::now() + std::time::Duration::from_micros(500);
        while std::time::Instant::now() < end {}
        plugin_host::Status::Continue
    });
    let mut rig = Rig::of(&layout(&[1, 2], &[]), vec![(1, lazy), (2, constant(1.0))]);
    rig.play(2560);
    let [slow, fast] = [1, 2].map(|node| rig.remote.load(NodeId(node)).unwrap());
    let total = rig.remote.total_load();
    // Half a millisecond of the 5.3 that a block lasts.
    assert!(slow.average >= 0.093 && slow.worst >= slow.average * 0.999, "{slow:?}");
    // Each node counts for itself, and the whole is no less than its parts.
    assert!(fast.average > 0.0 && total.average >= slow.average + fast.average, "{slow:?} {fast:?} {total:?}");
    assert_eq!(rig.remote.load(NodeId(1)), Some(Load::default()), "from one look to the next");
}
