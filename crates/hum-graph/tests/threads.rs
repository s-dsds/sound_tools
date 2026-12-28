//! More threads than one: the same sound, the same messages in the same order, and nobody waits forever.

mod common;

use common::*;
use hum_graph::*;
use plugin_host::{Event, EventKind, NoteAddress, Status};
use std::collections::HashSet;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::{Arc, Mutex};
use std::thread::ThreadId;
use std::time::{Duration, Instant};

/// The threads that called `started`, which only one test passes on.
static STARTED: Mutex<Vec<ThreadId>> = Mutex::new(Vec::new());

fn started() {
    // Time enough to run into a device before this is done, if anybody could.
    std::thread::sleep(Duration::from_millis(20));
    STARTED.lock().unwrap().push(std::thread::current().id());
}

type Threads = Arc<Mutex<HashSet<ThreadId>>>;

/// A voice that depends on everything it ever got: its sound is fed back into itself, bent, and moved by the notes
/// and the input. It sends a parameter with every note, fails every `fails`th block and is slow if asked to.
fn voice(seed: u32, fails: usize, slow: Duration, threads: Threads) -> Box<dyn NodeDevice> {
    let (mut state, mut pitch, mut blocks) = ([0.3f32 + seed as f32 * 0.01, 0.1], 0.0f32, 0usize);
    act(move |block| {
        threads.lock().unwrap().insert(std::thread::current().id());
        if !slow.is_zero() {
            std::thread::sleep(slow);
        }
        blocks += 1;
        for event in block.events {
            if let EventKind::NoteOn { note, velocity } = event.kind {
                pitch = note.key as f32 / 127.0 + velocity as f32;
                block.events_out.push(*event);
                block.events_out.push(Event::param(event.frame, seed, f64::from(pitch)));
            }
        }
        for i in 0..block.frames {
            for side in 0..2 {
                let heard: f32 = block.inputs.iter().map(|port| port[side][i]).sum();
                // Never settles and never grows: a small step in what it hears is soon a large one in what it says.
                state[side] = (3.7 * state[side] * (1.0 - state[side]) + 0.01 * heard + 0.001 * pitch).rem_euclid(1.0);
                block.outputs.iter_mut().for_each(|port| port[side][i] = state[side] - 0.5);
            }
        }
        match fails > 0 && blocks % fails == 0 {
            true => Status::Failed,
            false => Status::Continue,
        }
    })
}

/// Twelve voices side by side, the first of which plays the others by note cables through three of them; four
/// buses, two more behind those, and the master.
fn wide() -> Layout {
    let voices: Vec<u32> = (0..12).collect();
    let mut cables: Vec<(u32, u32)> = voices.iter().map(|voice| (*voice, 20 + voice % 4)).collect();
    cables.extend([(20, 30), (21, 30), (22, 31), (23, 31), (30, MASTER), (31, MASTER), (5, MASTER)]);
    let mut song = layout(&[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 20, 21, 22, 23, 30, 31], &cables);
    let notes = [(0, 20), (0, 21), (20, 30), (21, 31), (1, 22), (22, 31)];
    song.notes = notes.iter().zip(100..).map(|(&(from, to), key)| NoteCable::new(key, from, to)).collect();
    song
}

struct Heard {
    out: [Vec<u32>; 2],
    taps: Vec<Vec<[f32; 2]>>,
    passed: Vec<PassedNote>,
    told: Vec<String>,
    lost: Lost,
    threads: usize,
}

