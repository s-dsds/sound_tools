//! Offline demo of the pads engine: sixteen bars of funk and breakbeat on the factory kit (ghost
//! notes, hat dynamics, an open hat choked by the closed one, a tom fill, crashes), with a little
//! room, glue and humanize. With `--loop FILE`, the file is then cut at its transients onto bank
//! B and played slice by slice, twice in order and twice shuffled.
//!
//! Writes a 16-bit WAV at 48 kHz, prints levels per section and checks the result (not silent,
//! below 0 dBFS, the channels differ), then measures the CPU load (idle, the beat, 64 voices),
//! the engine's memory, and that notes and processing never touch the heap.
//!
//! cargo run --release -p pads-engine --example pads-render -- out.wav [bpm] [--loop FILE]

use pads_engine::{factory_kit, Engine, Kit, Layer, Pad, SampleData, Source, BANK_PADS};
use sample_kit::{loader, slice};
use std::alloc::{GlobalAlloc, Layout, System};
use std::io::Write;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

const SR: f64 = 48_000.0;
const BLOCK: usize = 256;
/// How late the off sixteenths come, in sixteenths.
const SWING: f64 = 0.1;

// The factory kit's pads (bank A).
const KICK: usize = 0;
const STICK: usize = 1;
const SNARE: usize = 2;
const CLAP: usize = 3;
const FLOOR: usize = 5;
const CLOSED: usize = 6;
const FLOOR_2: usize = 7;
const PEDAL: usize = 8;
const LOW: usize = 9;
const OPEN: usize = 10;
const MID: usize = 11;
const HIGH_MID: usize = 12;
const CRASH: usize = 13;
const HIGH: usize = 14;
const RIDE: usize = 15;
const BANK_B: usize = BANK_PADS;

/// Counts the heap in use, and the heap calls made while `WATCH` is on.
struct Counting;

static LIVE: AtomicIsize = AtomicIsize::new(0);
static WATCH: AtomicBool = AtomicBool::new(false);
static TOUCHED: AtomicUsize = AtomicUsize::new(0);

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        LIVE.fetch_add(layout.size() as isize, Ordering::Relaxed);
        if WATCH.load(Ordering::Relaxed) {
            TOUCHED.fetch_add(1, Ordering::Relaxed);
        }
        System.alloc(layout)
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        LIVE.fetch_sub(layout.size() as isize, Ordering::Relaxed);
        if WATCH.load(Ordering::Relaxed) {
            TOUCHED.fetch_add(1, Ordering::Relaxed);
        }
        System.dealloc(ptr, layout)
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

/// Runs `f` as the audio thread would, counting heap calls.
fn watched<T>(f: impl FnOnce() -> T) -> T {
    WATCH.store(true, Ordering::Relaxed);
    let result = f();
    WATCH.store(false, Ordering::Relaxed);
    result
}

/// An engine rendering its main bus into memory, block by block, timing each block.
struct Player {
    engine: Engine,
    out: Vec<[f32; 2]>,
    /// (first frame, frames, time spent, voices after)
    blocks: Vec<(usize, usize, Duration, usize)>,
}

impl Player {
    fn new(engine: Engine) -> Self {
        Self { engine, out: Vec::new(), blocks: Vec::new() }
    }

    fn render_to(&mut self, until: usize) {
        while self.out.len() < until {
            let n = BLOCK.min(until - self.out.len());
            let started = Instant::now();
            watched(|| self.engine.process(n));
            let spent = started.elapsed();
            self.blocks.push((self.out.len(), n, spent, self.engine.telemetry().voices));
            let (l, r) = self.engine.bus(0);
            self.out.extend(l[..n].iter().zip(&r[..n]).map(|(l, r)| [*l, *r]));
        }
    }

