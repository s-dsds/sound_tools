//! Growl to listen to: every factory preset playing a phrase, and three short tracks.
//!
//! `cargo run --release -p bass-engine --example growl-demo -- [--out DIR] [--only TEXT]
//! [--tracks | --presets | --measure | --tight | --space | --knobs]`
//!
//! Writes `presets/NN-name.wav`, `dnb.wav`, `dubstep.wav` and `brostep.wav` into
//! `target/demo/growl/` (24-bit, 48 kHz). `--only` keeps presets and tracks whose name or category
//! contains the text. `--measure` prints a table instead: loudness, low end, width, movement, CPU
//! (`--quick`: without the CPU). `--tight` prints what counts under drums at 174 (see
//! `tests/common/tight.rs`), `--space` how much reverb and echo there is,
//! `--knobs` how much the macros and the wheel change.

mod drums;
mod knobs;
#[path = "../../tests/common/loudness.rs"]
mod loudness;
mod phrases;
mod space;
#[path = "../../tests/common/tight.rs"]
mod tight;
mod tracks;

use bass_engine::{factory_patches, render, Patch, RenderNote};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;
use std::time::Instant;

pub const RATE: f64 = 48_000.0;

fn main() {
    if let Err(e) = run() {
        eprintln!("{e}");
        std::process::exit(1);
    }
}

fn run() -> Result<(), String> {
    let mut out = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/demo/growl");
    let (mut only, mut table) = (String::new(), None);
    let (mut presets, mut tracks, mut time) = (true, true, true);
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--out" => out = PathBuf::from(args.next().ok_or("--out needs a folder")?),
            "--only" => only = args.next().ok_or("--only needs a text")?.to_lowercase(),
            "--measure" | "--tight" | "--space" | "--knobs" => table = Some(arg),
            "--quick" => time = false,
            "--tracks" => presets = false,
            "--presets" => tracks = false,
            _ => return Err(format!("{arg}?")),
        }
    }
    let wanted = |text: &str| text.to_lowercase().contains(&only);
    let patches: Vec<(usize, &Patch)> =
        factory_patches().iter().enumerate().skip(1).filter(|(_, p)| wanted(&p.name) || wanted(&p.category)).collect();
    if let Some(table) = table {
        match table.as_str() {
            "--space" => space::print(&patches),
            "--tight" => print_tight(&patches),
            "--knobs" => knobs::print(&patches),
            _ => print_measures(&patches, time),
        }
        return Ok(());
    }
    let folder = out.join("presets");
    std::fs::create_dir_all(&folder).map_err(|e| format!("{}: {e}", folder.display()))?;
    if presets {
        let done = parallel(&patches, |&(i, p)| {
            let (notes, bpm, seconds) = phrases::phrase(p);
            let mut sound = render(p, RATE, &notes, bpm, seconds);
            fade_out(&mut sound, 0.05);
            let file = folder.join(format!("{i:02}-{}.wav", p.name.to_lowercase().replace(' ', "-")));
            write_wav(&file, &sound)
        });
        done.into_iter().collect::<Result<Vec<_>, _>>()?;
        println!("{} presets", patches.len());
    }
    if tracks {
        type Track = (&'static str, fn() -> loudness::Sound);
        let list: [Track; 3] = [("dnb", tracks::dnb), ("dubstep", tracks::dubstep), ("brostep", tracks::brostep)];
        let list: Vec<Track> = list.into_iter().filter(|(name, _)| only.is_empty() || wanted(name)).collect();
        let done = parallel(&list, |(name, make)| {
            let sound = make();
            println!(
                "{name}: {:.0} s, {:.1} LUFS, peak {:.1} dB",
                sound[0].len() as f64 / RATE,
                loudness::loudness(&sound),
                loudness::db(loudness::peak(&sound))
            );
            write_wav(&out.join(format!("{name}.wav")), &sound)
        });
        done.into_iter().collect::<Result<Vec<_>, _>>()?;
    }
    println!("in {}", out.canonicalize().unwrap_or(out).display());
    Ok(())
}

/// Runs `work` on every item, on all cores, and returns the results in order.
pub fn parallel<T: Sync, R: Send>(items: &[T], work: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let next = AtomicUsize::new(0);
    let results: Mutex<Vec<(usize, R)>> = Mutex::new(Vec::new());
    std::thread::scope(|s| {
        for _ in 0..std::thread::available_parallelism().map_or(4, |n| n.get()).min(items.len()) {
            s.spawn(|| loop {
                let i = next.fetch_add(1, Ordering::Relaxed);
                let Some(item) = items.get(i) else { break };
                let result = work(item);
                results.lock().unwrap().push((i, result));
            });
        }
    });
    let mut results = results.into_inner().unwrap();
    results.sort_by_key(|r| r.0);
    results.into_iter().map(|r| r.1).collect()
}

