//! Measures drum hits: level, loudness, length, pitch and its bend, spectral centroid over time,
//! energy and decay per band, the strongest partials.
//!
//! cargo run --release -p drum-synth --example drum-analyze -- <what> [velocity]
//!
//! <what> is a sound name from the factory list or kit ("Kick", "Open hat"…), "kit" (every kit
//! sound), "all" (every factory sound), or an audio file: each hit in the file is found by its
//! onset and measured on its own. `<file> onsets` lists every onset with its band levels (to
//! find hits in a busy recording); `<file> <seconds> [length]` measures the hit at that time.
//! With DRUM_WAV=dir, rendered sounds are also written there as WAV files.

mod common;

use drum_synth::analysis::*;
use drum_synth::{factory_kit, factory_sounds, render, Hit, Model, Sound};
use std::path::Path;

const RATE: f64 = 48_000.0;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let Some(what) = args.get(1) else {
        eprintln!("usage: drum-analyze <sound name | kit | all | file> [velocity]");
        std::process::exit(2);
    };
    let velocity: f32 = args.get(2).and_then(|v| v.parse().ok()).unwrap_or(1.0);
    let hit = Hit { velocity, ..Hit::default() };
    let sounds: Vec<(&str, Sound)> = match what.as_str() {
        "kit" => factory_kit().to_vec(),
        "all" => factory_sounds(),
        name => match common::find_sound(name) {
            Some(s) => vec![s],
            None => {
                match args.get(2).map(String::as_str) {
                    Some("onsets") => list_onsets(Path::new(name)),
                    Some(at) if at.parse::<f64>().is_ok() => {
                        let at: f64 = at.parse().unwrap();
                        let length: f64 = args.get(3).and_then(|v| v.parse().ok()).unwrap_or(0.3);
                        analyze_at(Path::new(name), at, length);
                    }
                    _ => analyze_file(Path::new(name)),
                }
                return;
            }
        },
    };
    // DRUM_WAV=dir: also write each rendered hit there, to listen to or draw.
    let wav_dir = std::env::var("DRUM_WAV").ok().map(std::path::PathBuf::from);
    for (name, sound) in sounds {
        let (left, _) = render(&sound, hit, RATE, 10.0);
        report(name, &left, RATE, pitch_range(sound.model));
        if let Some(dir) = &wav_dir {
            let _ = std::fs::create_dir_all(dir);
            let file = dir.join(format!("{}.wav", name.to_lowercase().replace(' ', "-")));
            if let Err(e) = common::write_wav(&file, &[&left], RATE) {
                eprintln!("{}: {e}", file.display());
            }
        }
    }
}

fn pitch_range(model: Model) -> Option<(f64, f64)> {
    match model {
        Model::Kick => Some((30.0, 150.0)),
        Model::Snare => Some((120.0, 400.0)),
        Model::Tom => Some((50.0, 400.0)),
        Model::Perc => Some((100.0, 4000.0)),
        _ => None,
    }
}

fn analyze_file(path: &Path) {
    let (x, sr) = match common::load_mono(path) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("{}: {e}", path.display());
            std::process::exit(1);
        }
    };
    // Rumble and handling noise below 30 Hz are not the drum.
    let x = band(&x, sr, 30.0, f64::INFINITY);
    let hits = split_hits(&x, sr);
    println!("{}: {:.2} s at {sr} Hz, {} hit(s)", path.display(), x.len() as f64 / sr, hits.len());
    for (k, &(start, end)) in hits.iter().enumerate() {
        let name = format!("hit {} at {:.3} s", k + 1, start as f64 / sr);
        report(&name, &x[start..end], sr, Some((30.0, 600.0)));
    }
}

fn load(path: &Path) -> (Vec<f32>, f64) {
    let (x, sr) = common::load_mono(path).unwrap_or_else(|e| {
        eprintln!("{}: {e}", path.display());
        std::process::exit(1);
    });
    (band(&x, sr, 30.0, f64::INFINITY), sr)
}

fn list_onsets(path: &Path) {
    let (x, sr) = load(path);
    let bands = [("sub-low <150", 0.0, 150.0), ("150-600", 150.0, 600.0), ("0.6-3k", 600.0, 3000.0), (">3k", 3000.0, f64::INFINITY)];
    let filtered: Vec<Vec<f32>> = bands.iter().map(|&(_, lo, hi)| band(&x, sr, lo, hi)).collect();
    println!("onset s   peak dB | 30 ms rms per band: {}", bands.map(|b| b.0).join(" | "));
    for t in onsets(&x, sr, 8.0, 0.05) {
        let a = (t * sr) as usize;
        let b = (a + (0.03 * sr) as usize).min(x.len());
        let levels: Vec<String> = filtered.iter().map(|f| format!("{:>6.1}", to_db(rms(&f[a..b])))).collect();
        println!("{t:>7.3} {:>6.1} | {}", to_db(peak(&x[a..b])), levels.join(" "));
    }
}

