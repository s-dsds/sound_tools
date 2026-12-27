//! The audio thread never allocates and never frees: whatever a watched thread does of either is counted.

mod common;

use common::*;
use hum_graph::*;
use plugin_host::{Block, Device, Event, EventKind, Status, Transport};
use std::alloc::{GlobalAlloc, System};
use std::cell::Cell;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst};
use std::sync::Arc;

struct Counting;

thread_local! {
    static WATCHED: Cell<bool> = const { Cell::new(false) };
    /// Per thread, so that tests running side by side do not count each other.
    static COUNT: Cell<usize> = const { Cell::new(0) };
}

/// What the workers of a graph allocated and freed since a device first ran on them, and how many blocks of
/// devices they ran. Only one test here has workers.
static BY_WORKERS: AtomicUsize = AtomicUsize::new(0);
static BLOCKS_OF_WORKERS: AtomicUsize = AtomicUsize::new(0);
/// How often a device on the audio thread still waits a moment for a worker to take one beside it.
static WAITS: AtomicUsize = AtomicUsize::new(400);

thread_local! {
    static WORKER: Cell<bool> = const { Cell::new(false) };
}

fn count() {
    if WATCHED.with(Cell::get) {
        COUNT.with(|count| count.set(count.get() + 1));
    }
    if WORKER.with(Cell::get) {
        BY_WORKERS.fetch_add(1, SeqCst);
    }
}