/// Plays the wide song for a while. `slow` nodes take this long for each block; `deaf` leaves the messages unread
/// until the end, so that they do not all fit.
fn play(threads: usize, block: usize, fails: usize, slow: Option<(u32, Duration)>, deaf: bool) -> Heard {
    let mut rig = Rig::with(Settings { threads, sleep: false, ..Settings::new(RATE, 128) });
    rig.block = block;
    rig.apply(&wide());
    let seen = Threads::default();
    for node in (0..12).chain(20..24).chain(30..32) {
        let slow = slow.filter(|(slow, _)| *slow == node).map_or(Duration::ZERO, |(_, time)| time);
        rig.remote.put(NodeId(node), voice(node, if node % 5 == 3 { fails } else { 0 }, slow, seen.clone()));
    }
    // On cables into four buses of one level, which are summed at the same time, on one behind, and on outputs.
    let cables = [0, 1, 2, 3, 6, 14].map(|key| TapPoint::Cable(CableKey(key)));
    let outputs = [7, 8, 21].map(|node| TapPoint::Output { node: NodeId(node), port: 0 });
    let mut taps = cables.into_iter().chain(outputs).map(|point| rig.remote.tap(point, 1 << 16).unwrap()).collect::<Vec<_>>();
    let mut notes = rig.remote.tap_notes(CableKey(102), 1 << 12).unwrap();
    let mut out: [Vec<u32>; 2] = Default::default();
    let frames = 40 * block;
    for round in 0..frames / block {
        // Much more than the main thread has room for, if it does not listen.
        for voice in if deaf { 0..12 } else { 0..3 } {
            for chord in 0..if deaf { 4 } else { 1 } {
                let note = NoteAddress { port: 0, channel: 0, key: 40 + (round as i16 * 7 + voice + chord) % 30, id: -1 };
                let frame = (round * 13 % block) as u32;
                rig.send(voice as u32 * 2, Event::new(frame, EventKind::NoteOn { note, velocity: 0.5 }));
            }
        }
        if round == 20 {
            // A cable less, a node muted: the levels change while it plays.
            let mut song = wide();
            song.audio.retain(|cable| cable.key != CableKey(13));
            song.nodes[2].muted = true;
            rig.apply(&song);
        }
        let mut sound = [vec![0.0; block], vec![0.0; block]];
        let [left, right] = &mut sound;
        rig.graph.process(block, &plugin_host::Transport::default(), left, right);
        if !deaf {
            rig.listen();
        }
        out.iter_mut().zip(sound).for_each(|(out, sound)| out.extend(sound.iter().map(|sample| sample.to_bits())));
    }
    let lost = rig.remote.lost();
    rig.listen();
    let spell = |message: &Message| match message {
        Message::Event { node, time, kind } => format!("{} at {time}: {kind:?}", node.0),
        Message::Failed { node, time } => format!("{} failed at {time}", node.0),
        Message::NotFinite { node, time } => format!("{} not finite at {time}", node.0),
        Message::Device { .. } => unreachable!("the rig keeps them elsewhere"),
    };
    let taps = taps.iter_mut().map(|tap| {
        let mut all = vec![[0.0; 2]; frames];
        assert_eq!((tap.read(&mut all), tap.lost()), (frames, 0));
        all
    });
    let threads = seen.lock().unwrap().len();
    Heard {
        out,
        taps: taps.collect(),
        passed: std::iter::from_fn(|| notes.read()).collect(),
        told: rig.messages.iter().map(spell).collect(),
        lost,
        threads,
    }
}

fn assert_same(one: &Heard, other: &Heard, what: &str) {
    assert!(one.out == other.out, "{what}: the sound");
    assert!(one.taps == other.taps, "{what}: the taps");
    assert!(one.passed == other.passed, "{what}: the notes on the cable");
    assert_eq!(one.told, other.told, "{what}: the messages");
    assert_eq!(one.lost, other.lost, "{what}: what was lost");
}

#[test]
fn a_wide_song_is_the_same_to_the_last_bit_with_any_number_of_threads() {
    let mut shared = 0;
    for block in [128, 100, 700] {
        let one = play(1, block, 7, None, false);
        assert_eq!(one.threads, 1);
        assert!(one.out[0].iter().any(|bits| *bits != 0) && !one.passed.is_empty() && one.told.len() > 100);
        assert!(one.told.iter().any(|told| told.contains("failed")));
        assert!(one.taps.iter().all(|tap| tap.iter().any(|frame| frame[0] != 0.0)));
        for threads in [2, 3, 8] {
            let other = play(threads, block, 7, None, false);
            assert_same(&one, &other, &format!("{threads} threads, blocks of {block}"));
            assert!(other.threads <= threads, "{} threads ran devices", other.threads);
            shared += usize::from(other.threads > 1);
        }
    }
    // Voices this small are often done before a worker has woken up; that they do come is seen where one is slow.
    println!("workers took part in {shared} of 9 runs");
}

#[test]
fn messages_that_find_no_room_are_the_same_ones_with_any_number_of_threads() {
    let one = play(1, 128, 3, None, true);
    assert!(one.lost.messages > 0, "{:?}", one.lost);
    for threads in [2, 4, 8] {
        assert_same(&one, &play(threads, 128, 3, None, true), &format!("{threads} threads"));
    }
}

#[test]
fn the_workers_take_part_and_a_slow_one_holds_nothing_up_for_longer_than_its_own_node_takes() {
    let one = play(1, 128, 7, None, false);
    let started = Instant::now();
    // Whoever takes node 6 sleeps in it, and so does whoever takes a bus behind it: sometimes a worker, sometimes
    // the audio thread, which then has to be waited for by nobody and waits for nobody but those in a node.
    let slow = play(4, 128, 7, Some((6, Duration::from_millis(2))), false);
    assert_same(&one, &slow, "with a slow node");
    assert!(slow.threads > 1);
    // 40 blocks, in pieces of 128 frames at most: 40 sleeps. A hang would run into the limit of the test run.
    assert!(started.elapsed() < Duration::from_secs(20), "{:?}", started.elapsed());
}

