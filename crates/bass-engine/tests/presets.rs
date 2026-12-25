//! Every factory preset against the promises of the bank: evenly loud, clean at the bottom, all
//! macros alive. Rendered on all cores, so the whole bank takes a few seconds.

#[path = "common/loudness.rs"]
mod loudness;

use bass_engine::params::{index_of, table};
use bass_engine::patch::{Source, TableRef, MACROS, SLOTS};
use bass_engine::render::engine;
use bass_engine::{factory_patches, render, Patch, RenderNote};
use loudness::Sound;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::OnceLock;

const SR: f64 = 48_000.0;
const CATEGORIES: [(&str, usize); 7] =
    [("Sub & Roller", 10), ("Reese", 10), ("Neuro", 12), ("Classic Dubstep", 12), ("Brostep", 14), ("Lead & Stab", 8), ("FX", 8)];

fn presets() -> &'static [Patch] {
    &factory_patches()[1..]
}

/// `f` of every preset, on all cores, in order.
fn all_cores<T: Send>(f: impl Fn(&Patch) -> T + Sync) -> Vec<T> {
    let next = AtomicUsize::new(0);
    let mut done: Vec<(usize, T)> = std::thread::scope(|s| {
        let work = || {
            let take = || Some(next.fetch_add(1, Ordering::Relaxed)).and_then(|i| Some((i, f(presets().get(i)?))));
            std::iter::from_fn(take).collect::<Vec<_>>()
        };
        let threads: Vec<_> = (0..std::thread::available_parallelism().map_or(4, |n| n.get())).map(|_| s.spawn(work)).collect();
        threads.into_iter().flat_map(|t| t.join().unwrap()).collect()
    });
    done.sort_by_key(|d| d.0);
    done.into_iter().map(|d| d.1).collect()
}

/// Fails with everything that is wrong with any preset, not just the first thing.
fn report(wrong: Vec<Vec<String>>) {
    let lines: Vec<String> = presets().iter().zip(wrong).flat_map(|(p, w)| w.into_iter().map(move |w| format!("{}: {w}", p.name))).collect();
    assert!(lines.is_empty(), "\n{}", lines.join("\n"));
}

/// What a held note measures. Rendered once for all the tests that ask.
struct Measures {
    loudness: f32,
    peak: f32,
    dc: f32,
    low: loudness::Low,
    movement: f32,
    width: f32,
    /// The quietest half second, in dB.
    pause: f32,
}

fn measures(check: impl Fn(&Patch, &Measures) -> Vec<String>) {
    static ALL: OnceLock<Vec<Measures>> = OnceLock::new();
    let all = ALL.get_or_init(|| {
        all_cores(|p| {
            let sound = held(p);
            let top = |c: &[f32]| loudness::db(c.iter().fold(0.0, |m, x| m.max(x.abs())));
            Measures {
                loudness: loudness::loudness(&sound),
                peak: loudness::db(loudness::peak(&sound)),
                dc: loudness::dc(&sound),
                low: loudness::low_end(&sound),
                movement: loudness::movement(&sound),
                width: loudness::width(&sound),
                pause: sound[0].chunks_exact(24_000).map(top).fold(0.0, f32::min),
            }
        })
    });
    report(presets().iter().zip(all).map(|(p, m)| check(p, m)).collect());
}

fn bpm(p: &Patch) -> f64 {
    if matches!(p.category.as_str(), "Sub & Roller" | "Reese" | "Neuro") { 174.0 } else { 140.0 }
}

/// F1, held for two bars, or four when it is about one long gesture.
fn held(p: &Patch) -> Sound {
    let beats = if p.category == "FX" { 16.0 } else { 8.0 };
    render(p, SR, &[RenderNote { beat: 0.0, beats, key: 29, velocity: 0.9 }], bpm(p), beats * 60.0 / bpm(p))
}

#[test]
fn the_bank_is_complete_and_every_name_is_used_once() {
    let mut names: Vec<_> = presets().iter().map(|p| p.name.to_lowercase()).collect();
    names.sort();
    assert!(names.windows(2).all(|w| w[0] != w[1]), "{names:?}");
    assert!(presets().iter().all(|p| p.name.len() <= 18));
    for (category, least) in CATEGORIES {
        let n = presets().iter().filter(|p| p.category == category).count();
        assert!(n >= least, "{category}: {n}");
    }
    assert!(presets().iter().all(|p| CATEGORIES.iter().any(|c| c.0 == p.category)));
    for name in ["Clean Sub", "Reese", "Classic Wobble", "Neuro", "Yoi", "Screech"] {
        assert!(presets().iter().any(|p| p.name == name), "{name}");
    }
}

#[test]
fn everything_a_preset_refers_to_exists() {
    for p in presets() {
        let mut clean = p.clone();
        clean.sanitize();
        assert_eq!(&clean, p, "{}: something is out of range or cannot be modulated", p.name);
        assert!(p.slots.len() <= SLOTS, "{}: {} connections", p.name, p.slots.len());
        for t in &p.tables {
            assert!(matches!(t, TableRef::Factory(key) if wavetable::factory_tables().iter().any(|f| f.key == key)), "{}: {t:?}", p.name);
        }
        for s in &p.slots {
            assert!(index_of(&s.target).is_some_and(|i| table()[i].modulatable()), "{}: {}", p.name, s.target);
        }
        let macros = p.macro_names.iter().filter(|n| !n.starts_with("Macro ")).count();
        assert!((4..=MACROS).contains(&macros), "{}: {macros} macros", p.name);
        assert!(p.slots.iter().any(|s| s.source == Source::ModWheel), "{}: the wheel does nothing", p.name);
    }
}

