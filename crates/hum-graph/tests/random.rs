//! Songs that change in all kinds of ways while they play, as nobody would think of writing them down.

mod common;

use common::*;
use hum_graph::*;
use plugin_host::{Block, Device, Event, EventKind, NoteAddress, Status, Transport};
use std::collections::HashSet;
use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
use std::sync::{Arc, Mutex};
use std::thread::ThreadId;

/// Always the same numbers for the same seed.
struct Dice(u64);

impl Dice {
    /// 0 up to, not including, `sides`.
    fn roll(&mut self, sides: u32) -> u32 {
        // Two multiplications and shifts mix the bits of a counter.
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mixed = (self.0 ^ (self.0 >> 31)).wrapping_mul(0xD6E8_FEB8_6659_FD93);
        ((mixed ^ (mixed >> 32)) % u64::from(sides)) as u32
    }

    fn one_in(&mut self, sides: u32) -> bool {
        self.roll(sides) == 0
    }
}

const NODES: u32 = 7;

/// Some of the nodes, with cables from lower to higher numbers. The key of a cable now and then goes to another pair
/// of nodes than the last time.
fn some_layout(dice: &mut Dice, cables: u32) -> Layout {
    let nodes: Vec<u32> = (0..NODES).filter(|_| !dice.one_in(6)).collect();
    let mut song = layout(&nodes, &[]);
    if nodes.is_empty() {
        return song;
    }
    for node in &mut song.nodes {
        node.audio_out = 1 + u16::from(dice.one_in(4));
        node.muted = dice.one_in(9);
        node.bypassed = dice.one_in(9);
    }
    let count = nodes.len() as u32;
    let ends = |dice: &mut Dice| {
        let from = dice.roll(count);
        let to = from + 1 + dice.roll(count - from);
        (nodes[from as usize], nodes.get(to as usize).copied().unwrap_or(MASTER))
    };
    for key in (0..cables).filter(|_| !dice.one_in(3)).collect::<Vec<_>>() {
        let (from, to) = ends(dice);
        let gain = 0.75 + 0.25 * dice.roll(2) as f32;
        song.audio.push(AudioCable { gain, muted: dice.one_in(9), ..AudioCable::new(key, from, to) });
    }
    for key in (100..100 + cables).filter(|_| !dice.one_in(3)).collect::<Vec<_>>() {
        let (from, to) = ends(dice);
        let rule = NoteRule { transpose: dice.roll(3) as i8, key_low: 30 + dice.roll(10) as u8, ..NoteRule::default() };
        song.notes.push(NoteCable { rule, muted: dice.one_in(9), ..NoteCable::new(key, from, to) });
    }
    if dice.one_in(6) {
        song.master = NodeId(nodes[nodes.len() - 1]);
    }
    song
}

/// All nodes and no cables, and a new device in each node.
fn fill(remote: &mut Remote, dice: &mut Dice, mut device: impl FnMut(&mut Dice, NodeId) -> Box<dyn NodeDevice>) {
    remote.apply(Plan::new(&layout(&(0..NODES).collect::<Vec<_>>(), &[])).unwrap());
    (0..NODES).for_each(|node| remote.put(NodeId(node), device(dice, NodeId(node))));
}

/// Changes a few things.
fn change(remote: &mut Remote, dice: &mut Dice, cables: u32, mut device: impl FnMut(&mut Dice, NodeId) -> Box<dyn NodeDevice>) {
    for _ in 0..1 + dice.roll(5) {
        let node = NodeId(dice.roll(NODES + 1));
        let cable = CableKey(dice.roll(cables) + 100 * dice.roll(2));
        let on = dice.one_in(2);
        match dice.roll(9) {
            0 | 1 => remote.apply(Plan::new(&some_layout(dice, cables)).unwrap()),
            2 | 3 => remote.put(node, device(dice, node)),
            4 => remote.take(node),
            5 => remote.set_gain(cable, 0.75 + 0.25 * f32::from(u8::from(on))),
            6 => remote.set_cable_muted(cable, on),
            7 => remote.set_muted(node, on),
            _ => remote.set_bypassed(node, on),
        }
    }
}

/// Notes go through and are written down. It sounds as long as notes are held, and what comes in sounds later.
struct Player {
    name: usize,
    held: HashSet<(i16, i32)>,
    memory: Vec<f32>,
    at: usize,
    /// Frames until the memory holds nothing but silence.
    rings: usize,
    log: Arc<Mutex<Vec<(u64, usize, EventKind)>>>,
    /// The threads that any player ran on.
    threads: Arc<Mutex<HashSet<ThreadId>>>,
}

