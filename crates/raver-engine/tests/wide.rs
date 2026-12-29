//! The group "Hard & Wide": clean, wide, smooth at the top, out of the way of the kick.

mod common;
#[path = "common/spectrum.rs"]
mod spectrum;

use common::*;
use raver_engine::matrix::{SOURCES, TARGETS};
use raver_engine::params::{self, slot, SLOTS};
use raver_engine::{presets, render, Patch, RenderNote};
use spectrum::{band, not_of_the_note, power, ratio_db};
use std::sync::LazyLock;

fn sounds() -> Vec<&'static presets::Preset> {
    presets::factory().iter().filter(|p| p.patch.group == "Hard & Wide").collect()
}

/// Basses: they are to have a bottom and to stand in the middle.
const LOW: [&str; 2] = ["Acid Clean", "Offbeat Saw Bass"];
/// Dark by nature: a filter at 3 kHz, a sine, a band around 2 kHz.
const DARK: [&str; 3] = ["Euphoric Pad", "Siren Clean", "Festival Pluck"];

struct Heard {
    name: &'static str,
    loudness: f32,
    peak: f32,
    /// dB against the whole.
    bottom: f64,
    top: [f64; 4],
    /// The sides against the middle over 500 Hz and under 150 Hz.
    side: f64,
    low_side: f64,
    /// What mono costs.
    mono: f64,
}

static HEARD: LazyLock<Vec<Heard>> = LazyLock::new(|| {
    let hear = |p: &&'static presets::Preset| {
        let sound = render(&p.patch, SR, &p.phrase.notes(), p.phrase.bpm, p.phrase.seconds());
        // Every note begins its waves elsewhere and is a little wider or narrower for it: four times around.
        let again = |i: usize| p.phrase.notes().into_iter().map(move |n| RenderNote { beat: n.beat + i as f64 * p.phrase.beats, ..n });
        let notes: Vec<RenderNote> = (0..4).flat_map(again).collect();
        let [l, r] = &render(&p.patch, SR, &notes, p.phrase.bpm, 4.0 * p.phrase.seconds());
        let half = |sign: f32| -> Vec<f32> { l.iter().zip(r).map(|(l, r)| 0.5 * (l + sign * r)).collect() };
        let (m, s) = (power(&half(1.0), 8192), power(&half(-1.0), 8192));
        let both = |from, to| band(&m, from, to) + band(&s, from, to);
        let all = both(20.0, 22_000.0);
        let share = |from, to| ratio_db(both(from, to), all);
        Heard {
            name: &p.patch.name,
            loudness: loudness::loudness(&sound),
            peak: db(loudness::peak(&sound)),
            bottom: share(20.0, 150.0),
            top: [share(5000.0, 8000.0), share(8000.0, 12_000.0), share(12_000.0, 16_000.0), share(16_000.0, 20_000.0)],
            side: ratio_db(band(&s, 500.0, 20_000.0), band(&m, 500.0, 20_000.0)),
            low_side: ratio_db(band(&s, 20.0, 150.0), all),
            mono: ratio_db(band(&m, 20.0, 20_000.0), all),
        }
    };
    let all: Vec<Heard> = sounds().iter().map(hear).collect();
    for h in &all {
        println!(
            "{:<18} {:>6.1} LUFS {:>5.1} dB | <150 {:>6.1} | 5k {:>5.1} 8k {:>5.1} 12k {:>5.1} 16k {:>5.1} | side {:>5.1} low {:>6.1} | mono {:>5.1}",
            h.name, h.loudness, h.peak, h.bottom, h.top[0], h.top[1], h.top[2], h.top[3], h.side, h.low_side, h.mono
        );
    }
    all
});

fn check(what: &str, wrong: impl Fn(&Heard) -> bool) {
    let names: Vec<&str> = HEARD.iter().filter(|h| wrong(h)).map(|h| h.name).collect();
    assert!(names.is_empty(), "{what}: {names:?}");
}

