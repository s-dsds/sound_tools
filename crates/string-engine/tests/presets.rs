//! Every factory preset of the four instruments, in every take, against the promises of the banks: evenly loud, clean,
//! over when it is over, and with patterns that play. Rendered on all cores, so it takes half a minute.
//! `examples/preset-check` prints the numbers behind it.

mod common;
use common::*;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::OnceLock;
use string_engine::render::engine;
use string_engine::{factory_patches, factory_takes, render, Kind, Patch, RenderNote};

/// Where one key (guitars: one chord) at velocity 0.8 should be, loudest 0.4 s, and how far off it may be.
const LOUD: f64 = -18.0;
const OFF: f64 = 1.5;
/// A plucked double bass has peaks, and they are what makes it real: rather a little quieter than shaved off.
const LOUD_UPRIGHT: std::ops::RangeInclusive<f64> = -19.5..=-17.0;
/// What a knock on the box has to reach: it is nothing but a peak.
const LOUD_KNOCK: f64 = -23.5;
/// How much less it may be through the pickup, now that no room holds it up.
const LESS_PICKUP: f64 = 1.5;
/// The most the clipper may have to do on such a one, but for those that are dirty by design and the first
/// round's take, where it was all that stood between a pickup and the ceiling.
const CLIP_UPRIGHT: f32 = 0.3;
const DIRTY: [&str; 6] = ["Dusty Loop", "Half-Time Crawl", "Night Bus Roller", "Splinter", "Dusty Crate", "Valve Upright"];
/// Where the clean sounds are instead: nothing holds their peaks, so a hard stroke says how loud they can be.
const LOUD_CLEAN: [(&str, f64); 8] = [
    ("Slap and Pop", -23.0), ("Evening Slap", -20.0), ("Sixteenth Mutes", -19.0), ("Single Note Funk", -25.5), ("Clean Talk", -26.5),
    ("Sixteenth Clean", -24.5), ("Clean Rhythm", -23.0), ("Ska Clean", -26.2),
];
/// Bass guitar that is meant to be felt more than heard.
const SUBS: [&str; 4] = ["Steppers March", "Half-Speed Pressure", "Heavyweight", "Pressure Only"];
/// How much of any other is between 250 and 1000 Hz, against all of it: what one follows on a small radio.
const MIDDLE: f64 = -26.0;
/// The same for one played with the soft of the thumb and foam under the strings.
const MIDDLE_FOAM: f64 = -28.5;
/// In the round take the second and third partial are what carries the tune: how much there is from 100 Hz on.
const MIDDLE_ROUND: f64 = -11.0;
/// Peaks of anything that was tried.
const PEAK: f64 = -3.0;
/// The tempo patterns are tried at: only their notes count here, so it may be fast, but a
/// bow needs a moment to make a string speak.
const FAST: f64 = 360.0;
/// The tempo of everything else, the one `preset-check` measures at: slow, where sweeps and echoes take longest.
const SLOW: f64 = 60.0;

/// In all takes, without the first of each, which is the instrument as it is.
fn presets() -> Vec<&'static Patch> {
    Kind::INSTRUMENTS.into_iter().flat_map(factory_takes).flat_map(|take| &take[1..]).collect()
}

/// Where a sound should be.
fn loud(p: &Patch) -> f64 {
    LOUD_CLEAN.iter().find(|(name, _)| *name == p.name || *name == p.category).map_or(LOUD, |c| c.1)
}

fn take(p: &Patch) -> &'static str {
    p.kind.takes()[usize::from(p.take)].key
}

struct Tried {
    note: f64,
    peak: f64,
    finite: bool,
    /// Seconds from the last key up until the engine rests.
    rests: Option<f64>,
    /// Slot and loudness of every pattern there is.
    slots: Vec<(usize, f64)>,
}