impl Device for Player {
    fn process(&mut self, block: &mut Block) -> Status {
        self.threads.lock().unwrap().insert(std::thread::current().id());
        let mut next = block.events.iter().peekable();
        for i in 0..block.frames {
            while let Some(event) = next.next_if(|event| event.frame as usize <= i) {
                match event.kind {
                    EventKind::NoteOn { note, .. } => drop(self.held.insert((note.key, note.id))),
                    EventKind::NoteOff { note, .. } => {
                        self.held.remove(&(note.key, note.id));
                        // For the main thread.
                        block.events_out.push(Event::new(event.frame, EventKind::NoteEnd { note }));
                    }
                    _ => {}
                }
                self.log.lock().unwrap().push((block.steady_time + i as u64, self.name, event.kind));
                block.events_out.push(*event);
            }
            let arrived = block.inputs[0][0][i] + self.held.len() as f32 * 0.1;
            let sound = std::mem::replace(&mut self.memory[self.at], arrived);
            self.at = (self.at + 1) % self.memory.len();
            self.rings = if arrived != 0.0 { self.memory.len() } else { self.rings.saturating_sub(1) };
            for port in block.outputs.iter_mut() {
                (port[0][i], port[1][i]) = (sound, sound * 0.5);
            }
        }
        if self.rings == 0 && self.held.is_empty() {
            Status::Sleep
        } else {
            Status::Continue
        }
    }

    fn reset(&mut self) {}
}

/// `stop` is called once for each device.
struct Counted(Player, Arc<AtomicUsize>);

impl Device for Counted {
    fn process(&mut self, block: &mut Block) -> Status {
        self.0.process(block)
    }

    fn reset(&mut self) {}
}

impl NodeDevice for Counted {
    fn stop(&mut self) {
        self.1.fetch_add(1, SeqCst);
    }
}

#[derive(PartialEq)]
struct Story {
    out: [Vec<f32>; 2],
    tap: Vec<[f32; 2]>,
    /// What left one node, and what went through one note cable.
    tap_out: Vec<[f32; 2]>,
    passed: Vec<PassedNote>,
    log: Vec<(u64, usize, EventKind)>,
    /// What the audio thread told, but for the devices that came back.
    told: Vec<String>,
    /// How many threads ran devices.
    threads: usize,
}

fn play(seed: u64, block: usize, settings: Settings) -> Story {
    let mut dice = Dice(seed);
    let mut rig = Rig::with(settings);
    rig.block = block;
    let log = Arc::new(Mutex::new(Vec::new()));
    let (stopped, mut made) = (Arc::new(AtomicUsize::new(0)), 0);
    let mut tap = rig.remote.tap(TapPoint::Cable(CableKey(dice.roll(8))), 1 << 18).unwrap();
    let mut tap_out = rig.remote.tap(TapPoint::Output { node: NodeId(seed as u32 % NODES), port: 0 }, 1 << 18).unwrap();
    let mut tap_notes = rig.remote.tap_notes(CableKey(100 + seed as u32 % 8), 1 << 14).unwrap();
    let threads = Arc::new(Mutex::new(HashSet::new()));
    let (mut out, mut held): ([Vec<f32>; 2], Vec<(u32, NoteAddress)>) = Default::default();
    let mut device = |dice: &mut Dice, _| -> Box<dyn NodeDevice> {
        made += 1;
        let memory = vec![0.0; [1, 50, 400][dice.roll(3) as usize]];
        let (log, threads) = (log.clone(), threads.clone());
        let player = Player { name: made, held: HashSet::new(), memory, at: 0, rings: 0, log, threads };
        Box::new(Counted(player, stopped.clone()))
    };
    for section in 0..25 {
        if section % 8 == 0 {
            fill(&mut rig.remote, &mut dice, &mut device);
        }
        change(&mut rig.remote, &mut dice, 8, &mut device);
        let length = [100, 700, 5000][dice.roll(3) as usize] + dice.roll(100) as usize;
        // An event finds nodes that are there or come with the next plan, but not with one behind that.
        rig.graph.process(0, &Transport::default(), &mut [], &mut []);
        let all_come = rig.remote.pending() == 0;
        let mut events = Vec::new();
        for _ in 0..dice.roll(6) {
            let (node, frame) = (dice.roll(NODES), dice.roll(length as u32));
            let note = NoteAddress { port: 0, channel: 0, key: 30 + dice.roll(20) as i16, id: dice.roll(1000) as i32 };
            events.push((frame, node, EventKind::NoteOn { note, velocity: 0.5 }));
            held.push((node, note));
        }
        for _ in 0..dice.roll(6).min(held.len() as u32) {
            let (node, note) = held.swap_remove(dice.roll(held.len() as u32) as usize);
            events.push((length as u32 - 1, node, EventKind::NoteOff { note, velocity: 0.0 }));
        }
        events.sort_by_key(|event| event.0);
        let mut at = 0;
        while at < length {
            let frames = block.min(length - at);
            for (frame, node, kind) in events.iter().filter(|event| (at..at + frames).contains(&(event.0 as usize))) {
                if !all_come {
                    break;
                }
                rig.send(*node, Event::new(frame - at as u32, *kind));
            }
            let new = rig.play(frames);
            out.iter_mut().zip(new).for_each(|(out, new)| out.extend(new));
            at += frames;
        }
    }
    assert_eq!(rig.remote.lost(), Lost::default());
    let back = rig.back.len() + rig.graph.dismantle().len();
    let waiting = std::iter::from_fn(|| rig.remote.receive()).filter(|m| matches!(m, Message::Device { .. })).count();
    assert_eq!((back + waiting, stopped.load(SeqCst)), (made, made), "seed {seed}: every device comes back, stopped once");
    let mut all = vec![[0.0; 2]; out[0].len()];
    assert_eq!(tap.read(&mut all), all.len());
    let mut all_out = vec![[0.0; 2]; out[0].len()];
    assert_eq!(tap_out.read(&mut all_out), all_out.len());
    assert_eq!((tap_out.lost(), tap_notes.lost()), (0, 0));
    let passed = std::iter::from_fn(|| tap_notes.read()).collect();
    let told = rig.messages.iter().map(spell).collect();
    let log = log.lock().unwrap().clone();
    let threads = threads.lock().unwrap().len();
    Story { out, tap: all, tap_out: all_out, passed, log, told, threads }
}

