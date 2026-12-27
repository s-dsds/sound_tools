//! Devices that may sleep are left out, and nobody hears it.

mod common;

use common::*;
use hum_graph::*;
use plugin_host::{Block, Device, Event, EventKind, Status, Transport};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst};
use std::sync::Arc;

/// Longer than the graph waits before it leaves a device out.
const LONG: usize = 4096;

/// A note sets off a sound that falls to nothing in 700 frames, and so does every sound that comes in.
struct Pluck {
    left: usize,
    status: Status,
    calls: Arc<AtomicUsize>,
    wants: Arc<AtomicBool>,
}

impl Device for Pluck {
    fn process(&mut self, block: &mut Block) -> Status {
        self.calls.fetch_add(1, SeqCst);
        for i in 0..block.frames {
            let strikes = |event: &Event| event.frame as usize == i && matches!(event.kind, EventKind::NoteOn { .. });
            if block.events.iter().any(strikes) || block.inputs[0][0][i] != 0.0 {
                self.left = 700;
            }
            block.outputs[0].iter_mut().for_each(|channel| channel[i] = self.left as f32 / 700.0);
            self.left = self.left.saturating_sub(1);
        }
        if self.left > 0 {
            Status::Continue
        } else {
            self.status
        }
    }

    fn reset(&mut self) {}

    fn wants_process(&self) -> bool {
        self.wants.load(SeqCst)
    }
}

impl NodeDevice for Pluck {}

struct Bed {
    rig: Rig,
    calls: [Arc<AtomicUsize>; 2],
    wants: Arc<AtomicBool>,
}

/// One pluck that sounds into another one.
fn bed(status: Status, sleep: bool) -> Bed {
    let mut rig = Rig::with(Settings { sleep, ..Settings::new(RATE, 256) });
    rig.apply(&layout(&[1, 2], &[(1, 2), (2, MASTER)]));
    let calls: [Arc<AtomicUsize>; 2] = Default::default();
    let wants = Arc::new(AtomicBool::new(false));
    for (node, calls) in [1, 2].into_iter().zip(&calls) {
        rig.remote.put(NodeId(node), Box::new(Pluck { left: 0, status, calls: calls.clone(), wants: wants.clone() }));
    }
    Bed { rig, calls, wants }
}

impl Bed {
    /// How often both devices were called in the next frames.
    fn calls(&mut self, frames: usize) -> [usize; 2] {
        self.calls.iter().for_each(|calls| calls.store(0, SeqCst));
        self.rig.play(frames);
        [0, 1].map(|i| self.calls[i].load(SeqCst))
    }
}

#[test]
fn a_device_that_may_sleep_is_left_out_until_something_comes_in() {
    let mut bed = bed(Status::Sleep, true);
    bed.rig.play(LONG);
    assert_eq!(bed.calls(1024), [0, 0]);
    bed.rig.send(1, Event::note_on(5, 60, 1.0));
    assert_eq!(bed.calls(256), [1, 1], "an event wakes the first one, and its sound the second one");
    // The first one sounds for 700 frames, the second one for 700 more.
    bed.rig.play(2 * LONG);
    assert_eq!(bed.calls(1024), [0, 0]);
    bed.wants.store(true, SeqCst);
    assert_eq!(bed.calls(1024), [4, 4], "they ask for it");
    bed.wants.store(false, SeqCst);
    assert_eq!(bed.calls(1024), [0, 0]);
}

#[test]
fn the_wait_before_a_device_is_left_out_begins_with_the_last_thing_that_came_in() {
    let mut bed = bed(Status::Sleep, true);
    // Silent all the time, but it gets something in every block.
    for _ in 0..40 {
        bed.rig.send(1, Event::param(0, 1, 0.5));
        bed.rig.play(256);
    }
    assert_eq!(bed.calls(2048), [8, 0], "still played, unlike the other one, which got nothing");
    assert_eq!(bed.calls(1024), [0, 0]);
}

#[test]
fn a_device_that_does_not_say_it_may_sleep_is_never_left_out() {
    for status in [Status::Continue, Status::ContinueIfNotQuiet, Status::Tail] {
        let mut bed = bed(status, true);
        bed.rig.play(2 * LONG);
        assert_eq!(bed.calls(1024), [4, 4], "{status:?}");
    }
    let mut bed = bed(Status::Sleep, false);
    bed.rig.play(2 * LONG);
    assert_eq!(bed.calls(1024), [4, 4], "or if the graph is not to do it");
}

#[test]
fn a_device_that_says_sleep_but_sounds_is_not_left_out() {
    let hum = act(|block| {
        block.outputs[0].iter_mut().for_each(|channel| channel.fill(0.5));
        Status::Sleep
    });
    let mut rig = Rig::of(&layout(&[1], &[(1, MASTER)]), vec![(1, hum)]);
    assert_eq!(rig.play(3 * LONG)[0], [0.5; 3 * LONG]);
}

#[test]
fn a_song_that_starts_or_jumps_wakes_everyone_and_one_that_goes_on_does_not() {
    let mut bed = bed(Status::Sleep, true);
    bed.rig.play(LONG);
    let (mut left, mut right) = ([0.0; 100], [0.0; 100]);
    let mut calls = |bed: &mut Bed, song: Transport| {
        bed.calls[0].store(0, SeqCst);
        bed.rig.graph.process(100, &song, &mut left, &mut right);
        bed.calls[0].load(SeqCst)
    };
    let start = Transport::default().playing();
    let later = |frames| start.after(frames, RATE);
    assert_eq!(calls(&mut bed, start), 1, "starts");
    bed.rig.graph.process(0, &start, &mut [], &mut []);
    // Rests again after a while.
    let went = (1..60).map(|i| calls(&mut bed, later(100 * i))).collect::<Vec<_>>();
    assert_eq!(went[40..], [0; 19]);
    assert_eq!(calls(&mut bed, later(100_000)), 1, "jumps");
    let there = later(100_100);
    let went = (0..60).map(|i| calls(&mut bed, there.after(100 * i, RATE))).collect::<Vec<_>>();
    assert_eq!(went[40..], [0; 20]);
    let faster = Transport { tempo: 121.0, ..there.after(6000, RATE) };
    assert_eq!(calls(&mut bed, faster), 1, "another tempo");
}

#[test]
fn leaving_devices_out_changes_nothing_one_can_hear() {
    let song = |sleep: bool, block: usize| {
        let mut bed = bed(Status::Sleep, sleep);
        bed.rig.block = block;
        let mut out = Vec::new();
        // Pauses of all lengths, from none to longer than it takes to fall asleep.
        for i in 0..40u32 {
            let node = 1 + i % 2;
            bed.rig.send(node, Event::note_on(i * 7 % 64, 60, 1.0));
            out.extend(bed.rig.play(((i * i * 31) as usize % 7000 / 64 + 1) * 64).concat());
        }
        out
    };
    let awake = song(false, 64);
    assert!(awake.iter().any(|sample| *sample != 0.0));
    assert!(awake == song(true, 64));
}