fn attempt(p: &Patch) -> Tried {
    let keys = keys(p.kind);
    let still = p.clone().with("groove_on", 0.0);
    // Long enough for a slow sweep to come round, as the loudest moment is the one that counts.
    let note = render(&still, SR, &notes(keys, 0.1, 1.2, 0.8), SLOW, 1.4);
    // Hard, and then the end of it.
    let mut e = engine(&still, SR);
    e.transport(SLOW, Some(0.0));
    keys.iter().for_each(|k| e.note_on(*k, 1.0));
    let hard = run(&mut e, 0.4);
    keys.iter().for_each(|k| e.note_off(*k));
    let rests = until_idle(&mut e, 30.0);
    let mut sounds = vec![];
    let slots = (0..p.grooves.len()).filter(|i| !p.grooves[*i].is_empty()).map(|i| {
        let playing = p.clone().with("groove_on", 1.0).with("groove_slot", i as f32);
        // One bar is enough to hear that a pattern plays; nobody waits longer than that for a first note.
        let beats = 4.0;
        let held: Vec<RenderNote> = notes(keys, 0.0, beats, 0.8);
        let x = render(&playing, SR, &held, FAST, beats * 60.0 / FAST);
        let loud = loudness(&x);
        sounds.push(x);
        (i, loud)
    });
    let slots: Vec<_> = slots.collect();
    let loud = loudness(&note);
    sounds.extend([note, hard]);
    let all = || sounds.iter().flatten();
    Tried {
        note: loud,
        peak: db(all().map(|x| peak(x)).fold(0.0, f64::max)),
        finite: all().flatten().all(|v| v.is_finite()),
        rests,
        slots,
    }
}

