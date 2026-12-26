//! Measures the factory presets, as nobody hears them before the player does.
//!
//! ```text
//! cargo run --release -p string-engine --example preset-check -- <kind|all> [name part ...] [options]
//!
//!   --take KEY    that take of the instrument ("worn"), or all of them; else the first
//!   --volumes     the volume every sound needs in every take, to be written into the source
//!   --wav DIR     one WAV and spectrogram each: a held note, soft, hard, pattern A, some styles
//!   --styles      how loud every style is against the preset's own
//!   --keys        how loud the preset is over the range: keys on basses, chords moved up on guitars
//!   --partials    single notes up the neck: partials 1 to 8, how they start, whether they hold (basses)
//!   --slots       one line for each pattern: loudness, peak, notes a bar
//!   --tab [A..H]  the patterns as guitar tab (all slots, or only those named)
//!   --chord 33+36+40   what is held for patterns (basses: 33 = one A, its chord from "Chord")
//!   --bpm N       tempo of patterns, else a usual one for the instrument and category
//!   --no-cpu      leaves out timing, which has to be done one by one
//!   key=value     sets a parameter first ("amp_drive=0.6"); numbers only
//! ```
//!
//! In the table: `note` and its spread are one key (guitars: one chord) at velocity 0.8, `soft` 0.35
//! and `hard` 1.0, as LUFS of the loudest 0.4 s; `A` the same of pattern A. `peak` is the highest of
//! all of that. The five bands are the first 0.4 s of the note against its whole power, in dB. `ring`:
//! from the stroke to 40 dB under its peak while it is held (4 s at most), `tail`: the same from the
//! moment the key is let go. `idle`: when the engine has nothing left to do after pattern A (12 s at
//! most, 25 if the preset is about its echo). `cpu`: per cent of a core at 4 GHz while pattern A plays,
//! whatever the clock is just then and whoever else is busy. `like`: the preset that sounds nearest and
//! how far away it is, in dB between spectra and envelopes; under about 3 two presets are the same to
//! most ears. An `!` marks what is out of bounds.

#[path = "../common/mod.rs"]
mod common;
mod measure;
#[path = "../player-print/tab.rs"]
mod tab;

use common::*;
use measure::{bpm, line, Held, Measured};
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;
use string_engine::kind::Kind;
use string_engine::params::groove::SLOTS;
use string_engine::{factory_patches, factory_take, render, Patch, RenderNote};

/// Renders going on at once: others use this machine too.
const THREADS: usize = 3;

#[derive(Default)]
struct Options {
    kinds: Vec<Kind>,
    names: Vec<String>,
    take: Option<String>,
    volumes: bool,
    sets: Vec<(String, f32)>,
    wav: Option<PathBuf>,
    tab: Option<Vec<usize>>,
    chord: Option<Vec<u8>>,
    bpm: Option<f64>,
    styles: bool,
    keys: bool,
    partials: bool,
    slots: bool,
    no_cpu: bool,
}

fn options() -> Options {
    let mut o = Options::default();
    let mut args = std::env::args().skip(1).peekable();
    while let Some(arg) = args.next() {
        let slot = |a: &str| SLOTS.iter().position(|s| *s == a);
        match arg.as_str() {
            "all" => o.kinds = Kind::INSTRUMENTS.to_vec(),
            "--wav" => o.wav = Some(args.next().expect("--wav needs a directory").into()),
            "--take" => o.take = args.next(),
            "--volumes" => o.volumes = true,
            "--styles" => o.styles = true,
            "--keys" => o.keys = true,
            "--partials" => o.partials = true,
            "--slots" => o.slots = true,
            "--no-cpu" => o.no_cpu = true,
            "--bpm" => o.bpm = Some(args.next().and_then(|a| a.parse().ok()).expect("--bpm needs a number")),
            "--chord" => {
                let keys = args.next().expect("--chord needs keys");
                o.chord = Some(keys.split('+').map(|k| k.parse().expect("a key is a number")).collect());
            }
            "--tab" => {
                let mut slots = Vec::new();
                while let Some(i) = args.peek().and_then(|a| slot(a)) {
                    slots.push(i);
                    args.next();
                }
                o.tab = Some(slots);
            }
            _ => match (Kind::INSTRUMENTS.iter().find(|k| k.key() == arg), arg.split_once('=')) {
                (Some(kind), _) if o.kinds.contains(kind) => {}
                (Some(kind), _) => o.kinds.push(*kind),
                (_, Some((key, value))) => o.sets.push((key.into(), value.parse().expect("a number"))),
                _ => o.names.push(arg.to_lowercase()),
            },
        }
    }
    o
}

