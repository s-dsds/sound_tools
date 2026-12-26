//! What the instruments cost, as a share of one core at 48 kHz in blocks of 64 frames.
//! `cargo run --release -p string-engine --example instrument-bench`
//!
//! The clock of a laptop wanders: a fixed piece of arithmetic is timed before and after every take,
//! and each take is corrected to the fastest that piece ran in this whole run. Both are printed: as
//! timed, and as it would be at that clock.

mod common;
use common::*;
use std::time::Instant;
use string_engine::kind::Kind;
use string_engine::{factory_patches, render, Engine, Patch};

const BLOCK: usize = 64;
const TIMES: usize = 8;

/// A chain of multiplications that nothing can shorten: seconds.
fn reference() -> f64 {
    let start = Instant::now();
    let mut x = 1.0f64;
    for i in 0..2_000_000 {
        x = x * 0.999_999 + f64::from(i & 7) * 1e-6;
    }
    assert!(std::hint::black_box(x) > 0.0);
    start.elapsed().as_secs_f64()
}

/// One take: seconds that a second of sound took, those of its worst block, and of the reference.
type Take = (f64, f64, f64);

fn takes(patch: &Patch, mut play: impl FnMut(&mut Engine, usize)) -> Vec<Take> {
    let take = |_| {
        let mut e = render::engine(patch, SR);
        e.transport(120.0, Some(0.0));
        let (mut l, mut r) = ([0.0; BLOCK], [0.0; BLOCK]);
        let blocks = frame(1.0) / BLOCK;
        let mut worst = 0.0f64;
        let slow = reference();
        let start = Instant::now();
        for i in 0..blocks {
            if patch.kind.is_effect() {
                // It works on what is there: something like a snare on every beat.
                let loud = 0.5 * (-((i % 375) as f32) / 60.0).exp();
                for (k, (l, r)) in l.iter_mut().zip(&mut r).enumerate() {
                    (*l, *r) = (loud * ((i * 7 + k * k) as f32).sin(), loud * ((i + 3 * k * k) as f32).sin());
                }
            }
            let block = Instant::now();
            play(&mut e, i);
            e.process(&mut l, &mut r);
            worst = worst.max(block.elapsed().as_secs_f64());
        }
        let took = start.elapsed().as_secs_f64();
        assert!(l.iter().chain(&r).all(|v| v.is_finite()));
        (took, worst * SR / BLOCK as f64, 0.5 * (slow + reference()))
    };
    (0..TIMES).map(take).collect()
}

fn main() {
    let mut scenes: Vec<(String, Vec<Take>)> = Vec::new();
    let mut show = |what: &str, takes: Vec<Take>| scenes.push((what.to_owned(), takes));
    for desk in factory_patches(Kind::Dubwise) {
        show(&format!("Dubwise {}", desk.name), takes(desk, |_, _| {}));
    }
    for kind in Kind::INSTRUMENTS {
        let init = Patch::init(kind);
        let name = |what: &str| format!("{} {what}", kind.name());
        let strum = if kind.is_guitar() { init.clone().with("play_style", 1.0) } else { init.clone() };
        show(&name("asleep"), takes(&init, |_, _| {}));
        show(&name("one key held"), takes(&strum, |e, i| if i == 0 { e.note_on(keys(kind)[0], 0.8) }));
        if kind.is_guitar() {
            let six = strum.clone().pick("chord_strings", "All 6").pick("chord_keys", "One finger");
            show(&name("six strings, one strum"), takes(&six, |e, i| if i == 0 { e.note_on(57, 0.9) }));
            show(
                &name("six strings, sixteenths"),
                takes(&six, |e, i| match i % 94 {
                    0 => e.note_on(57, 0.9),
                    80 => e.note_off(57),
                    _ => {}
                }),
            );
        } else {
            let all = strum.clone().pick("bass_voices", "Several");
            show(&name("three strings"), takes(&all, |e, i| if i == 0 { [33, 40, 48].iter().for_each(|k| e.note_on(*k, 0.9)) }));
        }
        let groove = &factory_patches(kind)[1];
        show(&name("groove"), takes(groove, |e, i| if i == 0 { keys(kind).iter().for_each(|k| e.note_on(*k, 0.8)) }));
        let mut all = strum.clone();
        for block in ["comp", "wah", "fuzz", "phaser", "amp", "trem", "echo", "spring"] {
            let key = format!("{block}_on");
            if string_engine::params::exposed(kind).iter().any(|i| string_engine::params::table(kind)[*i].key == key) {
                all.set(&key, 1.0);
            }
        }
        show(&name("one key, everything on"), takes(&all, |e, i| if i == 0 { e.note_on(keys(kind)[0], 0.8) }));
    }
    let fastest = scenes.iter().flat_map(|s| &s.1).map(|t| t.2).fold(f64::MAX, f64::min);
    let slowest = scenes.iter().flat_map(|s| &s.1).map(|t| t.2).fold(0.0, f64::max);
    println!("reference: {:.2} ms at best, {:.2} at worst", fastest * 1e3, slowest * 1e3);
    println!("{:34}  as timed   at the best clock   worst block of {BLOCK}", "one second of sound, best take");
    for (what, takes) in &scenes {
        let best = |of: &dyn Fn(&Take) -> f64| 100.0 * takes.iter().map(of).fold(f64::MAX, f64::min);
        let (timed, all, worst) = (best(&|t| t.0), best(&|t| t.0 * fastest / t.2), best(&|t| t.1 * fastest / t.2));
        println!("{what:34} {timed:8.2} % {all:14.2} % {worst:17.1} %");
    }
}