    fn hit(&mut self, pad: usize, velocity: f32) {
        watched(|| self.engine.note_on(pad, velocity));
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Groove {
    Funk,
    Break,
    Ride,
}

/// One bar's hits as (sixteenth from the start, pad, velocity). A fill replaces the second
/// half with toms; `clap` doubles the backbeat.
fn bar(groove: Groove, n: usize, fill: bool, clap: bool, hits: &mut Vec<(f64, usize, f32)>) {
    let end = if fill { 8 } else { 16 };
    let mut put = |step: usize, pad: usize, velocity: f32| {
        if step < end {
            let swing = if step % 2 == 1 { SWING } else { 0.0 };
            hits.push(((n * 16 + step) as f64 + swing, pad, velocity));
        }
    };
    let funk_kick: &[(usize, f32)] =
        if n % 2 == 0 { &[(0, 1.0), (6, 0.74), (10, 0.9)] } else { &[(0, 1.0), (3, 0.58), (10, 0.88), (13, 0.62)] };
    match groove {
        Groove::Funk => {
            // Sixteenths on the closed hat; every second bar opens on the last eighth.
            let open = n % 2 == 1;
            for step in 0..16 {
                match step {
                    14 if open => put(14, OPEN, 0.7),
                    15 if open => {}
                    _ => put(step, CLOSED, [0.82, 0.34, 0.62, 0.44][step % 4]),
                }
            }
            for &(step, v) in funk_kick {
                put(step, KICK, v);
            }
            for (step, v) in [(4, 0.94), (12, 0.96), (7, 0.22), (9, 0.17), (15, if open { 0.0 } else { 0.28 })] {
                if v > 0.0 {
                    put(step, SNARE, v);
                }
            }
            if clap {
                put(4, CLAP, 0.6);
                put(12, CLAP, 0.66);
            }
        }
        Groove::Break => {
            for step in (0..16).step_by(2) {
                put(step, CLOSED, if step % 4 == 0 { 0.8 } else { 0.52 });
            }
            put(15, CLOSED, 0.32);
            for (step, v) in [(0, 1.0), (2, 0.82), (10, 0.92), (11, 0.68)] {
                put(step, KICK, v);
            }
            for (step, v) in [(4, 1.0), (7, 0.34), (9, 0.28), (12, 0.97), (15, 0.45)] {
                put(step, SNARE, v);
            }
        }
        Groove::Ride => {
            for step in (0..16).step_by(2) {
                put(step, RIDE, if step % 4 == 0 { 0.78 } else { 0.55 });
            }
            put(4, PEDAL, 0.5);
            put(12, PEDAL, 0.55);
            for &(step, v) in funk_kick {
                put(step, KICK, v);
            }
            put(4, SNARE, 0.9);
            put(12, SNARE, 0.92);
            put(12, CLAP, 0.55);
            put(7, STICK, 0.42);
            put(14, STICK, 0.36);
        }
    }
    if fill {
        let toms =
            [(HIGH, 0.88), (HIGH, 0.55), (HIGH_MID, 0.82), (HIGH_MID, 0.58), (MID, 0.86), (LOW, 0.7), (FLOOR, 0.92), (FLOOR_2, 0.98)];
        for (k, (pad, v)) in toms.into_iter().enumerate() {
            let step = 8 + k;
            hits.push(((n * 16 + step) as f64 + if step % 2 == 1 { SWING } else { 0.0 }, pad, v));
        }
        hits.push(((n * 16 + 8) as f64, KICK, 0.8));
        hits.push(((n * 16 + 14) as f64, KICK, 0.85));
    }
}

/// The sixteen bars, then a crash on the first beat of the seventeenth.
fn beat() -> Vec<(f64, usize, f32)> {
    let mut hits = Vec::new();
    for n in 0..16 {
        let (groove, fill, clap) = match n {
            0..=3 => (Groove::Funk, false, false),
            4..=7 => (Groove::Break, n == 7, false),
            8..=11 => (Groove::Ride, false, false),
            _ => (Groove::Funk, n == 15, true),
        };
        bar(groove, n, fill, clap, &mut hits);
    }
    for (n, v) in [(0, 0.8), (8, 0.95), (12, 0.75)] {
        hits.push(((n * 16) as f64, CRASH, v));
    }
    hits
}

/// A small seeded generator for the shuffles.
struct Rng(u64);

impl Rng {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n as u64) as usize
    }
}