fn spell(message: &Message) -> String {
    match message {
        Message::Device { node, .. } => format!("device of {}", node.0),
        Message::Event { node, time, kind } => format!("{} at {time}: {kind:?}", node.0),
        Message::Failed { node, time } => format!("{} failed at {time}", node.0),
        Message::NotFinite { node, time } => format!("{} not finite at {time}", node.0),
    }
}

/// Nodes speak one after the other within a block, so the order of the log is only that of each device.
fn by_device(log: &[(u64, usize, EventKind)]) -> Vec<(u64, usize, EventKind)> {
    let mut log = log.to_vec();
    log.sort_by_key(|entry| (entry.1, entry.0));
    log
}

#[test]
fn whatever_changes_it_sounds_the_same_in_blocks_of_any_size_and_with_or_without_sleep() {
    let settings = Settings::new(RATE, 1000);
    let awake = Settings { sleep: false, ..settings };
    let (mut loud, mut notes, mut tapped) = (0, 0, 0);
    for seed in 0..25 {
        let one = play(seed, 1000, settings);
        for (block, settings) in [(64, settings), (256, awake), (7000, Settings { max_frames: 33, ..settings })] {
            let other = play(seed, block, settings);
            for side in 0..2 {
                let first = one.out[side].iter().zip(&other.out[side]).position(|(a, b)| a != b);
                assert_eq!(first, None, "seed {seed}: side {side} in blocks of {block}");
            }
            assert!(one.tap == other.tap, "seed {seed}: the tap in blocks of {block}");
            assert!(by_device(&one.log) == by_device(&other.log), "seed {seed}: the notes in blocks of {block}");
        }
        loud += usize::from(one.out[0].iter().any(|sample| *sample != 0.0));
        tapped += usize::from(one.tap.iter().any(|frame| frame[0] != 0.0));
        notes += one.log.len();
    }
    assert!(loud > 20 && tapped > 10 && notes > 1000, "{loud} {tapped} {notes}: enough has happened");
}

#[test]
fn whatever_changes_it_is_the_same_to_the_last_bit_with_one_two_three_and_eight_threads() {
    let settings = Settings::new(RATE, 256);
    let (mut shared, mut tapped, mut passed, mut told) = (0, 0, 0, 0);
    for seed in 100..125 {
        let block = [64, 256, 1000][seed as usize % 3];
        let one = play(seed, block, settings);
        assert_eq!(one.threads, 1);
        for threads in [2, 3, 8] {
            let other = play(seed, block, Settings { threads, ..settings });
            let bits = |sound: &[f32]| sound.iter().map(|sample| sample.to_bits()).collect::<Vec<_>>();
            for side in 0..2 {
                assert!(bits(&one.out[side]) == bits(&other.out[side]), "seed {seed}: side {side} with {threads} threads");
            }
            assert!(one.tap == other.tap, "seed {seed}: the tap on a cable with {threads} threads");
            assert!(one.tap_out == other.tap_out, "seed {seed}: the tap on an output with {threads} threads");
            assert!(one.passed == other.passed, "seed {seed}: the tap on a note cable with {threads} threads");
            assert!(by_device(&one.log) == by_device(&other.log), "seed {seed}: the notes with {threads} threads");
            assert_eq!(one.told, other.told, "seed {seed}: the messages with {threads} threads");
            shared += usize::from(other.threads > 1);
        }
        tapped += usize::from(one.tap_out.iter().any(|frame| frame[0] != 0.0));
        passed += one.passed.len();
        told += one.told.len();
    }
    assert!(shared > 50 && tapped > 10 && passed > 30 && told > 100, "{shared} {tapped} {passed} {told}: enough has happened");
}