fn print_measures(patches: &[(usize, &Patch)], time: bool) {
    println!("{:18} {:>6} {:>6} {:>7} {:>6} {:>6} {:>6} {:>6} {:>6} {:>5} {:>5}", "preset", "LUFS", "peak", "dc", "low", "side", "sway", "mids", "width", "move", "cpu%");
    let rows = parallel(patches, |&(_, p)| {
        let beats = if p.category == "FX" { 16.0 } else { 8.0 };
        let bpm = phrases::tempo(p);
        let notes = [RenderNote { beat: 0.0, beats, key: 29, velocity: 0.9 }];
        (render(p, RATE, &notes, bpm, beats * 60.0 / bpm), notes, bpm)
    });
    for ((_, p), (sound, notes, bpm)) in patches.iter().zip(rows) {
        let cpu = if time { cpu(p, &notes, bpm) } else { 0.0 };
        let low = loudness::low_end(&sound);
        println!(
            "{:18} {:6.1} {:6.1} {:7.4} {:6.1} {:6.0} {:6.1} {:6.1} {:6.1} {:5.1} {cpu:5.1}",
            p.name,
            loudness::loudness(&sound),
            loudness::db(loudness::peak(&sound)),
            loudness::dc(&sound),
            low.level,
            low.side,
            low.sway,
            loudness::mids(&sound),
            loudness::width(&sound),
            loudness::movement(&sound),
        );
    }
}

fn print_tight(patches: &[(usize, &Patch)]) {
    println!(
        "{:18} {:>5} {:>4} {:>4} {:>5} {:>6} | {:>4} {:>4} {:>4} {:>4} {:>4} {:>4} {:>4} | {:>5} {:>5} {:>5} {:>5} | {:>5}",
        "preset", "sub±", "att", "rel", "crest", "small", "<62", "-120", "-250", "-600", "-2k", "-6k", "6k-", "-120", "-200", "-800", "800-", "time"
    );
    for ((_, p), t) in patches.iter().zip(parallel(patches, |(_, p)| tight::measure(p))) {
        let bands: Vec<String> = t.bands.iter().map(|b| format!("{b:4.0}")).collect();
        let alike: Vec<String> = t.alike.iter().map(|a| format!("{a:5.2}")).collect();
        println!(
            "{:18} {:5.1} {:4.0} {:4.0} {:5.1} {:6.1} | {} | {} | {:5.2}",
            p.name, t.sub_range, t.attack, t.release, t.crest, t.small_speaker, bands.join(" "), alike.join(" "), t.in_time
        );
    }
}

/// Percent of a core. Every other thread is done by now; whatever else the machine does, the best of
/// a few times is close to the truth.
fn cpu(p: &Patch, notes: &[RenderNote], bpm: f64) -> f64 {
    const SECONDS: f64 = 1.5;
    let once = |_| {
        let clock = Instant::now();
        std::hint::black_box(render(p, RATE, notes, bpm, SECONDS));
        clock.elapsed().as_secs_f64() / SECONDS * 100.0
    };
    (0..5).map(once).fold(f64::INFINITY, f64::min)
}

fn fade_out(sound: &mut loudness::Sound, seconds: f64) {
    for side in sound {
        let n = ((seconds * RATE) as usize).min(side.len());
        let from = side.len() - n;
        side[from..].iter_mut().enumerate().for_each(|(i, x)| *x *= 1.0 - i as f32 / n as f32);
    }
}

fn write_wav(file: &Path, sound: &loudness::Sound) -> Result<(), String> {
    let samples = sound[0].iter().zip(&sound[1]).flat_map(|(l, r)| [*l, *r]);
    let data: Vec<u8> = samples.flat_map(|x| ((x.clamp(-1.0, 1.0) * 8_388_607.0) as i32).to_le_bytes().into_iter().take(3)).collect();
    let mut w = Vec::with_capacity(data.len() + 44);
    w.extend(b"RIFF");
    w.extend((36 + data.len() as u32).to_le_bytes());
    w.extend(b"WAVEfmt ");
    w.extend(16u32.to_le_bytes());
    // Integers, two channels.
    w.extend(1u16.to_le_bytes());
    w.extend(2u16.to_le_bytes());
    w.extend(48_000u32.to_le_bytes());
    w.extend((48_000u32 * 6).to_le_bytes());
    w.extend(6u16.to_le_bytes());
    w.extend(24u16.to_le_bytes());
    w.extend(b"data");
    w.extend((data.len() as u32).to_le_bytes());
    w.extend(data);
    std::fs::write(file, w).map_err(|e| format!("{}: {e}", file.display()))
}