/// A connection to a block that is off is a promise nobody keeps.
#[test]
fn nothing_is_connected_to_a_block_that_is_off() {
    for p in presets() {
        for s in &p.slots {
            let param = &table()[index_of(&s.target).unwrap()];
            if param.block.specs[0].key == "on" {
                let switch = &table()[param.block.at(param.copy, 0)].key;
                assert_eq!(p.get(switch), Some(1.0), "{}: {} moves, {switch} is off", p.name, s.target);
            }
        }
    }
}

#[test]
fn presets_are_evenly_loud_and_leave_headroom() {
    measures(|p, m| {
        let mut wrong = Vec::new();
        if !(-14.0..=-10.0).contains(&m.loudness) {
            wrong.push(format!("{:.1} LUFS", m.loudness));
        }
        if m.peak > -1.0 {
            wrong.push(format!("peak {:.1} dB", m.peak));
        }
        if m.dc > 0.01 {
            wrong.push(format!("DC {:.3}", m.dc));
        }
        // A long gap in a held note is a mistake; a sound that decays is not.
        if p.get("env1_sustain") > Some(0.2) && p.category != "FX" && m.pause < -36.0 {
            wrong.push("falls silent".into());
        }
        wrong
    });
}

#[test]
fn subs_are_there_and_in_the_middle_and_hold_still() {
    measures(|p, m| {
        let mut wrong = Vec::new();
        if p.get("sub_on") != Some(1.0) {
            return wrong;
        }
        // Stepper is a rhythm, the drop hammer falls and the drone swells.
        let moves = matches!(p.name.as_str(), "Stepper" | "Drop Hammer" | "Abyss Drone");
        if m.low.level < -17.5 && !moves {
            wrong.push(format!("only {:.1} dB under 90 Hz", m.low.level));
        }
        if m.low.side > -16.0 {
            wrong.push(format!("sides {:.1} dB under 90 Hz", m.low.side));
        }
        if m.low.sway > 2.0 && !moves {
            wrong.push(format!("the low end sways by {:.1} dB", m.low.sway));
        }
        wrong
    });
}

#[test]
fn wobbles_and_growls_move() {
    measures(|p, m| {
        let least = match p.category.as_str() {
            "Brostep" => 2.0,
            "Classic Dubstep" | "Neuro" if p.name != "Donk" => 1.3,
            "Reese" => 1.0,
            _ => 0.0,
        };
        if m.movement < least { vec![format!("moves by {:.1} dB", m.movement)] } else { Vec::new() }
    });
}

#[test]
fn reeses_are_wide_over_the_split() {
    measures(|p, m| {
        if p.category == "Reese" && m.width < -10.0 { vec![format!("sides {:.1} dB", m.width)] } else { Vec::new() }
    });
}

/// Turning a macro from 0 to 100 % is heard: the difference is at most 26 dB under the sound.
#[test]
fn every_macro_changes_the_sound() {
    report(all_cores(|p| {
        // Two notes that overlap, so glides are heard, and release tails.
        let notes = [(0.0, 1.6, 29), (1.5, 0.9, 36), (2.5, 0.4, 29)].map(|(beat, beats, key)| RenderNote { beat, beats, key, velocity: 0.8 });
        let play = |n: usize, v: f32| {
            let seconds = if p.name == "Lift Off" || p.name == "Black Hole" { 3.0 } else { 1.6 };
            render(&p.clone().with(&format!("macro{n}"), v), SR, &notes, bpm(p), seconds)
        };
        (1..=MACROS)
            .filter(|n| !p.macro_names[n - 1].starts_with("Macro "))
            .filter_map(|n| {
                let (a, b) = (play(n, 0.0), play(n, 1.0));
                let energy = |f: &dyn Fn(f32, f32) -> f32| a.iter().flatten().zip(b.iter().flatten()).map(|(x, y)| f(*x, *y).powi(2)).sum::<f32>();
                let change = 10.0 * (energy(&|x, y| x - y) / energy(&|x, y| x.abs().max(y.abs()))).max(1e-9).log10();
                (change < -26.0).then(|| format!("{} changes only {change:.0} dB", p.macro_names[n - 1]))
            })
            .collect()
    }));
}

/// Whatever the macros and the wheel are turned to, nothing blows up or dies.
#[test]
fn macros_at_their_ends_are_safe() {
    report(all_cores(|p| {
        let mut wrong = Vec::new();
        for v in [0.0, 1.0] {
            let mut p = p.clone();
            for n in 1..=MACROS {
                p.set(&format!("macro{n}"), v);
            }
            let mut e = engine(&p, SR);
            e.transport(140.0, Some(0.0));
            e.mod_wheel(v);
            e.note_on(29, 1.0);
            let (mut l, mut r) = (vec![0.0; 48_000], vec![0.0; 48_000]);
            e.process(&mut l, &mut r);
            let top = loudness::peak(&[l, r]);
            if !(0.02..=1.0).contains(&top) {
                wrong.push(format!("peak {top} with everything at {v}"));
            }
        }
        wrong
    }));
}