#[test]
fn workers_that_came_too_late_for_many_levels_still_come_when_there_is_work() {
    let mut rig = Rig::with(Settings { threads: 2, ..Settings::new(RATE, 128) });
    rig.apply(&layout(&[0, 1], &[(0, MASTER), (1, MASTER)]));
    let (seen, slow) = (Threads::default(), Arc::new(AtomicBool::new(false)));
    for node in 0..2 {
        let (seen, slow) = (seen.clone(), slow.clone());
        let device = act(move |block| {
            block.outputs[0].iter_mut().for_each(|channel| channel[..block.frames].fill(0.1));
            if slow.load(SeqCst) {
                seen.lock().unwrap().insert(std::thread::current().id());
                std::thread::sleep(Duration::from_millis(5));
            }
            Status::Continue
        });
        rig.remote.put(NodeId(node), device);
    }
    // The audio thread is done with such a level before the worker, which sleeps between the blocks, is up.
    for _ in 0..200 {
        rig.play(128);
        std::thread::sleep(Duration::from_millis(1));
    }
    slow.store(true, SeqCst);
    rig.play(128 * 10);
    assert_eq!(seen.lock().unwrap().len(), 2, "threads that ran devices");
}

#[test]
fn every_worker_calls_the_start_hook_once_before_it_runs_a_device_and_the_audio_thread_never_does() {
    let mut rig = Rig::new();
    (rig.remote, rig.graph) = graph_with(Settings { threads: 3, ..Settings::new(RATE, 128) }, Some(started));
    rig.apply(&layout(&[0, 1, 2, 3], &[0, 1, 2, 3].map(|node| (node, MASTER))));
    let me = std::thread::current().id();
    let (seen, early) = (Threads::default(), Threads::default());
    for node in 0..4 {
        let (seen, early) = (seen.clone(), early.clone());
        let device = act(move |block| {
            block.silence();
            let this = std::thread::current().id();
            if this != me && !STARTED.lock().unwrap().contains(&this) {
                early.lock().unwrap().insert(this);
            }
            seen.lock().unwrap().insert(this);
            std::thread::sleep(Duration::from_millis(1));
            Status::Continue
        });
        rig.remote.put(NodeId(node), device);
    }
    let since = Instant::now();
    while seen.lock().unwrap().len() < 3 {
        assert!(since.elapsed() < Duration::from_secs(20), "the workers do not come");
        rig.play(128);
    }
    assert!(early.lock().unwrap().is_empty(), "ran a device before the hook");
    let mut all = seen.lock().unwrap().clone();
    assert!(all.remove(&me));
    let started = STARTED.lock().unwrap();
    assert_eq!((started.len(), started.iter().copied().collect::<HashSet<_>>()), (2, all));
}

#[test]
fn a_node_that_is_alone_in_its_level_or_beside_nodes_that_sleep_or_have_no_device_wakes_nobody() {
    // A chain, in which every level has one node; three side by side behind it, of which one has a device; and
    // beside the first of the chain two that fall asleep.
    let seen = Threads::default();
    let mut rig = Rig::with(Settings { threads: 4, ..Settings::new(RATE, 128) });
    let cables = [(0, 1), (1, 2), (2, 3), (2, 4), (2, 5), (3, MASTER), (4, MASTER), (5, MASTER), (6, MASTER), (7, MASTER)];
    rig.apply(&layout(&[0, 1, 2, 3, 4, 5, 6, 7], &cables));
    for node in [0, 1, 2, 4] {
        rig.remote.put(NodeId(node), voice(node, 0, Duration::ZERO, seen.clone()));
    }
    for node in [6, 7] {
        let seen = seen.clone();
        let sleeper = act(move |block| {
            seen.lock().unwrap().insert(std::thread::current().id());
            block.silence();
            Status::Sleep
        });
        rig.remote.put(NodeId(node), sleeper);
    }
    // Until they sleep, the first level has three devices at work.
    rig.play(128 * 40);
    seen.lock().unwrap().clear();
    let [left, _] = rig.play(128 * 200);
    assert!(left.iter().any(|sample| *sample != 0.0));
    assert_eq!(*seen.lock().unwrap(), HashSet::from([std::thread::current().id()]));
}

#[test]
fn a_device_that_panics_on_any_thread_brings_the_block_down_and_the_graph_can_still_be_taken_apart() {
    let mut rig = Rig::with(Settings { threads: 3, ..Settings::new(RATE, 128) });
    rig.apply(&layout(&[0, 1, 2, 3], &[(0, MASTER), (1, MASTER), (2, MASTER), (3, MASTER)]));
    let me = std::thread::current().id();
    let elsewhere = Arc::new(Mutex::new(0));
    for node in 0..4 {
        let elsewhere = elsewhere.clone();
        let mut blocks = 0;
        rig.remote.put(
            NodeId(node),
            act(move |block| {
                block.silence();
                blocks += 1;
                if std::thread::current().id() != me {
                    *elsewhere.lock().unwrap() += 1;
                    assert!(blocks < 3, "this device gives up");
                }
                // Long enough for the workers to come.
                std::thread::sleep(Duration::from_micros(300));
                Status::Continue
            }),
        );
    }
    let mut fell = 0;
    for _ in 0..200 {
        let (song, mut left, mut right) = (plugin_host::Transport::default(), [0.0; 128], [0.0; 128]);
        let block = AssertUnwindSafe(|| rig.graph.process(128, &song, &mut left, &mut right));
        fell += usize::from(catch_unwind(block).is_err());
    }
    assert!(fell > 0 && *elsewhere.lock().unwrap() > 0, "{fell}");
    assert_eq!(rig.graph.dismantle().len(), 4);
}
