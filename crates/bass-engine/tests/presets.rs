//! Every factory preset against the promises of the bank: evenly loud, clean at the bottom, all
//! macros alive, basses dry. Rendered on all cores, so the whole bank takes a few seconds.

#[path = "common/loudness.rs"]
mod loudness;
#[path = "common/tight.rs"]
mod tight;

use bass_engine::params::{index_of, table};
use bass_engine::patch::{Source, TableRef, MACROS, SLOTS};
use bass_engine::render::engine;
use bass_engine::{factory_patches, render, Patch, RenderNote};
use loudness::Sound;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::OnceLock;

const SR: f64 = 48_000.0;
const CATEGORIES: [(&str, usize); 11] = [
    ("Sub & Roller", 10), ("Reese", 9), ("Neuro", 9), ("Jump-Up", 5), ("Classic Dubstep", 12), ("Brostep", 14), ("Lead & Stab", 8), ("FX", 8),
    ("Neuro Clean", 8), ("Growl Clean", 10), ("Melodic Clean", 6),
];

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

/// The drum and bass half of the bank.
fn dnb(p: &Patch) -> bool {
    matches!(p.category.as_str(), "Sub & Roller" | "Reese" | "Neuro" | "Jump-Up")
}

fn bpm(p: &Patch) -> f64 {
    if dnb(p) { 174.0 } else { 140.0 }
}

/// F1, held for two bars, or four when it is about one long gesture.
fn held(p: &Patch) -> Sound {
    let beats = if p.category == "FX" { 16.0 } else { 8.0 };
    // Those for chords and tunes are measured where chords and tunes are.
    let key = if p.category == "Melodic Clean" { 53 } else { 29 };
    render(p, SR, &[RenderNote { beat: 0.0, beats, key, velocity: 0.9 }], bpm(p), beats * 60.0 / bpm(p))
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
        // One hit of the stab alone in two bars; a row of them has -13 (tests/modern.rs).
        let least = if p.name == "Steel Stab" { -14.5 } else { -14.0 };
        if !(least..=-10.0).contains(&m.loudness) {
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
        // The clean ones have less, by design: tests/modern.rs says how much of the whole. The stab dies away.
        let least = if p.category.ends_with("Clean") { -22.0 } else { -17.5 };
        let moves = moves || p.name == "Steel Stab";
        if m.low.level < least && !moves {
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
            "Classic Dubstep" | "Neuro" | "Jump-Up" if p.name != "Donk" => 1.3,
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

/// Drums at 174 leave little room: a bass holds its fundamental, starts and stops at once, keeps its
/// lows in the middle, is heard on a small speaker, and moves with the bar.
#[test]
fn drum_and_bass_sits_under_the_drums() {
    report(all_cores(|p| {
        let mut wrong = Vec::new();
        if !dnb(p) {
            return wrong;
        }
        let t = tight::measure(p);
        // Two that die away like a drum, one that rests, one that lives in its echoes.
        let boom = matches!(p.name.as_str(), "Jungle Drop" | "Long Boom");
        if t.sub_range > 2.0 && !boom && p.name != "Stepper" {
            wrong.push(format!("the fundamental moves by {:.1} dB", t.sub_range));
        }
        if t.attack > 16.0 {
            wrong.push(format!("takes {:.0} ms to start", t.attack));
        }
        if t.release > 110.0 && !boom && p.name != "Dub Weight" {
            wrong.push(format!("rings for {:.0} ms", t.release));
        }
        if t.alike[0] < 0.95 || t.alike[1] < 0.8 {
            wrong.push(format!("{:.2} and {:.2} alike left and right under 200 Hz", t.alike[0], t.alike[1]));
        }
        if p.category != "Sub & Roller" && t.small_speaker < -13.0 {
            wrong.push(format!("{:.1} dB on a small speaker", t.small_speaker));
        }
        if p.category == "Neuro" && t.in_time < 0.5 {
            wrong.push(format!("moves past the bar: {:.2}", t.in_time));
        }
        wrong
    }));
}

/// A bass is dry. Above it there may be a room, but never under 200 Hz.
#[test]
fn reverb_stays_out_of_the_basses() {
    report(all_cores(|p| {
        let mut wrong = Vec::new();
        if p.get("reverb_on") != Some(1.0) {
            return wrong;
        }
        let bass = dnb(p) || matches!(p.category.as_str(), "Classic Dubstep" | "Brostep");
        // Quiet enough not to touch the clipper, so that the difference is the reverb alone.
        let quiet = p.clone().with("master_clip", 0.0).with("master_volume", p.get("master_volume").unwrap() - 12.0);
        let notes = [(0.0, 0.9, 29), (1.5, 0.9, 32)].map(|(beat, beats, key)| RenderNote { beat, beats, key, velocity: 0.9 });
        let play = |p: &Patch| render(p, SR, &notes, bpm(p), 1.6);
        let (wet, dry) = (play(&quiet), play(&quiet.clone().with("reverb_on", 0.0)));
        let room: Sound = std::array::from_fn(|i| wet[i].iter().zip(&dry[i]).map(|(a, b)| a - b).collect());
        let added = |power: fn(&Sound) -> f32| loudness::db(power(&room)) - loudness::db(power(&dry));
        let (high, low) = (added(loudness::power_over_200), added(loudness::power_under_200));
        if bass && high > -20.0 {
            wrong.push(format!("reverb {high:.0} dB over 200 Hz"));
        }
        if low > -20.0 {
            wrong.push(format!("reverb {low:.0} dB under 200 Hz"));
        }
        wrong
    }));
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
