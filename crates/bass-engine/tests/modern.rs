//! The clean sounds against the balance they were designed for: where the energy lies, a sub in
//! the middle, air on the sides, and no spike at the start of a note.

mod common;
#[allow(dead_code)]
#[path = "common/loudness.rs"]
mod loudness;

use bass_engine::{factory_patches, render, Patch, RenderNote};
use common::{spectrum, LINES, SR};

const CATEGORIES: [&str; 3] = ["Neuro Clean", "Growl Clean", "Melodic Clean"];

fn sounds(categories: &[&str]) -> Vec<&'static Patch> {
    factory_patches().iter().filter(|p| categories.contains(&p.category.as_str())).collect()
}

fn on_all<T: Send>(patches: &[&Patch], f: impl Fn(&Patch) -> T + Sync) -> Vec<T> {
    let next = std::sync::atomic::AtomicUsize::new(0);
    let mut done: Vec<(usize, T)> = std::thread::scope(|s| {
        let threads: Vec<_> = (0..4)
            .map(|_| {
                s.spawn(|| {
                    let take = || Some(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)).and_then(|i| Some((i, f(patches.get(i)?))));
                    std::iter::from_fn(take).collect::<Vec<_>>()
                })
            })
            .collect();
        threads.into_iter().flat_map(|t| t.join().unwrap()).collect()
    });
    done.sort_by_key(|d| d.0);
    done.into_iter().map(|d| d.1).collect()
}

/// F-2, two bars at the tempo of the genre.
fn held(p: &Patch) -> [Vec<f32>; 2] {
    let (bpm, key) = match p.category.as_str() {
        "Neuro Clean" => (174.0, 29),
        "Growl Clean" => (140.0, 29),
        _ => (128.0, 53),
    };
    // A stab or a pluck is all start: it is heard as a row of them.
    let short = p.get("env1_sustain") < Some(0.2);
    let notes: Vec<RenderNote> = if short {
        (0..8).map(|i| RenderNote { beat: f64::from(i), beats: 0.5, key, velocity: 0.9 }).collect()
    } else {
        vec![RenderNote { beat: 0.0, beats: 8.0, key, velocity: 0.9 }]
    };
    render(p, SR, &notes, bpm, 8.0 * 60.0 / bpm)
}

/// Power of the whole sound per line, of the middle and of the sides.
struct Power {
    mid: Vec<f64>,
    side: Vec<f64>,
}

impl Power {
    fn of([l, r]: &[Vec<f32>; 2]) -> Self {
        let part = |sign: f32| {
            let x: Vec<f32> = l.iter().zip(r).map(|(a, b)| 0.5 * (a + sign * b)).collect();
            let mut sum = vec![0.0; LINES / 2];
            let mut end = LINES;
            while end <= x.len() {
                sum.iter_mut().zip(spectrum(&x[..end])).for_each(|(s, p)| *s += p);
                end += LINES / 4;
            }
            sum
        };
        Self { mid: part(1.0), side: part(-1.0) }
    }
    fn band(lines: &[f64], from: f64, to: f64) -> f64 {
        let line = |hz: f64| (hz / SR * LINES as f64) as usize;
        lines[line(from)..line(to)].iter().sum()
    }
    /// Against everything, in dB.
    fn share(&self, from: f64, to: f64) -> f64 {
        let of = |from, to| Self::band(&self.mid, from, to) + Self::band(&self.side, from, to);
        10.0 * (of(from, to) / of(15.0, 23_000.0)).log10()
    }
    /// Sides against middle.
    fn width(&self, from: f64, to: f64) -> f64 {
        10.0 * (Self::band(&self.side, from, to) / Self::band(&self.mid, from, to)).max(1e-12).log10()
    }
}

/// Octave thirds over 8 kHz.
const TOPS: [f64; 5] = [8000.0, 10_000.0, 12_500.0, 16_000.0, 20_000.0];

struct Balance {
    sub: f64,
    middle: f64,
    high: f64,
    tops: Vec<f64>,
    side: f64,
    side_low: f64,
    start: f32,
    loudness: f32,
    peak: f32,
}

