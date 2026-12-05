//! Offline audition: holds each factory pad for a bar (with a bar of dry after each), then lets
//! Chaos play for 8 bars, over a file, and writes the result as a WAV at the file's sample rate.
//! The file loops if the demo is longer. Prints, per section, the levels, where the output
//! returns to the input bit for bit, and the CPU load.
//!
//! cargo run --release -p glitch-engine --example glitch-render -- in.flac out.wav [bpm]

use glitch_engine::{factory, Engine, Transport, PADS};
use scratch_engine::loader;
use std::io::Write;
use std::time::{Duration, Instant};

/// Chaos amount for the last section.
const CHAOS: f32 = 0.6;
const CHAOS_BARS: f64 = 8.0;
const BLOCK: usize = 256;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 3 {
        eprintln!("usage: glitch-render <input> <output.wav> [bpm]");
        std::process::exit(2);
    }
    let bpm: f64 = args.get(3).map_or(Ok(120.0), |s| s.parse())?;
    let sample = loader::load(std::path::Path::new(&args[1]))?;
    let sr = sample.sample_rate();
    eprintln!("loaded {:.1} s, {} ch, {} Hz", sample.duration(), sample.channels().len(), sr);
    let channels = sample.channels();
    let (left_in, right_in) = (&channels[0], channels.get(1).unwrap_or(&channels[0]));
    let frames_in = left_in.len();
    let input = |i: usize| [left_in[i % frames_in], right_in[i % frames_in]];

    let mut engine = Engine::new(sr);
    let bar_frames = 4.0 * 60.0 / bpm * sr;
    let at_bar = |bar: f64| (bar * bar_frames).round() as usize;
    let mut out: Vec<[f32; 2]> = Vec::new();
    // Time spent on each block, by block.
    let mut spent: Vec<Duration> = Vec::new();
    let (mut left, mut right) = ([0.0f32; BLOCK], [0.0f32; BLOCK]);
    let mut render = |engine: &mut Engine, until: usize| {
        while out.len() < until {
            let n = BLOCK.min(until - out.len());
            for k in 0..n {
                [left[k], right[k]] = input(out.len() + k);
            }
            let beat = out.len() as f64 / bar_frames * 4.0;
            let started = Instant::now();
            engine.process(&mut left[..n], &mut right[..n], Transport { bpm, beat: Some(beat) });
            let elapsed = started.elapsed();
            // Blocks are cut short at section ends; spread their cost over their frames.
            for _ in 0..n {
                spent.push(elapsed / n as u32);
            }
            out.extend(left[..n].iter().zip(&right[..n]).map(|(l, r)| [*l, *r]));
        }
    };

    // (name, first bar, bars)
    let mut sections: Vec<(String, f64, f64)> = vec![("dry".into(), 0.0, 1.0)];
    let mut bar = 1.0;
    render(&mut engine, at_bar(bar));
    for (i, (name, _)) in factory().iter().enumerate() {
        engine.pad_on(i);
        render(&mut engine, at_bar(bar + 1.0));
        engine.pad_off(i);
        render(&mut engine, at_bar(bar + 2.0));
        sections.push((format!("{i:>2} {name}"), bar, 1.0));
        sections.push((format!("   after {name}"), bar + 1.0, 1.0));
        bar += 2.0;
    }
    engine.controls.chaos = CHAOS;
    let chaos_start = bar;
    let mut fired = [0usize; PADS];
    let mut last = 0u32;
    while bar < chaos_start + CHAOS_BARS {
        bar = (bar + 1.0 / 16.0).min(chaos_start + CHAOS_BARS);
        render(&mut engine, at_bar(bar));
        let now = engine.telemetry().chaos;
        for (p, count) in fired.iter_mut().enumerate() {
            if now & !last & 1 << p != 0 {
                *count += 1;
            }
        }
        last = now;
    }
    sections.push((format!("chaos {CHAOS}"), chaos_start, CHAOS_BARS));
    engine.controls.chaos = 0.0;
    render(&mut engine, at_bar(bar + 1.0));
    sections.push(("   after chaos".into(), bar, 1.0));

    let seconds = out.len() as f64 / sr;
    let total: Duration = spent.iter().sum();
    eprintln!(
        "processed {seconds:.1} s in {:.1} ms: {:.2}% of one core in real time",
        total.as_secs_f64() * 1e3,
        100.0 * total.as_secs_f64() / seconds,
    );
    eprintln!(
        "{:<24} {:>6} {:>7} {:>7} {:>7} {:>7} {:>9} {:>6}",
        "section", "peak", "at (s)", "rms in", "out", "diff", "dry after", "cpu %"
    );
    for (name, first, bars) in sections {
        let range = at_bar(first)..at_bar(first + bars).min(out.len());
        let section = &out[range.clone()];
        let dry: Vec<[f32; 2]> = range.clone().map(input).collect();
        let rms = |f: &dyn Fn(usize, usize) -> f32| {
            let sum: f64 = (0..section.len()).map(|i| (0..2).map(|c| f64::from(f(i, c)).powi(2)).sum::<f64>()).sum();
            (sum / (2 * section.len()).max(1) as f64).sqrt()
        };
        let (peak_at, peak) = section
            .iter()
            .enumerate()
            .map(|(i, f)| (i, f[0].abs().max(f[1].abs())))
            .fold((0, 0.0f32), |best, x| if x.1 > best.1 { x } else { best });
        // From here to the end of the section the output is the input, bit for bit.
        let exact_from = section.iter().zip(&dry).rposition(|(o, d)| o.map(f32::to_bits) != d.map(f32::to_bits)).map_or(0, |i| i + 1);
        let dry_after =
            if exact_from < section.len() { format!("{:.0} ms", exact_from as f64 / sr * 1e3) } else { "never".to_string() };
        let cpu: Duration = spent[range.clone()].iter().sum();
        eprintln!(
            "{:<24} {:>6.3} {:>7.2} {:>7.4} {:>7.4} {:>7.4} {:>9} {:>6.2}",
            name,
            peak,
            (range.start + peak_at) as f64 / sr,
            rms(&|i, c| dry[i][c]),
            rms(&|i, c| section[i][c]),
            rms(&|i, c| section[i][c] - dry[i][c]),
            dry_after,
            100.0 * cpu.as_secs_f64() / (section.len() as f64 / sr),
        );
    }
    let names = factory();
    let fired: Vec<String> =
        fired.iter().enumerate().filter(|(_, &n)| n > 0).map(|(p, n)| format!("{} x{n}", names[p].0)).collect();
    eprintln!("chaos fired: {}", fired.join(", "));

    let mut file = std::io::BufWriter::new(std::fs::File::create(&args[2])?);
    let data_len = (out.len() * 4) as u32;
    let rate = sr.round() as u32;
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
            file.write_all(&((v.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes())?;
        }
    }
    eprintln!("wrote {}", args[2]);
    Ok(())
}
