//! Measures what can be measured of the four instruments: loudness, lows, attack, length and colour
//! of every style, dynamics.
//! `cargo run --release -p string-engine --example instrument-probe -- [ladder | hand] [instrument] [key=value ...]`

mod common;
use common::*;
use string_engine::{render, Kind, Patch, RenderNote};
use string_model::analysis::{centroid, tone};

/// Plays at 0.5 s and lets go `held` seconds later.
fn take(patch: &Patch, style_key: Option<u8>, keys: &[u8], velocity: f32, held: f64, seconds: f64) -> [Vec<f32>; 2] {
    let mut all = Vec::new();
    all.extend(style_key.map(|k| RenderNote::new(0.5, 2.0 * held + 0.2, k, 1.0)));
    all.extend(notes(keys, 1.0, 2.0 * held, velocity));
    render(patch, SR, &all, 120.0, 0.5 + seconds)
}

/// Seconds after 0.5 s at which the sound (2 ms windows) first is within 20 dB of its peak, at its peak,
/// and for the last time within 20 and 40 dB of it.
fn times(x: &[f32]) -> (f64, f64, f64, f64) {
    let w = 96;
    let env: Vec<f64> = part(x, 0.5, 60.0).chunks(w).map(peak).collect();
    let top = env.iter().cloned().fold(1e-9, f64::max);
    let at = |i: usize| i as f64 * w as f64 / SR;
    let first = env.iter().position(|e| *e > 0.1 * top).unwrap_or(0);
    let best = env.iter().position(|e| *e >= top).unwrap_or(0);
    let last = |down: f64| at(env.iter().rposition(|e| *e > down * top).unwrap_or(0) + 1);
    (at(first), at(best), last(0.1), last(0.01))
}

/// The instrument straight from its cable, without anything of the rig.
fn bare(patch: &Patch) -> Patch {
    let mut raw = patch.clone().with("amp_on", 0.0).with("comp_on", 0.0).with("room_mix", 0.0).with("master_clip", 0.0);
    raw = raw.pick("amp_cab", "Off").with("amp_direct", 0.0);
    match patch.kind {
        Kind::Upright | Kind::Dubwise => {}
        Kind::Roots => _ = raw.set("master_weight", 0.0).set("pickup_hum", 0.0),
        Kind::Wacka => _ = raw.set("wah_on", 0.0).set("pickup_hum", 0.0),
        Kind::Offbeat => _ = raw.set("spring_on", 0.0).set("pickup_hum", 0.0),
    }
    raw
}

/// Partials of one note, soon after it is struck and later: raw from the string, then with the rig.
fn ladder(patch: &Patch, key: u8) {
    let kind = patch.kind;
    let mut raw = bare(patch);
    if kind.is_guitar() {
        raw.set("play_style", 1.0);
    }
    let mut full = patch.clone();
    if kind.is_guitar() {
        full.set("play_style", 1.0);
    }
    let hz = 440.0 * 2f64.powf((f64::from(key) - 69.0) / 12.0);
    for (what, patch) in [("string", &raw), ("rig", &full)] {
        let m = mono(&take(patch, None, &[key], 0.78, 1.5, 2.0));
        for (from, len) in [(0.51, 0.09f64), (0.6, 0.2), (1.0, 0.4)] {
            let p: Vec<f64> = (1..=16).map(|n| db(tone(&m, SR, hz * f64::from(n), frame(from), frame(len.max(4.0 / hz))).0)).collect();
            let line: String = p.iter().map(|p| format!("{p:5.0}")).collect();
            println!("{:7} {key} {what:6} {:4.0}-{:4.0} ms {line}", kind.key(), (from - 0.5) * 1e3, (from - 0.5 + len) * 1e3);
        }
        let bands: String = [(20.0, 200.0), (200.0, 500.0), (500.0, 1000.0), (1000.0, 2000.0), (2000.0, 4000.0), (4000.0, 8000.0)]
            .iter()
            .map(|(a, b)| format!("{:6.0}", string_model::analysis::band_db(&m, SR, frame(0.498), 4096, *a, *b)))
            .collect();
        println!("          first 85 ms, dB in <200 <500 <1k <2k <4k <8k: {bands}");
    }
}

fn hardest(kind: Kind) -> &'static str {
    match kind {
        Kind::Upright | Kind::Dubwise => "slap",
        Kind::Offbeat => "splash",
        Kind::Wacka => "chuck",
        Kind::Roots | Kind::Dubwise => "drop",
    }
}