/// Sounds that are meant to be dark: they may have less of the top than the others.
const DARK: [&str; 2] = ["Low Slide", "Half-Time Growl"];

fn balance(p: &Patch) -> Balance {
    let sound = held(p);
    let power = Power::of(&sound);
    let top = |from: f64, to: f64| {
        let part = |x: &Vec<f32>| x[(from * SR) as usize..(to * SR) as usize].iter().fold(0.0f32, |m, v| m.max(v.abs()));
        loudness::db(part(&sound[0]).max(part(&sound[1])))
    };
    let seconds = sound[0].len() as f64 / SR;
    Balance {
        sub: power.share(40.0, 60.0),
        middle: power.share(300.0, 3000.0),
        high: power.share(5000.0, 8000.0),
        tops: TOPS.windows(2).map(|w| power.share(w[0], w[1])).collect(),
        side: power.width(300.0, 20_000.0),
        side_low: power.width(20.0, 120.0),
        start: top(0.0, 0.06) - top(0.06, seconds),
        loudness: loudness::loudness(&sound),
        peak: loudness::db(loudness::peak(&sound)),
    }
}

fn show(p: &Patch, b: &Balance) {
    let tops: Vec<String> = b.tops.iter().map(|t| format!("{t:.0}")).collect();
    println!(
        "{:<18} sub {:5.1}  mid {:5.1}  5-8k {:5.1}  tops {}  side {:5.1}  side low {:6.1}  start {:4.1}  {:5.1} LUFS  peak {:4.1}",
        p.name, b.sub, b.middle, b.high, tops.join(" "), b.side, b.side_low, b.start, b.loudness, b.peak
    );
}

#[test]
fn the_basses_have_the_balance_they_were_designed_for() {
    let patches = sounds(&CATEGORIES[..2]);
    assert_eq!(patches.len(), 18);
    let mut wrong = Vec::new();
    for (p, b) in patches.iter().zip(on_all(&patches, balance)) {
        show(p, &b);
        let mut check = |what: &str, value: f64, from: f64, to: f64| {
            if !(from..=to).contains(&value) {
                wrong.push(format!("{}: {what} {value:.1} dB, not {from} to {to}", p.name));
            }
        };
        check("the sub has", b.sub, -6.5, -3.5);
        check("300 Hz to 3 kHz have", b.middle, -5.5, -2.5);
        check("5 to 8 kHz have", b.high, if DARK.contains(&p.name.as_str()) { -80.0 } else { -22.0 }, -14.0);
        check("the sides are", b.side, -9.0, -5.0);
        check("under 120 Hz the sides are", b.side_low, -300.0, -50.0);
        check("the start is over the rest by", f64::from(b.start), -60.0, 4.0);
        let above = std::iter::once(b.high).chain(b.tops.iter().copied()).collect::<Vec<_>>();
        if above.windows(2).any(|w| w[1] >= w[0]) {
            wrong.push(format!("{}: the top does not fall: {above:.1?}", p.name));
        }
    }
    assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
}

#[test]
fn every_clean_sound_is_made_as_the_others() {
    let patches = sounds(&CATEGORIES);
    assert_eq!(patches.len(), 24);
    let first = factory_patches().iter().position(|p| p.category == CATEGORIES[0]).unwrap();
    assert_eq!(first, 81, "the sounds there were keep their places");
    for p in &patches {
        assert_eq!(p.get("master_quality"), Some(1.0), "{}", p.name);
        assert!(p.get("master_clip") <= Some(0.25), "{}", p.name);
        assert_eq!(p.macro_names[..5], ["Move", "Talk", "Dirt", "Open", "Width"], "{}", p.name);
        for n in [1, 2] {
            assert!(p.get(&format!("dist{n}_on")) == Some(0.0) || p.get(&format!("dist{n}_kind")) < Some(7.0), "{}: rough", p.name);
        }
        if p.category != "Melodic Clean" {
            assert_ne!(p.get("wobble_lane"), Some(0.0), "{}: no lane", p.name);
            assert_eq!(p.get("squash_catch"), Some(1.0), "{}", p.name);
            assert_eq!(p.get("master_sub_only"), Some(1.0), "{}", p.name);
        }
    }
}

