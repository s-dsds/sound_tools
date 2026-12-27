//! A rough figure, to be asked for: cargo test --release -p hum-graph --test speed -- --ignored --nocapture

mod common;

use common::*;
use hum_graph::*;
use plugin_host::{Event, Status, Transport};
use std::time::Instant;

#[test]
#[ignore = "takes a while, and says something only in a release build on a quiet machine"]
fn a_hundred_nodes_cost_little_beside_their_devices() {
    // A hub that plays 49 sources. Each one goes to the master and to one of 50 effects, in rows of five.
    let rows = (50..100).map(|i| (i, if i % 5 == 4 { MASTER + 1 } else { i + 1 }));
    let sources = (1..50).flat_map(|i| [(i, 50 + i), (i, MASTER + 1)]);
    let mut song = layout(&(0..100).collect::<Vec<_>>(), &[]);
    song.nodes[100].id = NodeId(MASTER + 1);
    song.master = NodeId(MASTER + 1);
    song.audio = rows.chain(sources).zip(0..).map(|((from, to), key)| AudioCable::new(key, from, to)).collect();
    song.notes = (1..50).map(|i| NoteCable::new(1000 + i, 0, i)).collect();
    let cheap = |value: f32| {
        act(move |block| {
            block.outputs[0].iter_mut().for_each(|channel| channel[..block.frames].fill(value));
            Status::Continue
        })
    };
    let devices = (0..100).map(|node| (node, if node == 0 { echo() } else { cheap(0.01) })).collect();
    let mut rig = Rig::of(&song, devices);
    for frames in [64usize, 256] {
        let blocks = 20_000;
        let (mut left, mut right) = (vec![0.0; frames], vec![0.0; frames]);
        let start = Instant::now();
        for block in 0..blocks {
            if block % 20 == 0 {
                rig.send(0, Event::note_on(0, 60, 1.0));
                rig.send(0, Event::note_off(9, 60));
            }
            rig.graph.process(frames, &Transport::default(), &mut left, &mut right);
        }
        let each = start.elapsed().as_secs_f64() / f64::from(blocks);
        let share = each / (frames as f64 / RATE);
        println!(
            "{} nodes, {} cables, blocks of {frames}: {:.1} us, {:.2} % of the time there is",
            song.nodes.len(),
            song.audio.len() + song.notes.len(),
            each * 1e6,
            share * 100.0
        );
        assert!(share < 0.2);
    }
}