/// All presets with what came of them, tried once for all tests.
fn tried() -> &'static [(&'static Patch, Tried)] {
    static ALL: OnceLock<Vec<(&'static Patch, Tried)>> = OnceLock::new();
    ALL.get_or_init(|| {
        let (all, next) = (presets(), AtomicUsize::new(0));
        let mut done: Vec<(usize, Tried)> = std::thread::scope(|s| {
            let work = || {
                let take = || Some(next.fetch_add(1, Ordering::Relaxed)).and_then(|i| Some((i, attempt(all.get(i)?))));
                std::iter::from_fn(take).collect::<Vec<_>>()
            };
            // As many as the tests may have, when somebody says so.
            let told = std::env::var("RUST_TEST_THREADS").ok().and_then(|n| n.parse().ok());
            let count = told.unwrap_or_else(|| std::thread::available_parallelism().map_or(4, |n| n.get()));
            let threads: Vec<_> = (0..count.max(1)).map(|_| s.spawn(work)).collect();
            threads.into_iter().flat_map(|t| t.join().unwrap()).collect()
        });
        done.sort_by_key(|d| d.0);
        all.into_iter().zip(done).map(|(p, d)| (p, d.1)).collect()
    })
}

/// Fails with everything that is wrong with any preset, not just the first thing.
fn check(wrong: impl Fn(&Patch, &Tried) -> Option<String>) {
    let lines: Vec<String> =
        tried().iter().filter_map(|(p, t)| wrong(p, t).map(|w| format!("{} {} ({}): {w}", p.kind.name(), p.name, take(p)))).collect();
    assert!(lines.is_empty(), "{} presets:\n{}", lines.len(), lines.join("\n"));
}

#[test]
fn presets_are_evenly_loud() {
    check(|p, t| {
        let less = if take(p) == "pickup" { LESS_PICKUP } else { 0.0 };
        let good = match p.kind {
            Kind::Upright if p.get("play_style") == p.clone().pick("play_style", "Knock").get("play_style") => LOUD_KNOCK - less..=-17.0,
            Kind::Upright => LOUD_UPRIGHT.start() - less..=*LOUD_UPRIGHT.end(),
            _ => loud(p) - OFF..=loud(p) + OFF,
        };
        (!good.contains(&t.note)).then(|| format!("a note is at {:.1} LUFS, not within {good:?}", t.note))
    });
    // The instruments as they are, against each other: one changes them in the middle of a song.
    let inits: Vec<f64> = Kind::INSTRUMENTS.into_iter().flat_map(factory_takes).map(|take| attempt(&take[0]).note).collect();
    let (low, high) = inits.iter().fold((f64::MAX, f64::MIN), |(low, high), x| (low.min(*x), high.max(*x)));
    // Guitars are measured with their short chop: a strum is 2 dB more.
    assert!(high - low < 2.5, "the four alone, take by take: {inits:.1?} LUFS");
}

#[test]
fn the_peaks_of_a_double_bass_are_left_alone() {
    check(|p, _| {
        let clip = p.get("master_clip").unwrap();
        let mild = p.kind == Kind::Upright && take(p) != "pickup";
        (mild && !DIRTY.contains(&p.name.as_str()) && clip > CLIP_UPRIGHT).then(|| format!("clipped {clip}"))
    });
}

#[test]
fn a_roots_bass_is_followed_on_a_small_radio() {
    let wrong = |p: &Patch| {
        let (from, least) = match (take(p), p.name.as_str()) {
            ("round", _) => (100.0, MIDDLE_ROUND),
            _ if p.category == "Version" || p.name == "Foam and Thumb" => (250.0, MIDDLE_FOAM),
            _ => (250.0, MIDDLE),
        };
        let middle = |x: &[Vec<f32>; 2]| between(x, from, 1000.0) - between(x, 25.0, 16_000.0);
        let playing = p.clone().with("groove_on", 1.0).with("groove_slot", 0.0);
        let line = middle(&render(&playing, SR, &notes(keys(p.kind), 0.0, 8.0, 0.8), 80.0, 6.0));
        let still = p.clone().with("groove_on", 0.0);
        // A long low note has less of it.
        let note = middle(&render(&still, SR, &notes(keys(p.kind), 0.1, 1.2, 0.8), SLOW, 1.4));
        let good = line >= least && note >= least - 2.5;
        (!good).then(|| format!("{} ({}): a line has {line:.1} dB between {from} and 1000 Hz, a note {note:.1}", p.name, take(p)))
    };
    let all = factory_takes(Kind::Roots).iter().flatten().filter(|p| !SUBS.contains(&p.name.as_str()));
    let lines: Vec<String> = all.filter_map(wrong).collect();
    assert!(lines.is_empty(), "{lines:#?}");
}

#[test]
fn nothing_breaks_and_nothing_hits_the_ceiling() {
    check(|_, t| (!t.finite).then(|| "not a number".into()));
    check(|_, t| (t.peak > PEAK).then(|| format!("peaks at {:.1} dB", t.peak)));
}

#[test]
fn every_tail_ends() {
    check(|_, t| t.rests.is_none_or(|s| s > 12.0).then(|| format!("busy for {:?} s after the key is up", t.rests)));
}

#[test]
fn every_preset_has_patterns_and_all_of_them_are_heard() {
    check(|_, t| (t.slots.len() < 3).then(|| format!("only {} patterns", t.slots.len())));
    check(|_, t| {
        // A gap would be a dead button between two that work.
        let gap = t.slots.iter().enumerate().any(|(i, s)| s.0 != i);
        gap.then(|| "an empty slot between two patterns".into())
    });
    check(|p, t| {
        let quiet: Vec<_> = t.slots.iter().filter(|s| s.1 < loud(p) - 9.0).collect();
        let named = |(i, v): &&(usize, f64)| format!("{:?} is at {v:.1} LUFS", p.grooves[*i].name());
        (!quiet.is_empty()).then(|| quiet.iter().map(named).collect::<Vec<_>>().join(", "))
    });
}

#[test]
fn presets_that_play_by_themselves_are_in_grooves() {
    for kind in Kind::INSTRUMENTS {
        let all = &factory_patches(kind)[1..];
        for p in all {
            assert_eq!(p.get("groove_on") == Some(1.0), p.category == "Grooves", "{kind:?} {}", p.name);
        }
        let count = all.iter().filter(|p| p.category == "Grooves").count();
        assert!((4..=9).contains(&count), "{kind:?} has {count} presets that play by themselves");
    }
}

#[test]
fn categories_are_in_one_piece() {
    for kind in Kind::INSTRUMENTS {
        let mut seen: Vec<&str> = Vec::new();
        for p in &factory_patches(kind)[1..] {
            if seen.last() != Some(&p.category.as_str()) {
                assert!(!seen.contains(&p.category.as_str()), "{kind:?}: {} is away from the rest of {}", p.name, p.category);
                seen.push(&p.category);
            }
        }
    }
}