/// A loop cut onto bank B: where each slice starts, in seconds at the demo's tempo, and the
/// loop's length.
struct Chopped {
    starts: Vec<f64>,
    length: f64,
}

fn chop(kit: &mut Kit, path: &str, bpm: f64) -> Result<Chopped, Box<dyn std::error::Error>> {
    let data = Arc::new(loader::load(std::path::Path::new(path))?);
    let loop_bpm = slice::guess_bpm(&data);
    let started = Instant::now();
    let mut cuts = Vec::new();
    for sensitivity in [0.5, 0.35, 0.2, 0.0] {
        cuts = slice::transients(&data, sensitivity);
        if cuts.len() <= BANK_PADS {
            break;
        }
    }
    let took = started.elapsed();
    cuts.truncate(BANK_PADS);
    for (i, &start) in cuts.iter().enumerate() {
        let end = cuts.get(i + 1).map_or(u32::MAX, |&e| e as u32);
        let layer = Layer::new(Source::slice(Some(data.clone()), start as u32, end));
        kit.pads[BANK_B + i] = Pad::new().with_layer(layer).with("cut", 2.0).with("cut_by", 2.0).with("send", 0.3);
    }
    let sr = data.sample_rate();
    eprintln!(
        "loop: {:.2} s, {} ch, {} Hz, tempo {}; {} slices in {:.1} ms at (ms) {:?}",
        data.duration(),
        data.channels().len(),
        sr,
        loop_bpm.map_or("unknown".to_string(), |b| format!("{b:.1} BPM")),
        cuts.len(),
        took.as_secs_f64() * 1e3,
        cuts.iter().map(|&c| (c as f64 / sr * 1e3).round() as i64).collect::<Vec<_>>(),
    );
    // Played at the demo's tempo when the loop's is known.
    let stretch = loop_bpm.map_or(1.0, |b| b / bpm);
    Ok(Chopped { starts: cuts.iter().map(|&c| c as f64 / sr * stretch).collect(), length: data.duration() * stretch })
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let loop_path = match args.iter().position(|a| a == "--loop") {
        Some(i) if i + 1 < args.len() => {
            let path = args.remove(i + 1);
            args.remove(i);
            Some(path)
        }
        Some(_) => None,
        None => None,
    };
    if args.is_empty() || args.len() > 2 || args.iter().any(|a| a == "--loop") {
        eprintln!("usage: pads-render <output.wav> [bpm] [--loop FILE]");
        std::process::exit(2);
    }
    let bpm: f64 = args.get(1).map_or(Ok(96.0), |s| s.parse())?;
    let sixteenth = 60.0 / bpm / 4.0 * SR;
    let frame_of = |sixteenths: f64| (sixteenths * sixteenth).round() as usize;

    let mut kit = factory_kit();
    let chopped = loop_path.as_deref().map(|path| chop(&mut kit, path, bpm)).transpose()?;

    let mut engine = Engine::new(SR, BLOCK);
    let kit = Arc::new(kit);
    let old = watched(|| engine.set_kit(kit));
    drop(old);
    engine.controls.room = 0.22;
    engine.controls.room_size = 0.35;
    engine.controls.room_decay = 0.7;
    engine.controls.room_damp = 0.55;
    engine.controls.glue = 0.3;
    // The -3 dB the plugin starts with: at full volume, stacked full-velocity hits go 2 dB over.
    engine.controls.volume = 0.7079;
    engine.controls.humanize = 0.3;
    let mut player = Player::new(engine);

    // (frame, pad, velocity)
    let mut hits: Vec<(usize, usize, f32)> = beat().into_iter().map(|(at, pad, v)| (frame_of(at), pad, v)).collect();
    let beat_end = frame_of(16.0 * 16.0);
    let mut sections = vec![
        ("funk".to_string(), 0, frame_of(4.0 * 16.0)),
        ("break + fill".to_string(), frame_of(4.0 * 16.0), frame_of(8.0 * 16.0)),
        ("ride".to_string(), frame_of(8.0 * 16.0), frame_of(12.0 * 16.0)),
        ("funk + clap + fill".to_string(), frame_of(12.0 * 16.0), beat_end),
    ];
    let mut end = beat_end;
    if let Some(chopped) = &chopped {
        let length = (chopped.length * SR).round() as usize;
        let mut rng = Rng(0x9e37_79b9_7f4a_7c15);
        for pass in 0..4 {
            let from = beat_end + pass * length;
            // Two passes in order; then the slices shuffled over the same starts, the first kept
            // on the downbeat.
            let mut order: Vec<usize> = (0..chopped.starts.len()).collect();
            if pass >= 2 {
                for i in (2..order.len()).rev() {
                    let j = 1 + rng.below(i);
                    order.swap(i, j);
                }
            }
            for (k, &start) in chopped.starts.iter().enumerate() {
                hits.push((from + (start * SR).round() as usize, BANK_B + order[k], 1.0));
            }
        }
        sections.push(("loop in order".to_string(), beat_end, beat_end + 2 * length));
        sections.push(("loop shuffled".to_string(), beat_end + 2 * length, beat_end + 4 * length));
        end = beat_end + 4 * length;
    }
    hits.push((end, CRASH, 1.0));
    hits.push((end, KICK, 0.95));
    let tail = end + (2.5 * SR) as usize;
    sections.push(("crash and tail".to_string(), end, tail));
    hits.sort_by_key(|h| h.0);

    for &(frame, pad, velocity) in &hits {
        player.render_to(frame);
        player.hit(pad, velocity);
    }
    player.render_to(tail);
    let out = &player.out;

    // Levels per section.
    let seconds = out.len() as f64 / SR;
    eprintln!("{} hits, {seconds:.1} s at {bpm} BPM", hits.len());
    eprintln!(
        "{:<20} {:>7} {:>8} {:>8} {:>8} {:>7} {:>6}",
        "section", "peak dB", "rms dB", "side dB", "corr", "voices", "cpu %"
    );
    let db = |v: f64| 20.0 * v.max(1e-10).log10();
    for (name, from, to) in sections.iter().cloned().chain([("all".to_string(), 0, out.len())]) {
        let part = &out[from..to.min(out.len())];
        let len = part.len().max(1) as f64;
        let peak = part.iter().fold(0.0f32, |m, f| m.max(f[0].abs()).max(f[1].abs()));
        let rms = (part.iter().map(|f| f64::from(f[0]).powi(2) + f64::from(f[1]).powi(2)).sum::<f64>() / (2.0 * len)).sqrt();
        let side = (part.iter().map(|f| (f64::from(f[0] - f[1]) / 2.0).powi(2)).sum::<f64>() / len).sqrt();
        let (ll, rr, lr) = part.iter().fold((0.0, 0.0, 0.0), |(a, b, c), f| {
            let (l, r) = (f64::from(f[0]), f64::from(f[1]));
            (a + l * l, b + r * r, c + l * r)
        });
        let blocks = player.blocks.iter().filter(|b| b.0 >= from && b.0 < to);
        let (spent, voices) = blocks.fold((Duration::ZERO, 0), |(s, v), b| (s + b.2, v.max(b.3)));
        eprintln!(
            "{:<20} {:>7.1} {:>8.1} {:>8.1} {:>8.3} {:>7} {:>6.2}",
            name,
            db(f64::from(peak)),
            db(rms),
            db(side),
            lr / (ll * rr).sqrt().max(1e-30),
            voices,
            100.0 * spent.as_secs_f64() / (part.len() as f64 / SR),
        );
    }

    write_wav(&args[0], out)?;
    eprintln!("wrote {}", args[0]);

    // Checks.
    let mut failed = Vec::new();
    let peak = out.iter().fold(0.0f32, |m, f| m.max(f[0].abs()).max(f[1].abs()));
    let rms = (out.iter().map(|f| f64::from(f[0]).powi(2)).sum::<f64>() / out.len() as f64).sqrt();
    if !out.iter().all(|f| f[0].is_finite() && f[1].is_finite()) {
        failed.push("non-finite samples".to_string());
    }
    if rms < 0.01 {
        failed.push(format!("nearly silent: rms {rms}"));
    }
    if peak >= 1.0 {
        failed.push(format!("peak at or above 0 dBFS: {peak}"));
    }
    if out.iter().all(|f| f[0] == f[1]) {
        failed.push("left and right are the same".to_string());
    }

    bench(&mut failed);

    let touched = TOUCHED.load(Ordering::Relaxed);
    if touched > 0 {
        failed.push(format!("{touched} heap calls from notes, kit changes or processing"));
    } else {
        eprintln!("heap calls from notes, kit changes and processing: none");
    }
    if failed.is_empty() {
        eprintln!("checks passed: not silent, peak {:.1} dBFS, channels differ", db(f64::from(peak)));
        Ok(())
    } else {
        for f in &failed {
            eprintln!("FAILED: {f}");
        }
        std::process::exit(1);
    }
}

