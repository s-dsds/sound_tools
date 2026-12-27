//! What the parts cost. Run by hand: `cargo test --release -p bubble-engine --test cost -- --ignored --nocapture`.

mod common;

use bubble_engine::params::*;
use common::*;

/// Seconds this thread has been given a processor for.
fn spent() -> f64 {
    let text = std::fs::read_to_string("/proc/thread-self/schedstat").expect("only on Linux");
    text.split(' ').next().unwrap().parse::<f64>().unwrap() * 1e-9
}

#[test]
#[ignore = "prints figures, checks nothing"]
fn each_part_of_the_way_costs_this_much() {
    let dry = || plain("888000000").with(VIBRATO, 0.0);
    let all = [
        ("three keys, bare", dry(), 3),
        ("with leakage", dry().with(LEAK, 0.3), 3),
        ("with chorus", dry().with(VIBRATO, 6.0), 3),
        ("with valves", dry().with(DRIVE_ON, 1.0), 3),
        ("with the rotary", dry().with(ROTARY_ON, 1.0), 3),
        ("ten keys, nine bars", plain("888888888").with(VIBRATO, 0.0), 10),
        ("combo, ten keys", combo("8888").with(VIBRATO, 0.0), 10),
        ("combo, three keys", combo("0800").with(VIBRATO, 0.0), 3),
    ];
    for (name, patch, keys) in all {
        let mut e = engine(&patch);
        (0..keys).for_each(|k| e.note_on(48 + 3 * k, 1.0));
        run(&mut e, 0.5);
        // The best of a few: the machine has other things to do.
        let time = || {
            let start = spent();
            run(&mut e, 0.5);
            (spent() - start) / 0.5
        };
        let best = std::iter::repeat_with(time).take(20).fold(f64::MAX, f64::min);
        println!("{name:22} {:5.2} % of a core", 100.0 * best);
    }
}