/// Works through `all` on a few threads and keeps their order.
fn spread<T: Sync, R: Send>(all: &[T], work: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let next = AtomicUsize::new(0);
    let done = Mutex::new(Vec::new());
    std::thread::scope(|scope| {
        for _ in 0..THREADS.min(all.len()) {
            scope.spawn(|| {
                while let Some(one) = all.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let i = all.iter().position(|o| std::ptr::eq(o, one)).expect("it is one of them");
                    let result = work(one);
                    done.lock().expect("no thread panics").push((i, result));
                }
            });
        }
    });
    let mut done = done.into_inner().expect("no thread panics");
    done.sort_by_key(|d| d.0);
    done.into_iter().map(|d| d.1).collect()
}

fn used(patch: &Patch) -> impl Iterator<Item = usize> + '_ {
    (0..patch.grooves.len()).filter(|i| !patch.grooves[*i].is_empty())
}

fn table(patches: &[Patch], o: &Options, held: &Held) {
    let measured: Vec<Measured> = spread(patches, |p| measure::measure(p, held, o.bpm.unwrap_or(bpm(p))));
    // One after the other, or they would time each other.
    let cost = |p| measure::cpu(p, held, o.bpm.unwrap_or(bpm(p)));
    let mut cpu: Vec<f64> = patches.iter().filter(|_| !o.no_cpu).map(cost).collect();
    cpu.resize(patches.len(), 0.0);
    println!(
        "{:22} {:11} {:>6} {:>6} {:>6} {:>6}  {:>6} | {:>5} {:>5} {:>5} {:>5} {:>5} | {:>5} {:>5} {:>5} | {:>5} | like",
        "", "category", "note", "soft", "hard", "A", "peak", "<80", "-250", "-1k", "-4k", ">4k", "ring", "tail", "idle", "cpu %"
    );
    for (i, (patch, m)) in patches.iter().zip(&measured).enumerate() {
        let others = measured.iter().enumerate().filter(|(j, _)| *j != i);
        let near = others.map(|(j, other)| (m.unlike(other), j)).min_by(|a, b| a.0.total_cmp(&b.0));
        let near = near.map_or(String::new(), |(d, j)| format!("{d:4.1}{} {}", if d < 3.0 { "!" } else { "" }, patches[j].name));
        let mark = |bad: bool| if bad { '!' } else { ' ' };
        let pattern = if m.pattern > -90.0 { format!("{:6.1}", m.pattern) } else { "     -".into() };
        println!(
            "{:22} {:11} {:6.1}{}{:6.1} {:6.1} {pattern}  {:6.1}{}| {} | {:5.2} {:5.2} {:5.1}{}| {:5.2}{}| {near}",
            patch.name,
            patch.category,
            m.note,
            mark(m.note > -17.0 || m.note < if patch.kind == Kind::Upright { -19.5 } else { -19.0 }),
            m.soft,
            m.hard,
            m.peak,
            mark(m.peak > -3.0),
            m.bands.map(|b| format!("{b:5.1}")).join(" "),
            m.ring,
            m.tail,
            m.idle,
            mark(m.idle > if patch.get("echo_on") == Some(1.0) { 25.0 } else { 12.0 }),
            cpu[i],
            mark(cpu[i] > 4.0),
        );
    }
    let ends = |of: &dyn Fn(usize) -> f64| {
        (0..patches.len()).map(of).fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), v| (lo.min(v), hi.max(v)))
    };
    let ((quiet, loud), (cheap, dear)) = (ends(&|i| measured[i].note), ends(&|i| cpu[i]));
    println!("{} presets: notes {quiet:.1} to {loud:.1} LUFS, cpu {cheap:.2} to {dear:.2} %", patches.len());
}

fn styles(patches: &[Patch], held: &Held) {
    for kind in Kind::INSTRUMENTS.into_iter().filter(|k| patches.iter().any(|p| p.kind == *k)) {
        println!("{:22} loudness of each style, LUFS of 0.4 s{}", "", if kind.is_guitar() { " of a chord" } else { "" });
        println!("{:22}{}", "", kind.styles().iter().map(|s| format!("{:>9}", s.key)).collect::<String>());
        let of_kind: Vec<Patch> = patches.iter().filter(|p| p.kind == kind).cloned().collect();
        for (p, row) in of_kind.iter().zip(spread(&of_kind, |p| measure::styles(p, held))) {
            println!("{:22}{}", p.name, row.iter().map(|v| format!("{v:9.1}")).collect::<String>());
        }
    }
}

/// What a note is to be at, in LUFS, and the highest peak of anything the table measures.
const WANTED: f64 = -18.0;
const CEILING: f64 = -3.4;