/// CPU load in a few situations, and the engine's memory.
fn bench(failed: &mut Vec<String>) {
    let load = |kit: Option<Kit>, retrigger: Option<(f64, &[usize])>, seconds: f64| {
        let mut engine = Engine::new(SR, BLOCK);
        if let Some(kit) = kit {
            let kit = Arc::new(kit);
            drop(watched(|| engine.set_kit(kit)));
        }
        let frames = (seconds * SR) as usize;
        let every = retrigger.map(|(s, _)| (s * SR) as usize);
        let pads = retrigger.map_or(&[][..], |(_, p)| p);
        let (mut spent, mut voices, mut most) = (Duration::ZERO, 0usize, 0usize);
        let mut blocks = 0;
        let mut at = 0;
        while at < frames {
            if at == 0 || every.is_some_and(|e| at % e < BLOCK) {
                watched(|| pads.iter().for_each(|&p| engine.note_on(p, 0.9)));
            }
            let started = Instant::now();
            watched(|| engine.process(BLOCK));
            spent += started.elapsed();
            let v = engine.telemetry().voices;
            voices += v;
            most = most.max(v);
            blocks += 1;
            at += BLOCK;
        }
        (100.0 * spent.as_secs_f64() / (at as f64 / SR), voices as f64 / blocks as f64, most)
    };

    let report = |name: &str, (cpu, mean, most): (f64, f64, usize)| {
        eprintln!("{name:<44} {cpu:>6.2}% of one core, voices mean {mean:>5.1}, most {most}");
    };
    report("idle", load(None, None, 10.0));

    // Every factory pad stacked four times, all retriggered every 125 ms: a full pool, stealing.
    let mut kit = factory_kit();
    for pad in kit.pads.iter_mut().take(BANK_PADS) {
        let base = pad.layers[0].clone().expect("factory pads have a layer");
        for (k, tune) in [0.1, -0.1, 0.2].into_iter().enumerate() {
            pad.layers[k + 1] = Some(base.clone().with("fine", tune * 100.0));
        }
        *pad = pad.clone().with("cut", 0.0).with("cut_by", 0.0);
    }
    let all: Vec<usize> = (0..BANK_PADS).collect();
    report("64 synth voices, retriggered every 125 ms", load(Some(kit), Some((0.125, &all)), 5.0));

    // Sixteen pads of four long sample layers each, filtered, pitch-swept, some driven.
    let file = Arc::new(test_file(6.0, 44_100.0));
    let sampled = |tune: f32| {
        let mut kit = Kit::new();
        for p in 0..BANK_PADS {
            let mut pad = Pad::new();
            for k in 0..4 {
                let layer = Layer::sample(file.clone())
                    .with("tune", tune + (k as f32 - 1.5) * 0.5 + p as f32 * 0.1)
                    .with("filter", 1.0)
                    .with("cutoff", 2000.0 + 500.0 * k as f32)
                    .with("resonance", 0.3)
                    .with("filter_env", 2.0)
                    .with("pitch_env", 2.0)
                    .with("drive", if k % 2 == 0 { 0.3 } else { 0.0 })
                    .with("pan", (k as f32 - 1.5) / 2.0);
                pad = pad.with_layer(layer);
            }
            kit.pads[p] = pad;
        }
        kit
    };
    report("64 sample voices, filtered", load(Some(sampled(0.0)), Some((60.0, &all)), 4.0));
    report("64 sample voices, filtered, an octave up", load(Some(sampled(12.0)), Some((60.0, &all)), 2.0));

    // One plain sample voice per pad, at the engine's rate and its own pitch.
    let plain = Arc::new(test_file(10.0, SR));
    let unity = |pads: usize, send: f32| {
        let mut kit = Kit::new();
        for p in 0..pads {
            kit.pads[p] = Pad::new().with_layer(Layer::sample(plain.clone())).with("send", send);
        }
        kit
    };
    let every: Vec<usize> = (0..pads_engine::PADS).collect();
    report("16 unity sample voices on 16 pads", load(Some(unity(16, 0.0)), Some((60.0, &all)), 4.0));
    report("16 unity sample voices, room send 0.5", load(Some(unity(16, 0.5)), Some((60.0, &all)), 4.0));
    report("64 unity sample voices on 64 pads", load(Some(unity(64, 0.0)), Some((60.0, &every)), 4.0));

    let before = LIVE.load(Ordering::Relaxed);
    let engine = Engine::new(SR, 512);
    let heap = LIVE.load(Ordering::Relaxed) - before;
    drop(engine);
    let before = LIVE.load(Ordering::Relaxed);
    let big = Engine::new(SR, 4096);
    let heap_big = LIVE.load(Ordering::Relaxed) - before;
    drop(big);
    let before = LIVE.load(Ordering::Relaxed);
    let synth = drum_synth::Voice::new(SR);
    let synth_heap = LIVE.load(Ordering::Relaxed) - before;
    eprintln!(
        "memory per engine: {} KiB inline + {} KiB heap at 512-frame blocks, {} KiB heap at 4096 (factory kit \
         included); of it, {} synth voices of {} B inline + {} B heap",
        std::mem::size_of::<Engine>() / 1024,
        heap / 1024,
        heap_big / 1024,
        pads_engine::VOICES + 16,
        std::mem::size_of_val(&synth),
        synth_heap,
    );
    if heap <= 0 {
        failed.push("heap count did not work".to_string());
    }
}