/// How bright the first 85 ms are: dB above 400 Hz (guitars 1500) against those below.
fn bright(kind: Kind, m: &[f32]) -> f64 {
    let split = if kind.is_guitar() { 1500.0 } else { 400.0 };
    let band = |a, b| string_model::analysis::band_db(m, SR, frame(0.498), 4096, a, b);
    band(split, 12_000.0) - band(20.0, split)
}

/// How far strings swing on the display, in telemetry's measure, right after a stroke and 1 s later.
fn swings(patch: &Patch) {
    let kind = patch.kind;
    let hardest = common::style(kind, if kind.is_guitar() { "strum" } else if kind == Kind::Upright { "dig" } else { "finger" });
    for (what, style, v) in [("usual", if kind.is_guitar() { 1.0 } else { 0.0 }, 0.78), ("hard", hardest, 1.0)] {
        for up in [0u8, 12] {
            let mut e = string_engine::render::engine(&patch.clone().with("play_style", style), SR);
            keys(kind).iter().for_each(|k| e.note_on(k + up, v));
            let mut most = [0.0f32; 2];
            let (mut l, mut r) = ([0.0; 128], [0.0; 128]);
            for block in 0..400 {
                e.process(&mut l, &mut r);
                let now = e.telemetry().strings.iter().map(|s| s.level).fold(0.0, f32::max);
                if block < 40 || block >= 375 {
                    most[usize::from(block >= 375)] = most[usize::from(block >= 375)].max(now);
                }
            }
            print!("  {what} +{up}: {:.2} then {:.2}", most[0], most[1]);
        }
    }
    println!("   swings of strings, as shown");
    let single = patch.clone().with("play_style", if kind.is_guitar() { 1.0 } else { 0.0 });
    print!("rings for (s to -60 dB):");
    for key in kind.tuning().iter().flat_map(|k| [*k, k + 7]) {
        let m = mono(&render(&single, SR, &[RenderNote::new(1.0, 9.0, key, 0.78)], 120.0, 3.0));
        let level = |t: f64| db(rms(part(&m, t, t + 0.2)));
        print!(" {key}: {:.1}", 60.0 / (level(0.6) - level(1.6)).max(0.1));
    }
    println!();
}