/// One line for each sound: instrument, name, and what its volume has to be in each take.
fn volumes(patches: &[Patch], held: &Held) {
    let needed = spread(patches, |p| {
        let mut p = p.clone();
        // What clips behind the volume makes it take a few rounds.
        for _ in 0..3 {
            let m = measure::measure(&p, held, bpm(&p));
            let more = (WANTED - m.note).min(CEILING - m.peak);
            if more.abs() < 0.15 {
                break;
            }
            let now = f64::from(p.get("master_volume").unwrap_or_default());
            p.set("master_volume", (10.0 * (now + more)).round() as f32 / 10.0);
        }
        p.get("master_volume").unwrap_or_default()
    });
    let mut names: Vec<(Kind, &str)> = Vec::new();
    patches.iter().filter(|p| p.take == 0).for_each(|p| names.push((p.kind, &p.name)));
    for (kind, name) in names {
        let own = patches.iter().zip(&needed).filter(|(p, _)| p.kind == kind && p.name == name);
        println!("{}|{name}|{}", kind.key(), own.map(|(_, v)| format!("{v:.1}")).collect::<Vec<_>>().join(", "));
    }
}

/// Semitones from the usual key or chord.
const MOVES: [i8; 10] = [-5, -2, 0, 3, 5, 7, 10, 12, 17, 22];

fn over_keys(patches: &[Patch], held: &Held) {
    println!("{:22} loudness over the range, LUFS of 0.4 s", "");
    println!("{:22}{}", "", MOVES.iter().map(|m| format!("{:>8}", format!("{m:+}"))).collect::<String>());
    for (p, row) in patches.iter().zip(spread(patches, |p| MOVES.map(|m| measure::note(p, held, m)))) {
        println!("{:22}{}", p.name, row.iter().map(|v| format!("{v:8.1}")).collect::<String>());
    }
}

fn partials(patches: &[Patch]) {
    const KEYS: [u8; 7] = [28, 31, 33, 36, 38, 40, 43];
    println!("dB against the strongest partial of 0.1 to 0.7 s; ms to 90 % of the first peak; dB after 1 and 2 s against 0.25");
    for p in patches {
        println!("{} ({})", p.name, p.kind.takes()[usize::from(p.take)].name);
        println!("  {:>4}{} | {:>5} {:>5} {:>5} | {:>5}", "key", (1..=8).map(|n| format!("{n:>6}")).collect::<String>(), "rise", "1 s", "2 s", "ends");
        for (key, n) in KEYS.iter().zip(spread(&KEYS, |key| measure::note_of(p, *key))) {
            let partials: String = n.partials.iter().map(|v| format!("{v:6.1}")).collect();
            println!("  {key:>4}{partials} | {:5.1} {:5.1} {:5.1} | {:5.2}", n.rise, n.held[0], n.held[1], n.ends);
        }
    }
}

fn slots(patches: &[Patch], o: &Options, held: &Held) {
    let all: Vec<(&Patch, usize)> = patches.iter().flat_map(|p| used(p).map(move |i| (p, i))).collect();
    let lines = spread(&all, |(p, slot)| {
        let p = &(*p).clone().with("groove_on", 1.0).with("groove_slot", *slot as f32);
        let bpm = o.bpm.unwrap_or(bpm(p));
        let beats = (p.grooves[*slot].active().len() as f64 * p.grooves[*slot].grid.beats()).max(8.0);
        let x = render(p, SR, &line(p, held, 0.0, beats), bpm, beats * 60.0 / bpm);
        let steps = p.grooves[*slot].active();
        let struck = steps.iter().filter(|s| s.on).count() as f64;
        let bars = steps.len() as f64 * p.grooves[*slot].grid.beats() / 4.0;
        (loudness(&x), db(peak(&x[0]).max(peak(&x[1]))), struck / bars, bars)
    });
    for ((p, slot), (loud, peak, notes, bars)) in all.iter().zip(lines) {
        let odd = if loud < -26.0 || peak > -3.0 { "!" } else { "" };
        let (letter, groove) = (SLOTS[*slot], p.grooves[*slot].name());
        let size = format!("{bars:4.1} bars, {notes:4.1} strokes a bar");
        println!("{:22} {letter} {groove:24} {loud:6.1} LUFS peak {peak:6.1}{odd:1} {size}", p.name);
    }
}

