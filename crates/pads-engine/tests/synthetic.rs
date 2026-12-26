//! The drum machine that Pads was before it had played drums: projects made with it must go on
//! sounding as they did, so it is held against what that version of the engine rendered.

use pads_engine::{synthetic_kit, Controls, Engine};
use std::sync::Arc;

/// Every 1501st sample of both sides, one after the other, of 12 s played by the version before.
const BEFORE: &str = include_str!("data/synthetic.txt");
const EVERY: usize = 1501;

/// Six seconds with the controls as they were at first, then six with humanize, glue and clip.
fn play() -> Vec<f32> {
    let mut e = Engine::new(48_000.0, 256);
    drop(e.set_kit(Arc::new(synthetic_kit())));
    let mut out = Vec::new();
    for part in 0..2 {
        e.reset();
        e.controls = Controls::default();
        if part == 1 {
            (e.controls.humanize, e.controls.glue, e.controls.clip) = (0.5, 0.4, 0.2);
        }
        for block in 0..1125 {
            if block % 47 == 0 {
                let k = block / 47;
                e.note_on(k % 16, [1.0, 0.55, 0.8][k % 3]);
                e.note_on((k * 5 + 6) % 16, 0.7);
            }
            e.process(256);
            let (l, r) = e.bus(0);
            out.extend(l.iter().zip(r).flat_map(|(l, r)| [*l, *r]));
        }
    }
    out
}

#[test]
fn the_synthetic_kit_is_what_there_was_sample_for_sample() {
    let now = play();
    let before: Vec<f32> = BEFORE.split_whitespace().map(|x| x.parse().unwrap()).collect();
    assert_eq!(before.len(), now.len().div_ceil(EVERY));
    for (i, (a, b)) in before.iter().zip(now.iter().step_by(EVERY)).enumerate() {
        // Not to the last bit: a sine is not the same on every machine.
        assert!((a - b).abs() < 2e-5, "sample {}: {a} was there, {b} is now", i * EVERY);
    }
    // The whole of it, where there is a file with all samples of before.
    if let Ok(file) = std::env::var("SYNTHETIC_BEFORE") {
        let all: Vec<f32> = std::fs::read(file).unwrap().chunks(4).map(|b| f32::from_le_bytes(b.try_into().unwrap())).collect();
        let far = all.iter().zip(&now).map(|(a, b)| (a - b).abs()).fold(0.0f32, f32::max);
        let first = all.iter().zip(&now).position(|(a, b)| a != b);
        assert!(all.len() == now.len() && far < 1e-6, "off by {far}, from sample {first:?} on");
    }
}