/// The same waves, filter and drive standing still on one pitch, so that everything of the note lies on its multiples.
fn still(patch: &Patch) -> Patch {
    let mut p = patch.clone();
    for at in (0..SLOTS).map(params::slot) {
        // What goes by the key stands still by itself.
        if SOURCES[p.values[at + slot::SOURCE] as usize] != "Key" {
            p.values[at + slot::AMOUNT] = 0.0;
        }
    }
    for (key, value) in [("unison", 1.0), ("drift", 0.0), ("pitch_start", 0.0), ("tune", 0.0), ("chord", 0.0), ("volume", -12.0)] {
        p = p.with(key, value);
    }
    for n in 1..=3 {
        p = p.with(&format!("env{n}_sustain"), 1.0).with(&format!("osc{n}_fine"), 0.0);
    }
    // A sweep of the synced wave stands at its end.
    let ends = (0..SLOTS).map(|n| params::slot(n)).find(|at| TARGETS[patch.values[at + slot::TARGET] as usize] == "Osc 2 pitch");
    if ends.is_some() {
        p = p.with("osc2_octave", 1.0).with("osc2_semi", 7.0);
    }
    p
}

#[test]
fn a_saw_clipped_clean_by_24_db_has_no_grit_even_on_high_notes() {
    let patch = |place: &str, quality: &str| {
        let saw = Patch::init().with("drift", 0.0).pick("filter", "Off").pick("dist", "Hard clip").with("dist_drive", 24.0);
        saw.pick("dist_place", place).pick("dist_quality", quality)
    };
    let mut wrong = false;
    for key in [36u8, 48, 60, 72, 84] {
        for place in ["Each note", "Together"] {
            let grit = |quality| not_of_the_note(&hold(&patch(place, quality), &[key], 1.6)[8000..], hz(f64::from(key)));
            let (classic, clean) = (grit("Classic"), grit("Clean"));
            println!("key {key}, {place}: classic {classic:.1} dB, clean {clean:.1} dB");
            wrong |= !(clean < -80.0 && clean < classic - 20.0);
        }
    }
    assert!(!wrong);
}

#[test]
fn the_new_sounds_have_nothing_between_their_partials_on_high_notes() {
    let mut wrong = Vec::new();
    for p in sounds() {
        let grit = [72u8, 84, 91].map(|key| not_of_the_note(&hold(&still(&p.patch), &[key], 1.6)[8000..], hz(f64::from(key))));
        println!("{:<18} {:.1} {:.1} {:.1} dB", p.patch.name, grit[0], grit[1], grit[2]);
        if grit.iter().any(|db| *db > -75.0) {
            wrong.push(&p.patch.name);
        }
    }
    assert!(wrong.is_empty(), "{wrong:?}");
}

#[test]
fn the_top_is_open_but_falls_all_the_way() {
    let bright = |h: &Heard| !LOW.contains(&h.name) && !DARK.contains(&h.name);
    check("8 to 12 kHz", |h| bright(h) && !(-18.0..=-12.0).contains(&h.top[1]));
    check("nothing is brighter than that", |h| h.top[1] > -12.0);
    check("falls", |h| h.top.windows(2).any(|w| w[1] > w[0]) || h.top[3] > h.top[1] - 5.0);
}

#[test]
fn they_leave_the_kick_alone_and_are_wide_only_over_it() {
    check("under 150 Hz", |h| !LOW.contains(&h.name) && h.bottom > -35.0);
    check("sides under 150 Hz", |h| h.low_side > -35.0);
    check("sides over 500 Hz", |h| !LOW.contains(&h.name) && !(-7.0..=-4.0).contains(&h.side));
    check("mono", |h| h.mono < -3.0);
}

#[test]
fn they_are_alike_in_loudness() {
    let of = |f: fn(f32, f32) -> f32, from| HEARD.iter().map(|h| h.loudness).fold(from, f);
    let (low, high) = (of(f32::min, 0.0), of(f32::max, -99.0));
    assert!(high - low < 3.0, "{low:.1} to {high:.1} LUFS");
}