fn tabs(patches: &[Patch], o: &Options, held: &Held, wanted: &[usize]) {
    for p in patches {
        for slot in used(p).filter(|i| wanted.is_empty() || wanted.contains(i)) {
            let g = &p.grooves[slot];
            let beats = (g.active().len() as f64 * g.grid.beats()).max(4.0);
            let bpm = o.bpm.unwrap_or(bpm(p));
            println!("== {} {}: {} ({bpm} bpm, {})", p.name, SLOTS[slot], g.name(), g.grid.name());
            let patch = p.clone().with("groove_on", 1.0).with("groove_slot", slot as f32);
            let hands = measure::hands(&patch, &line(&patch, held, 0.0, beats), bpm, beats);
            print!("{}", tab::write(p.kind, &hands, bpm, beats));
        }
    }
}

/// A held note, a soft and a hard one, eight beats of pattern A over two chords, four styles.
fn wav(p: &Patch, o: &Options, held: &Held) {
    let dir = o.wav.as_ref().expect("asked for");
    let bpm = o.bpm.unwrap_or(bpm(p));
    let beat = bpm / 60.0;
    let still = p.clone().with("groove_on", 0.0);
    let keys = &held.keys(p.kind);
    let mut all = notes(keys, 0.0, 2.0 * beat, 0.8);
    all.extend(notes(keys, 2.5 * beat, 1.0 * beat, 0.35));
    all.extend(notes(keys, 4.0 * beat, 1.0 * beat, 1.0));
    let mut x = render(&still, SR, &all, bpm, 6.0);
    if !p.grooves[0].is_empty() {
        let playing = p.clone().with("groove_on", 1.0).with("groove_slot", 0.0);
        let mut two = line(p, held, 0.0, 8.0);
        two.extend(line(p, &held.up(p.kind, 5), 8.0, 8.0));
        let y = render(&playing, SR, &two, bpm, 16.0 / beat + 1.5);
        (0..2).for_each(|c| x[c].extend(&y[c]));
    }
    let shown = if p.kind.is_guitar() { [1, 3, 5, 9] } else { [2, 5, 8, 9] };
    let mut some = Vec::new();
    for (i, style) in shown.into_iter().enumerate() {
        let at = 0.1 + 1.5 * i as f64;
        some.push(RenderNote::new((at - 0.05) * beat, 1.1 * beat, p.kind.style_key() + style, 1.0));
        some.extend(notes(keys, at * beat, 1.0 * beat, 0.8));
    }
    let y = render(&still, SR, &some, bpm, 7.0);
    (0..2).for_each(|c| x[c].extend(&y[c]));
    let name: String = p.name.to_lowercase().chars().map(|c| if c.is_alphanumeric() { c } else { '-' }).collect();
    let path = dir.join(format!("{}-{name}.wav", p.kind.key()));
    write_wav(&path, &x);
    picture(&path, if p.kind.is_guitar() { 8000 } else { 4000 });
}

fn main() {
    let o = options();
    if o.kinds.is_empty() {
        eprintln!("usage: preset-check <upright|offbeat|wacka|roots|all> [name part ...]");
        eprintln!("       [--wav DIR] [--styles] [--keys] [--slots] [--tab [A..H]] [--chord 33+36+40] [--bpm N]");
        eprintln!("       [--no-cpu] [key=value]");
        return;
    }
    let mut patches: Vec<Patch> = Vec::new();
    for kind in &o.kinds {
        let takes = kind.takes().iter().enumerate();
        let wanted = |t: usize, key: &str| match o.take.as_deref() {
            _ if o.volumes => true,
            None => t == 0,
            Some(take) => take == key || take == "all",
        };
        let sounds = 0..factory_patches(*kind).len();
        let all = takes.filter(|(t, take)| wanted(*t, take.key)).flat_map(|(t, _)| sounds.clone().map(move |i| factory_take(*kind, i, t)));
        for p in all {
            let name = p.name.to_lowercase();
            if o.names.is_empty() || o.names.iter().any(|n| name.contains(n.as_str())) {
                patches.push(o.sets.iter().fold(p.clone(), |p, (key, value)| p.with(key, *value)));
            }
        }
    }
    let held = Held(o.chord.clone());
    if let Some(wanted) = &o.tab {
        tabs(&patches, &o, &held, wanted);
        return;
    }
    if o.volumes {
        volumes(&patches, &held);
    } else if o.styles {
        styles(&patches, &held);
    } else if o.keys {
        over_keys(&patches, &held);
    } else if o.partials {
        partials(&patches);
    } else if o.slots {
        slots(&patches, &o, &held);
    } else {
        table(&patches, &o, &held);
    }
    if let Some(dir) = &o.wav {
        std::fs::create_dir_all(dir).expect("make the directory");
        spread(&patches, |p| wav(p, &o, &held));
        println!("written to {}", dir.display());
    }
}
