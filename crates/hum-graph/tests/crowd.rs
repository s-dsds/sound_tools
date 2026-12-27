//! Graphs with workers come and go, and no thread is left behind. Alone in its file: it counts the threads of the
//! whole process.

mod common;

use common::*;
use hum_graph::*;

fn threads() -> usize {
    std::fs::read_dir("/proc/self/task").map_or(0, |tasks| tasks.count())
}

#[test]
fn a_graph_with_threads_is_made_and_dropped_a_thousand_times_and_no_thread_stays() {
    let before = threads();
    if before == 0 {
        // No such list on this system.
        return;
    }
    let mut most = 0;
    for round in 0..1000 {
        let mut rig = Rig::with(Settings { threads: 2 + round % 4, ..Settings::new(RATE, 64) });
        most = most.max(threads());
        if round % 3 > 0 {
            // Some of them play, so that workers are in every state when the end comes.
            rig.apply(&layout(&[0, 1, 2], &[(0, MASTER), (1, MASTER), (2, MASTER)]));
            (0..3).for_each(|node| rig.remote.put(NodeId(node), sine(100.0 + f64::from(node))));
            rig.play(64 * (round % 3));
        }
        match round % 2 {
            0 => drop(rig.graph.dismantle()),
            _ => drop(rig),
        }
    }
    assert!(most >= before + 4, "{most} threads at most, {before} before");
    // A thread that was joined may stay in the system's list for a moment.
    let end = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while threads() != before && std::time::Instant::now() < end {
        std::thread::yield_now();
    }
    assert_eq!(threads(), before);
}