#[test]
fn whatever_changes_nothing_clicks() {
    let mut loudest = 0.0f32;
    for seed in 0..150 {
        let mut dice = Dice(1000 + seed);
        let mut rig = Rig::new();
        // Few cables, so that not many ramps can come together at one place.
        for section in 0..30 {
            change(&mut rig.remote, &mut dice, 4, |dice, _| match dice.roll(3) {
                0 => gain(0.75),
                sign => constant(sign as f32 * 2.0 - 3.0),
            });
            if section == 0 {
                rig.play(1);
            }
            let [left, _] = rig.play(100 + dice.roll(900) as usize);
            loudest = left.iter().fold(loudest, |loudest, sample| loudest.max(sample.abs()));
            assert!(step(&left) < 0.1, "seed {seed}, section {section}: a step of {}", step(&left));
        }
    }
    assert!(loudest > 1.5, "{loudest}");
}

/// Notes that sound at all listeners together, and how many there ever were.
#[derive(Clone, Default)]
struct Count {
    sounding: Arc<AtomicUsize>,
    all: Arc<AtomicUsize>,
}

#[derive(Default)]
struct Listener {
    held: Vec<(i16, i32)>,
    began: HashSet<(i16, i32)>,
    count: Count,
}

impl Device for Listener {
    fn process(&mut self, block: &mut Block) -> Status {
        block.silence();
        for event in block.events {
            match event.kind {
                EventKind::NoteOn { note, .. } => {
                    self.held.push((note.key, note.id));
                    self.began.insert((note.key, note.id));
                    self.count.sounding.fetch_add(1, SeqCst);
                    self.count.all.fetch_add(1, SeqCst);
                }
                EventKind::NoteOff { note, .. } => match self.held.iter().position(|held| *held == (note.key, note.id)) {
                    Some(place) => {
                        self.held.remove(place);
                        self.count.sounding.fetch_sub(1, SeqCst);
                    }
                    // It may have begun at the device that was here before.
                    None => assert!(!self.began.contains(&(note.key, note.id)), "ended twice: {note:?}"),
                },
                _ => {}
            }
        }
        Status::Continue
    }

    fn reset(&mut self) {}
}

impl NodeDevice for Listener {
    fn stop(&mut self) {
        self.count.sounding.fetch_sub(self.held.len(), SeqCst);
    }
}

#[test]
fn whatever_changes_a_note_that_began_at_a_device_also_ends_there() {
    let count = Count::default();
    let mut device = |dice: &mut Dice, node| -> Box<dyn NodeDevice> {
        // All notes come from the first node, by one way or several.
        if node == NodeId(0) || dice.one_in(3) {
            return echo();
        }
        Box::new(Listener { count: count.clone(), ..Listener::default() })
    };
    for seed in 0..40 {
        let mut dice = Dice(2000 + seed);
        let mut rig = Rig::new();
        rig.block = 64;
        for round in 0..10 {
            fill(&mut rig.remote, &mut dice, &mut device);
            rig.apply(&some_layout(&mut dice, 8));
            for id in 0..6 {
                change(&mut rig.remote, &mut dice, 8, &mut device);
                // Some in the middle of the change, some when it is through.
                for half in 0..2 {
                    let (key, id) = (30 + dice.roll(20) as i16, 100 * round + 10 * half + id);
                    let note = NoteAddress { port: 0, channel: 0, key, id };
                    rig.play(64 * dice.roll(20) as usize);
                    rig.send(0, Event::new(dice.roll(64), EventKind::NoteOn { note, velocity: 0.5 }));
                    rig.play(64);
                }
            }
            // Every way is cut off, but the devices stay.
            rig.apply(&layout(&(0..NODES).collect::<Vec<_>>(), &[]));
            rig.play(3000);
            assert_eq!((rig.remote.pending(), count.sounding.load(SeqCst)), (0, 0), "seed {seed}, round {round}");
        }
        rig.graph.dismantle();
    }
    let all = count.all.load(SeqCst);
    assert!(all > 400, "{all}: enough has happened");
}