#[test]
fn every_macro_changes_some_band_by_a_decibel() {
    let patches = sounds(&CATEGORIES);
    let wrong: Vec<String> = on_all(&patches, |p| {
        let bands = |n: usize, v: f32| {
            let power = Power::of(&held(&p.clone().with(&format!("macro{n}"), v)));
            (0..18).map(|i| {
                let from = 40.0 * (0.5 * f64::from(i)).exp2();
                let of = |x| 10.0 * (Power::band(x, from, from * 1.414) + 1e-12).log10();
                [of(&power.mid), of(&power.side)]
            }).collect::<Vec<_>>()
        };
        (1..=5).filter_map(|n| {
            let (a, b) = (bands(n, 0.0), bands(n, 1.0));
            let loudest = a.iter().chain(&b).flatten().fold(-120.0f64, |m, v| m.max(*v));
            // Only where there is something to be heard.
            let most = a.iter().flatten().zip(b.iter().flatten()).filter(|(a, b)| a.max(**b) > loudest - 40.0).map(|(a, b)| (a - b).abs()).fold(0.0, f64::max);
            (most < 1.0).then(|| format!("{}: {} changes no band by more than {most:.1} dB", p.name, p.macro_names[n - 1]))
        }).collect::<Vec<_>>()
    }).concat();
    assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
}

/// Finds the numbers in the `Fit` of every sound; run it by hand after changing one.
#[test]
#[ignore = "a tool"]
fn fit() {
    let only = std::env::var("ONLY").unwrap_or_default();
    let patches: Vec<&Patch> = sounds(&CATEGORIES).into_iter().filter(|p| only.split(',').any(|part| p.name.contains(part))).collect();
    let fitted = on_all(&patches, |p| {
        let mut p = p.clone();
        let bass = p.category != "Melodic Clean";
        let turn = |p: &mut Patch, key: &str, by: f64, low: f64, high: f64| {
            let v = f64::from(p.get(key).unwrap());
            p.set(key, (v + by).clamp(low, high) as f32);
        };
        for round in 0..5 {
            let b = balance(&p);
            let ease = if round < 3 { 0.8 } else { 0.5 };
            if bass {
                if !DARK.contains(&p.name.as_str()) {
                    turn(&mut p, "eq_high", ease * (-18.0 - b.high).clamp(-8.0, 8.0), -18.0, 18.0);
                }
                turn(&mut p, "eq_mid", ease * (-4.0 - b.middle).clamp(-4.0, 4.0), -12.0, 12.0);
                let knob = f64::from(p.get("sub_level").unwrap()) * 10f64.powf(ease * (-5.0 - b.sub).clamp(-6.0, 6.0) / 40.0);
                p.set("sub_level", knob.clamp(0.1, 1.0) as f32);
                let width = f64::from(p.get("master_width").unwrap()) * 10f64.powf(ease * (-7.5 - b.side) / 20.0);
                p.set("master_width", width.clamp(0.1, 1.0) as f32);
            }
            // As loud as the others, but for the peaks; a little less loud where that is too much.
            let (louder, room) = (f64::from(-12.5 - b.loudness), f64::from(-1.4 - b.peak).max(f64::from(-13.7 - b.loudness)));
            turn(&mut p, "master_volume", 0.9 * louder.min(room), -40.0, 12.0);
        }
        let v = |k: &str| p.get(k).unwrap();
        let line = format!("Fit {{ sub: {:.2}, mid: {:.1}, high: {:.1}, volume: {:.1}, width: {:.2} }}", v("sub_level"), v("eq_mid"), v("eq_high"), v("master_volume"), v("master_width"));
        (line, balance(&p))
    });
    for (p, (line, b)) in patches.iter().zip(&fitted) {
        show(p, b);
        println!("FIT|{}|{line}", p.name);
    }
}
