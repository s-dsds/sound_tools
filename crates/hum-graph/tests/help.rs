//! Whether the workers go on helping, in numbers. They depend on what else the machine does, so it is not run by itself:
//! cargo test --release -p hum-graph --test help -- --ignored --nocapture

mod common;

use common::*;
use hum_graph::*;
use plugin_host::Status;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::Arc;
use std::time::{Duration, Instant};

const BLOCKS: usize = 4000;
/// The blocks are counted in this many parts, one after the other.
const PARTS: usize = 8;

/// The same work every time, whoever does it and however long that takes.
fn burn(turns: u32, seed: f32) -> f32 {
    (0..turns).fold(seed, |x, _| std::hint::black_box(3.7 * x * (1.0 - x)))
}

/// How many turns take a tenth of a millisecond here: the fastest of many tries, as others use the machine too.
fn turns() -> u32 {
    let time = |_| {
        let started = Instant::now();
        burn(10_000, 0.3);
        started.elapsed()
    };
    let best = (0..200).map(time).min().unwrap();
    (10_000.0 * 100e-6 / best.as_secs_f64()) as u32
}

/// Plays a level of four nodes, block after block with this pause between them. Returns how many nodes the workers
/// ran in each part, and how long each block took, the fastest first.
fn play(threads: usize, turns: u32, pause: Duration) -> ([usize; PARTS], Vec<Duration>) {
    let mut rig = Rig::with(Settings { threads, ..Settings::new(RATE, 128) });
    rig.apply(&layout(&[0, 1, 2, 3], &[0, 1, 2, 3].map(|node| (node, MASTER))));
    let (me, helped) = (std::thread::current().id(), Arc::new(AtomicUsize::new(0)));
    for node in 0..4 {
        let helped = helped.clone();
        let device = act(move |block| {
            let value = burn(turns, 0.3);
            block.outputs[0].iter_mut().for_each(|channel| channel[..block.frames].fill(value));
            if std::thread::current().id() != me {
                helped.fetch_add(1, Relaxed);
            }
            Status::Continue
        });
        rig.remote.put(NodeId(node), device);
    }
    let mut took = Vec::with_capacity(BLOCKS);
    let parts = [(); PARTS].map(|_| {
        for _ in 0..BLOCKS / PARTS {
            let started = Instant::now();
            rig.play(128);
            took.push(started.elapsed());
            if !pause.is_zero() {
                std::thread::sleep(pause);
            }
        }
        helped.swap(0, Relaxed)
    });
    took.sort();
    (parts, took)
}

#[test]
#[ignore = "takes seconds, and its times mean something only next to the load of the machine"]
fn the_workers_go_on_taking_nodes_to_the_end() {
    let load = || std::fs::read_to_string("/proc/loadavg").unwrap_or_default();
    let turns = turns();
    println!("load before: {}", load().trim());
    for (what, pause) in [("one block after the other", 0), ("a millisecond between the blocks", 1000)] {
        let pause = Duration::from_micros(pause);
        let (none, alone) = play(1, turns, pause);
        let (parts, shared) = play(4, turns, pause);
        println!("{what}:");
        for (threads, times) in [(1, &alone), (4, &shared)] {
            let all = times.iter().sum::<Duration>().as_millis();
            // Where others use the machine, a few blocks in which a thread lost its core make up much of the sum.
            let [middle, late] = [BLOCKS / 2, BLOCKS * 99 / 100].map(|at| times[at].as_micros());
            println!("  {threads} threads: {all} ms, the middle block {middle} us, one in a hundred over {late} us");
        }
        println!("  the workers ran {} of {} nodes, by eighths {parts:?}", parts.iter().sum::<usize>(), 4 * BLOCKS);
        assert_eq!(none, [0; PARTS]);
        assert!(parts.iter().all(|part| *part > 0), "{parts:?}");
    }
    println!("load after: {}", load().trim());
}
