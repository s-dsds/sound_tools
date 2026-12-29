//! Which modes are awake when, and what is lost with those that sleep:
//! `cargo run --release -p drummer-engine --example drummer-modes`, `KIT=Ska` for one kit alone.
//!
//! Everything is played twice, once with all modes awake for as long as their piece is heard. A stroke on a kit at rest
//! is compared sample by sample. A groove cannot be: wires and hats are chaotic, so one bit more in the force of the
//! strokes gives other samples from the first of them on. There the octaves are compared, over the whole (at most) and in
//! 50 ms at a time (in the mean), next to what that one bit does to them.

#[path = "../tests/common/mod.rs"]
mod common;
use common::*;
use drum_synth::analysis::band;
use drummer_engine::keys::Act;
use drummer_engine::pieces::PIECES;
use drummer_engine::render::engine;
use drummer_engine::Patch;

const NAMES: [&str; PIECES] = ["kick", "snare", "tom1", "tom2", "tom3", "tom4", "hats", "crash1", "crash2", "ride", "splash"];
const OUTS: [&str; 7] = ["main", "kick", "snare", "hats", "toms", "over", "room"];
/// Played one at a time on a kit at rest.
const ALONE: [(Act, f32); 16] = [
    (Act::Kick, 1.0), (Act::Kick, 0.3), (Act::Snare, 1.0), (Act::Snare, 0.25), (Act::CrossStick, 0.8), (Act::Tom(0), 0.9), (Act::Tom(3), 0.4),
    (Act::Hat, 0.9), (Act::Hat, 0.35), (Act::HatHalf, 0.7), (Act::HatOpen, 0.8), (Act::HatFoot, 0.6), (Act::Crash(0), 1.0), (Act::Ride, 0.7),
    (Act::RideBell, 0.7), (Act::Splash, 0.8),
];
const EACH: f64 = 3.0;

/// Modes of each piece in the mean over a part, of all at most, and what comes out.
fn run(patch: &Patch, seconds: f64, part: &[(f64, Do)], awake: bool) -> ([usize; PIECES], usize, Heard) {
    // The level of the kit is not the question.
    let mut e = engine(&patch.clone().with("direct", 1.0).with("volume", 0.0), SR);
    e.keep_awake(awake);
    let mut out = Heard(vec![[vec![], vec![]]; 7]);
    let (mut sum, mut top, mut n, mut next) = ([0; PIECES], 0, 0, 0);
    for b in 0..(seconds * SR / 256.0) as usize {
        while let Some((_, what)) = part.get(next).filter(|h| h.0 * SR <= (b * 256) as f64) {
            if let Do::Hit(act, v) = what {
                e.note_on(note(*act), *v);
            }
            next += 1;
        }
        go_on(&mut e, 256, 256, &mut out);
        let modes = e.modes_of();
        sum.iter_mut().zip(modes).for_each(|(s, m)| *s += m);
        (top, n) = (top.max(modes.iter().sum()), n + 1);
    }
    (sum.map(|s| s / n), top, out)
}

fn apart(a: &[f32], b: &[f32]) -> f32 {
    let (off, own) = a.iter().zip(b).fold((0.0, 0.0), |(d, o), (a, b)| (d + f64::from(a - b).powi(2), o + f64::from(*b).powi(2)));
    db((off / own.max(1e-30)) as f32)
}

/// By how many dB the octaves of two sounds differ over the whole of them, at most, and in 50 ms at a time in the mean.
fn octaves_apart(a: &[f32], b: &[f32]) -> (f32, f32) {
    let (mut most, mut sum, mut n) = (0.0f32, 0.0, 0);
    for i in 0..8 {
        let low = 88.4 * 2f64.powi(i);
        let [a, b] = [a, b].map(|x| band(x, SR, low, (2.0 * low).min(20_000.0)));
        let level = |x: &[f32]| db(x.iter().map(|v| v * v).sum::<f32>());
        most = most.max((level(&a) - level(&b)).abs());
        for (a, b) in a.chunks(2400).zip(b.chunks(2400)) {
            sum += (level(a) - level(b)).abs();
            n += 1;
        }
    }
    (most, sum / n as f32)
}

fn main() {
    let only = std::env::var("KIT").unwrap_or_default();
    for patch in drummer_engine::factory_patches().into_iter().filter(|p| p.name.contains(&only)) {
        for (part, hits) in [("simple", groove()), ("busy", busy())] {
            let (modes, top, heard) = run(&patch, 4.6, &hits, false);
            let (_, _, all) = run(&patch, 4.6, &hits, true);
            // One bit more in every force.
            let bit: Vec<_> = hits.iter().map(|(t, what)| (*t, if let Do::Hit(act, v) = what { Do::Hit(*act, v * (1.0 + f32::EPSILON)) } else { *what })).collect();
            let (_, _, bit) = run(&patch, 4.6, &bit, true);
            print!("{:<12} {part:<7} {:4} on average, {top:4} at most:", patch.name, modes.iter().sum::<usize>());
            NAMES.iter().zip(modes).filter(|m| m.1 > 0).for_each(|(name, m)| print!(" {name} {m}"));
            println!();
            for (what, other) in [("asleep", &heard), ("one bit", &bit)] {
                print!("    {what:<8}");
                for ((name, a), b) in OUTS.iter().zip(&other.0).zip(&all.0) {
                    let (most, mean) = octaves_apart(&a[0], &b[0]);
                    print!("  {name} {:.0} dB, {most:.2} {mean:.2}", apart(&a[0], &b[0]));
                }
                println!();
            }
        }
        // Without what one drum does to the wires of another.
        let patch = patch.with("buzz", 0.0);
        print!("{:<12} alone", patch.name);
        for (act, v) in ALONE {
            let hits = [(0.0, Do::Hit(act, v))];
            let (modes, _, heard) = run(&patch, EACH, &hits, false);
            let (old, _, all) = run(&patch, EACH, &hits, true);
            let sum = |modes: [usize; PIECES]| modes.iter().sum::<usize>();
            print!("  {act:?} {v}: {} of {} ({:.0} dB)", sum(modes), sum(old), apart(&heard.0[0][0], &all.0[0][0]));
        }
        println!();
    }
}