// SAFETY: passes everything on.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: std::alloc::Layout) -> *mut u8 {
        count();
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: std::alloc::Layout) {
        count();
        unsafe { System.dealloc(ptr, layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: std::alloc::Layout, size: usize) -> *mut u8 {
        count();
        unsafe { System.realloc(ptr, layout, size) }
    }
}

#[global_allocator]
static GLOBAL: Counting = Counting;

/// Does this as the audio thread and returns how often it allocated or freed.
fn counted(work: impl FnOnce()) -> usize {
    let before = COUNT.with(Cell::get);
    WATCHED.with(|watched| watched.set(true));
    work();
    WATCHED.with(|watched| watched.set(false));
    COUNT.with(Cell::get) - before
}

#[test]
fn the_counter_counts() {
    assert_eq!(counted(|| drop(std::hint::black_box(Box::new(5)))), 2);
}

/// Owns memory, answers every event with several, and now and then fails or makes nonsense.
struct Busy {
    memory: Vec<f32>,
    blocks: usize,
    /// Square roots to take in every block.
    work: usize,
}

thread_local! {
    /// For the devices that this thread makes: so much work that a worker that is woken finds something left to do.
    static WORK: Cell<usize> = const { Cell::new(0) };
}

impl Busy {
    fn new() -> Box<dyn NodeDevice> {
        Box::new(Self { memory: vec![0.25; 100], blocks: 0, work: WORK.with(Cell::get) })
    }
}

impl Device for Busy {
    fn process(&mut self, block: &mut Block) -> Status {
        if !WATCHED.with(Cell::get) {
            // Not the thread that plays the graph, so one of its workers: watched from now on.
            WORKER.with(|worker| worker.set(true));
            BLOCKS_OF_WORKERS.fetch_add(1, SeqCst);
        } else if self.work > 0 && WAITS.try_update(SeqCst, SeqCst, |waits| waits.checked_sub(1)).is_ok() {
            // On a machine with much else to do a worker comes late. Now and then it is given the time.
            let (before, start) = (BLOCKS_OF_WORKERS.load(SeqCst), std::time::Instant::now());
            while BLOCKS_OF_WORKERS.load(SeqCst) == before && start.elapsed() < std::time::Duration::from_millis(3) {
                std::thread::yield_now();
            }
        }
        self.blocks += 1;
        let sum: f32 = (0..self.work).map(|n| std::hint::black_box(self.memory[n % 100] + n as f32).sqrt()).sum();
        std::hint::black_box(sum);
        block.outputs.iter_mut().flat_map(|port| port.iter_mut()).for_each(|channel| channel.fill(self.memory[0]));
        for event in block.events {
            block.events_out.push(*event);
            block.events_out.push(Event::param(event.frame, 1, 0.5));
        }
        match self.blocks % 11 {
            3 => Status::Failed,
            5 => {
                block.outputs.iter_mut().for_each(|port| port[0][0] = f32::NAN);
                Status::Sleep
            }
            _ => Status::Continue,
        }
    }

    fn reset(&mut self) {
        self.blocks = 0;
    }
}

impl NodeDevice for Busy {}

/// Another plan each time: nodes, ports, cables and the master change.
fn plan(round: u32) -> Layout {
    let nodes: Vec<u32> = (0..8).filter(|node| (node + round) % 5 != 0).collect();
    // Pairs side by side, so that there is something to share out between threads.
    let pairs = nodes.chunks_exact(2).map(|pair| (pair[0], pair[1]));
    let cables: Vec<(u32, u32)> = pairs.chain(nodes.iter().map(|node| (*node, MASTER))).collect();
    let mut song = layout(&nodes, &cables);
    song.nodes[0].audio_out = 1 + (round % 3) as u16;
    song.nodes[1].audio_in = 1 + (round % 2) as u16;
    song.notes = nodes.chunks_exact(2).zip(200..).map(|(pair, key)| NoteCable::new(key, pair[0], pair[1])).collect();
    if round % 7 == 3 {
        song.nodes.push(NodeSpec::new(50, 1, 1));
        song.audio.push(AudioCable::new(300, MASTER, 50));
        song.master = NodeId(50);
    }
    song
}

/// Everything the main thread can ask for, a part of it each round.
fn ask(remote: &mut Remote, round: u32) {
    let node = NodeId(round % 9);
    let cable = CableKey(round % 12);
    if round % 3 == 0 {
        remote.apply(Plan::new(&plan(round)).unwrap());
    }
    remote.put(node, Busy::new());
    remote.put(node, Busy::new());
    remote.take(NodeId((round + 4) % 9));
    remote.set_gain(cable, round as f32 * 0.01);
    remote.set_pan(cable, 0.5);
    remote.set_cable_muted(cable, round % 2 == 0);
    remote.set_cable_muted(CableKey(200 + round % 5), round % 4 == 0);
    remote.set_muted(node, round % 5 == 0);
    remote.set_bypassed(node, round % 3 == 0);
    remote.set_level(0.5 + 0.1 * (round % 3) as f32);
}

/// Taps that are dropped after a while.
fn tap(remote: &mut Remote, taps: &mut Vec<(Tap, Option<NoteTap>)>, round: u32) {
    if taps.len() > 10 {
        taps.clear();
    }
    let point = match round % 2 {
        0 => TapPoint::Cable(CableKey(round % 12)),
        _ => TapPoint::Output { node: NodeId(round % 9), port: 0 },
    };
    if let Some(sound) = remote.tap(point, 1000) {
        taps.push((sound, remote.tap_notes(CableKey(200 + round % 5), 100)));
    }
}

fn send_events(graph: &mut Graph, frames: usize) {
    for node in 0..9 {
        let list = graph.events_for(NodeId(node));
        for i in 0..20 {
            let frame = (i * 37 % frames.max(1)) as u32;
            list.push(Event::note_on(frame, i as i16, 0.5));
            list.push(Event::midi(frame, [0x80, i as u8, 0]));
            list.push(Event::new(frame, EventKind::Transport(Transport::default())));
        }
    }
}

#[test]
fn no_block_allocates_or_frees_whatever_happens_in_it() {
    assert!(!play_through_everything(1).dismantle().is_empty());
}

#[test]
fn with_more_threads_no_block_allocates_or_frees_on_any_of_them() {
    WORK.with(|work| work.set(40_000));
    let graph = play_through_everything(4);
    assert!(BLOCKS_OF_WORKERS.load(SeqCst) > 20, "the workers ran {} blocks", BLOCKS_OF_WORKERS.load(SeqCst));
    // Before the graph goes: a thread that ends frees what it had.
    assert_eq!(BY_WORKERS.load(SeqCst), 0);
    assert!(!graph.dismantle().is_empty());
}

fn play_through_everything(threads: usize) -> Graph {
    let (mut remote, mut graph) = graph(Settings { events: 64, threads, ..Settings::new(RATE, 256) });
    let mut taps = Vec::new();
    let (mut left, mut right) = (vec![0.0; 1000], vec![0.0; 1000]);
    let (mut came_back, mut said, mut loudest) = (0, 0, 0.0f32);
    for round in 0..500u32 {
        ask(&mut remote, round);
        tap(&mut remote, &mut taps, round);
        let frames = [64, 256, 1000, 1, 0][round as usize % 5];
        let all = counted(|| {
            send_events(&mut graph, frames);
            let song = Transport::at(f64::from(round), 120.0, (4, 4)).playing();
            graph.process(frames, &song, &mut left, &mut right);
            graph.events_from(NodeId(1));
            if round % 50 == 49 {
                graph.reset();
            }
        });
        assert_eq!(all, 0, "round {round}");
        loudest = loudest.max(left[0].abs());
        // For a long time nobody looks, so that everything that can fill up does.
        while let Some(message) = (round % 100 > 80).then(|| remote.receive()).flatten() {
            match message {
                Message::Device { .. } => came_back += 1,
                _ => said += 1,
            }
        }
    }
    assert!(came_back > 100 && said > 1000 && loudest > 0.1, "{came_back} {said} {loudest}");
    let lost = remote.lost();
    assert!(lost.events > 0 && lost.messages > 0, "lists and queues ran over on the way: {lost:?}");
    graph
}

#[test]
fn two_threads_at_their_own_pace_lose_no_device() {
    let (mut remote, graph) = graph(Settings::new(RATE, 128));
    let done = Arc::new(AtomicBool::new(false));
    let until = done.clone();
    let audio = std::thread::spawn(move || {
        let mut graph = graph;
        let (mut left, mut right) = ([0.0; 128], [0.0; 128]);
        let all = counted(|| {
            while !until.load(SeqCst) {
                send_events(&mut graph, 128);
                graph.process(128, &Transport::default(), &mut left, &mut right);
            }
        });
        (all, graph)
    });
    let mut taps = Vec::new();
    let mut came_back = 0;
    let mut count = |remote: &mut Remote| {
        while let Some(message) = remote.receive() {
            came_back += usize::from(matches!(message, Message::Device { .. }));
        }
    };
    const ROUNDS: u32 = 300;
    for round in 0..ROUNDS {
        ask(&mut remote, round);
        tap(&mut remote, &mut taps, round);
        count(&mut remote);
        if round % 10 == 0 {
            std::thread::sleep(std::time::Duration::from_micros(300));
        }
    }
    while remote.pending() > 0 {
        count(&mut remote);
        std::thread::yield_now();
    }
    done.store(true, SeqCst);
    let (all, graph) = audio.join().unwrap();
    assert_eq!(all, 0);
    let still_there = graph.dismantle().len();
    count(&mut remote);
    assert_eq!(came_back + still_there, 2 * ROUNDS as usize);
}
