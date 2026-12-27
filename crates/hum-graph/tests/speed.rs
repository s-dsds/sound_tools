//! What the graph itself costs. With numbers, best from a release build on a quiet machine:
//! cargo test --release -p hum-graph --test speed -- --nocapture

mod common;

use common::*;
use hum_graph::*;
use plugin_host::{Event, Status, Transport};
use std::time::Instant;

/// A hub that plays as many sources as there are effects. Each source goes to the master and to one of the effects,
/// which stand in rows of five.
fn band(nodes: u32) -> Rig {
    let all = 0..nodes - 1;
    let half = all.end / 2;
    let rows = (half..all.end).map(|i| (i, if i % 5 == 4 || i + 1 == all.end { MASTER } else { i + 1 }));
    let sources = (1..half).flat_map(|i| [(i, half + i), (i, MASTER)]);
    let mut song = layout(&all.clone().collect::<Vec<_>>(), &[]);
    song.audio = rows.chain(sources).zip(0..).map(|((from, to), key)| AudioCable::new(key, from, to)).collect();
    song.notes = (1..half).map(|i| NoteCable::new(1000 + i, 0, i)).collect();
    let cheap = || {
        act(|block| {
            block.outputs[0].iter_mut().for_each(|channel| channel[..block.frames].fill(0.01));
            Status::Continue
        })
    };
    let devices = all.map(|node| (node, if node == 0 { echo() } else { cheap() })).collect();
    Rig::of(&song, devices)
}

/// Microseconds for one block.
fn block(rig: &mut Rig, frames: usize) -> f64 {
    let (mut left, mut right) = ([0.0; 256], [0.0; 256]);
    rig.send(0, Event::note_on(0, 60, 1.0));
    rig.send(0, Event::note_off(9, 60));
    let start = Instant::now();
    rig.graph.process(frames, &Transport::default(), &mut left, &mut right);
    start.elapsed().as_secs_f64() * 1e6
}

#[test]
fn the_cost_grows_with_the_nodes_and_not_with_their_square() {
    let (mut small, mut large) = (band(20), band(100));
    for frames in [64, 256] {
        // In turns, so that both have the same share of whatever else the machine does, and the middle one of many
        // blocks, since some are interrupted.
        let mut times = [Vec::new(), Vec::new()];
        for _ in 0..1500 {
            times[0].push(block(&mut small, frames));
            times[1].push(block(&mut large, frames));
        }
        let [small, large] = times.map(|mut times| {
            times.sort_by(f64::total_cmp);
            times[times.len() / 2]
        });
        let share = large / 1e6 * RATE / frames as f64 * 100.0;
        println!("100 nodes, 194 cables, blocks of {frames}: {large:.1} us, {share:.2} % of the time there is");
        // Five times the nodes: 5, and 25 if every node looked at every other one.
        assert!(large < 12.0 * small, "{large:.1} us, and {small:.1} us for a fifth of it");
    }
}