/// The left hand: notes that are hammered, pulled off and slid to against plucked ones, and chords
/// whose keys come one after the other against those that come at once.
fn left_hand(patch: &Patch) {
    let kind = patch.kind;
    let patch = &patch.clone().with("play_human", 0.0).with("play_style", if kind.is_guitar() { 1.0 } else { 0.0 });
    let low = if kind.is_guitar() { 57 } else { 35 };
    let level = |x: &[Vec<f32>; 2], at: f64| {
        let m = mono(x);
        let split = if kind.is_guitar() { 1500.0 } else { 400.0 };
        let band = |a, b| string_model::analysis::band_db(&m, SR, frame(at - 0.002), 4096, a, b);
        format!("{:5.1} dB, highs {:4.0}", db(rms(part(&m, at, at + 0.12))), band(split, 12_000.0) - band(20.0, split))
    };
    for (what, legato, to) in [("hammered", 1.0, 2u8), ("pulled", 1.0, 0), ("slid", 2.0, 2)] {
        let from = low + 2 - to;
        let two = [RenderNote::new(1.0, 1.3, from, 0.78), RenderNote::new(2.0, 1.0, low + to, 0.78)];
        let joined = render(&patch.clone().with("play_legato", legato).with("play_slide", 60.0), SR, &two, 120.0, 2.0);
        let plucked = render(patch, SR, &[RenderNote::new(2.0, 1.0, low + to, 0.78)], 120.0, 2.0);
        println!("{what:9} {}   plucked {}", level(&joined, 1.0), level(&plucked, 1.0));
    }
    if !kind.is_guitar() {
        return;
    }
    let keys = keys(kind);
    let chord = |apart: f64| {
        let at = |i: usize| 1.0 + 2.0 * apart * i as f64;
        let notes: Vec<_> = keys.iter().enumerate().map(|(i, k)| RenderNote::new(at(i), 2.0, *k, 0.78)).collect();
        render(patch, SR, &notes, 120.0, 1.2)
    };
    let whole = mono(&chord(0.0));
    for apart in [0.002, 0.004, 0.007, 0.012, 0.02] {
        let m = mono(&chord(apart));
        // What the ear would take for a blip: short bursts of highs that the whole chord has not.
        let worst = (0..24).map(|i| {
            let at = frame(0.5 + 0.005 * f64::from(i));
            let high = |m: &[f32]| string_model::analysis::band_db(m, SR, at, 512, 3000.0, 16_000.0);
            (high(&m) - high(&whole), 5 * i)
        });
        let (more, at) = worst.fold((-99.0, 0), |a, b| if b.0 > a.0 { b } else { a });
        let level = |m: &[f32]| db(rms(part(m, 0.52, 0.7)));
        println!("keys {:4.0} ms apart: {more:5.1} dB more highs at {at} ms, {:5.1} dB louder", apart * 1e3, level(&m) - level(&whole));
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let sets: Vec<(&str, f32)> = args.iter().filter_map(|a| a.split_once('=')).filter_map(|(k, v)| Some((k, v.parse().ok()?))).collect();
    let ladders = args.iter().any(|a| a == "ladder");
    let only: Vec<&String> = args.iter().filter(|a| !a.contains('=') && *a != "ladder" && *a != "hand").collect();
    for kind in Kind::INSTRUMENTS.into_iter().filter(|k| only.is_empty() || only.iter().any(|o| *o == k.key())) {
        let patch = sets.iter().fold(Patch::init(kind), |p, (k, v)| p.with(k, *v));
        let hum = if kind == Kind::Upright { patch.clone() } else { patch.clone().with("pickup_hum", 0.0) };
        let keys = keys(kind);
        if ladders {
            println!();
            let single: &[u8] = if kind.is_guitar() { &[57, 69] } else { &[33, 31, 45] };
            single.iter().for_each(|k| ladder(&patch, *k));
            continue;
        }
        println!("\n{} {}", kind.name(), "=".repeat(60));
        if args.iter().any(|a| a == "hand") {
            swings(&patch);
            left_hand(&patch);
            continue;
        }
        println!("style      peak dB  LUFS   20dB  peak@ -20dB -40dB ms | centroid 0-20ms 30-200 highs | first 5 partials 0.2-0.6 s");
        for (_, name, key) in style_keys(kind) {
            let x = take(&hum, Some(key), keys, 0.78, 1.2, 3.0);
            let m = mono(&x);
            let (first, best, soft, last) = times(&m);
            let hz = 440.0 * 2f64.powf((f64::from(keys[0]) - 69.0) / 12.0);
            let partials: Vec<f64> = (1..=5).map(|n| db(tone(&m, SR, hz * f64::from(n), frame(0.7), frame(0.4)).0)).collect();
            let top = partials.iter().cloned().fold(-200.0, f64::max);
            println!(
                "{name:9} {:7.1} {:6.1} {:5.1} {:5.0} {:5.0} {:5.0}    | {:6.0} {:6.0} {:5.0} | {}",
                db(peak(&x[0]).max(peak(&x[1]))),
                loudness(&x),
                first * 1e3,
                best * 1e3,
                soft * 1e3,
                last * 1e3,
                centroid(&m, SR, frame(0.5), 1024),
                centroid(&m, SR, frame(0.53), 8192),
                bright(kind, &m),
                partials.iter().map(|p| format!("{:5.0}", p - top)).collect::<String>()
            );
        }
        // Before the trims of the engine, so as to set them.
        let trim = string_engine::master::trim(kind);
        print!("on the cable, peaks of finger or strum at 0.78, dig or chuck at 1: ");
        let wire = bare(&patch).with("master_volume", -20.0);
        for (style, v) in [(if kind.is_guitar() { "strum" } else { "finger" }, 0.78), (hardest(kind), 1.0)] {
            let x = take(&wire.clone().with("play_style", common::style(kind, style)), None, keys, v, 0.5, 1.0);
            let undo = 10f64.powf(20.0 / 20.0) / f64::from(trim.cable * trim.out);
            print!(" {style} {:.2}", undo * peak(&x[0]).max(peak(&x[1])));
        }
        println!();
        print!("one hard key, all as it comes: ");
        let x = take(&hum.clone().with("play_style", if kind.is_guitar() { 1.0 } else { 0.0 }), None, keys, 1.0, 1.0, 2.0);
        println!("{:5.1} dB {:5.1} LU", db(peak(&x[0]).max(peak(&x[1]))), loudness(&x));
        print!("velocity at full Velocity, Touch off: ");
        let full = hum.clone().with("play_velocity", 1.0).with("play_touch", 0.0);
        for v in [0.1, 0.25, 0.5, 0.78, 1.0] {
            let x = take(&full, None, keys, v, 1.0, 2.0);
            let m = mono(&x);
            print!(" {v:4.2}: {:5.1} dB {:5.1} LU highs {:4.0};", db(peak(&m)), loudness(&x), bright(kind, &m));
        }
        println!();
    }
}