/// A stereo test file: a decaying noise hit over a few slow partials.
fn test_file(seconds: f64, sr: f64) -> SampleData {
    let frames = (seconds * sr) as usize;
    let mut seed = 0x2545_f491_4f6c_dd1du64;
    let mut noise = move || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed >> 40) as f32 / (1u64 << 23) as f32 - 1.0
    };
    let channels = (0..2)
        .map(|c| {
            (0..frames)
                .map(|i| {
                    let t = i as f64 / sr;
                    let tone: f64 = [110.0, 165.0, 247.0].iter().map(|f| (std::f64::consts::TAU * f * (1.0 + 0.002 * c as f64) * t).sin()).sum();
                    (0.15 * tone * (-t / 3.0).exp()) as f32 + 0.4 * noise() * (-t / 0.2).exp() as f32
                })
                .collect()
        })
        .collect();
    SampleData::new(channels, sr)
}

fn write_wav(path: &str, out: &[[f32; 2]]) -> std::io::Result<()> {
    let mut file = std::io::BufWriter::new(std::fs::File::create(path)?);
    let data_len = (out.len() * 4) as u32;
    let rate = SR as u32;
    file.write_all(b"RIFF")?;
    file.write_all(&(36 + data_len).to_le_bytes())?;
    file.write_all(b"WAVEfmt ")?;
    file.write_all(&16u32.to_le_bytes())?;
    file.write_all(&1u16.to_le_bytes())?; // PCM
    file.write_all(&2u16.to_le_bytes())?;
    file.write_all(&rate.to_le_bytes())?;
    file.write_all(&(rate * 4).to_le_bytes())?;
    file.write_all(&4u16.to_le_bytes())?;
    file.write_all(&16u16.to_le_bytes())?;
    file.write_all(b"data")?;
    file.write_all(&data_len.to_le_bytes())?;
    for frame in out {
        for v in frame {
            file.write_all(&((v.clamp(-1.0, 1.0) * 32767.0).round() as i16).to_le_bytes())?;
        }
    }
    file.flush()
}