fn analyze_at(path: &Path, at: f64, length: f64) {
    let (x, sr) = load(path);
    let a = ((at - 0.01).max(0.0) * sr) as usize;
    let b = ((at + length) * sr).min(x.len() as f64) as usize;
    report(&format!("{} at {at} s", path.display()), &x[a..b], sr, Some((30.0, 600.0)));
}

fn ms(t: Option<f64>) -> String {
    t.map_or("-".into(), |t| format!("{:.0} ms", t * 1e3))
}

fn report(name: &str, x: &[f32], sr: f64, pitch: Option<(f64, f64)>) {
    let start = onset(x);
    let x = &x[start..];
    let p = peak(x);
    println!("\n== {name}");
    println!(
        "peak {:.1} dBFS, rms {:.1} dB, loudness {:.1} LUFS, DC {:.1e} of peak, length {:.0} ms, to -60 dB {}",
        to_db(p),
        to_db(rms(x)),
        loudness(x, sr),
        mean(x) / p.max(1e-12),
        x.len() as f64 / sr * 1e3,
        ms(time_to_drop(x, sr, 60.0)),
    );
    let at = |t: f64| (t * sr) as usize;
    let len = (0.02 * sr) as usize;
    let size = len.next_power_of_two();
    println!(
        "centroid: onset {:.0} Hz, 50 ms {:.0} Hz, 200 ms {:.0} Hz, 500 ms {:.0} Hz",
        centroid(x, sr, 0, size),
        centroid(x, sr, at(0.05).saturating_sub(size / 2), size),
        centroid(x, sr, at(0.2).saturating_sub(size / 2), size),
        centroid(x, sr, at(0.5).saturating_sub(size / 2), size),
    );
    if let Some((low, high)) = pitch {
        if let Some(f0) = fundamental(x, sr, low, high) {
            let track: Vec<String> = [0.005, 0.02, 0.05, 0.2]
                .iter()
                .map(|&t| pitch_at(x, sr, f0, t).map_or("-".into(), |hz| format!("{hz:.1}")))
                .collect();
            println!("pitch: {f0:.1} Hz; at 5/20/50/200 ms: {} Hz", track.join(" / "));
        }
    }
    let bands: Vec<String> = named_bands(x, sr)
        .iter()
        .map(|(name, share, t60)| {
            format!("{name} {:.0}% T60 {}", share * 100.0, t60.map_or("-".into(), |t| format!("{:.2}s", t)))
        })
        .collect();
    println!("bands: {}", bands.join(" | "));
    let window = at(0.15).min(x.len());
    let partials: Vec<String> = peaks(&x[at(0.005).min(window)..window], sr, 0, 16384, 30.0, 18_000.0, 10)
        .iter()
        .map(|(hz, db)| format!("{hz:.0}({db:.0})"))
        .collect();
    println!("partials 5-150 ms (Hz(dB)): {}", partials.join(" "));
    print_noisiness(x, sr);
    // DRUM_GRID=fine: the first 40 ms in 1 ms frames, for looking at attacks.
    let fine = std::env::var("DRUM_GRID").is_ok_and(|v| v == "fine");
    let (times, hop): (&[f64], f64) = if fine {
        (&[0.0, 0.001, 0.002, 0.003, 0.004, 0.005, 0.006, 0.008, 0.01, 0.015, 0.02, 0.03, 0.04], 0.001)
    } else {
        (&[0.0, 0.005, 0.01, 0.02, 0.04, 0.08, 0.16, 0.32, 0.64, 1.28], 0.005)
    };
    let (centres, rows) = grid(x, sr, times, hop, 12, 50.0, 16_000.0);
    let head: Vec<String> = centres.iter().map(|c| format!("{:>5}", if *c < 1000.0 { format!("{c:.0}") } else { format!("{:.1}k", c / 1000.0) })).collect();
    println!("   ms {}", head.join(""));
    for (t, row) in times.iter().zip(rows) {
        let cells: Vec<String> = row.iter().map(|v| format!("{:>5.0}", v)).collect();
        println!("{:>5.0} {}", t * 1e3, cells.join(""));
    }
}

/// Noisiness (1 = a noise continuum, 0 = separate lines) per band and time span.
pub fn print_noisiness(x: &[f32], sr: f64) {
    let grid = noisiness_grid(x, sr);
    let bands: Vec<String> = NOISE_BANDS.iter().map(|(lo, hi)| format!("{:>8}", format!("{}-{}k", lo / 1000.0, hi / 1000.0))).collect();
    println!("noisiness     {}", bands.join(""));
    for (&(from, to), row) in NOISE_SPANS.iter().zip(&grid) {
        let cells: Vec<String> = row.iter().map(|v| v.map_or(format!("{:>8}", "-"), |v| format!("{v:>8.2}"))).collect();
        println!("{:>5.0}-{:<5.0}ms {}", from * 1e3, to * 1e3, cells.join(""));
    }
}
