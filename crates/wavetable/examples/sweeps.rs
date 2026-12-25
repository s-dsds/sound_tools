//! Renders every factory table (or those named) at F1 with the position going 0 -> 1 -> 0 in a
//! second, as WAV files to look at and listen to, and prints how much each one moves.
//! `cargo run --release -p wavetable --example sweeps -- <folder> [key...]`

use std::io::Write;
use wavetable::*;

const RATE: usize = 96_000;

fn main() -> std::io::Result<()> {
    let mut args = std::env::args().skip(1);
    let folder = std::path::PathBuf::from(args.next().unwrap_or("sweeps".into()));
    let wanted: Vec<String> = args.collect();
    std::fs::create_dir_all(&folder)?;
    println!("{:16} {:>6} {:>6} {:>6}  peak rms  build ms  MB", "table", "level", "range", "moves");
    for t in factory_tables().iter().filter(|t| wanted.is_empty() || wanted.iter().any(|w| w == t.key)) {
        let clock = std::time::Instant::now();
        let table = factory(t.key).expect("listed");
        let built = clock.elapsed().as_millis();
        let mut target = OscTarget {
            hz: 43.6535, pos: 0.0, warp: Warp::Off, warp_amount: 0.0, fm_mode: FmMode::Phase, fm: 0.0,
            unison: 1, detune: 0.0, spread: 0.0, gain: [1.0; 2],
        };
        let mut osc = Osc::new(RATE as f64);
        osc.start(&target, 0.0, 0.0, 1);
        let mut wave = Vec::new();
        while wave.len() < RATE {
            let x = (wave.len() + 32) as f32 / RATE as f32;
            target.pos = 1.0 - (2.0 * x - 1.0).abs();
            let (mut l, mut r, mut m) = ([0.0; 32], [0.0; 32], [0.0; 32]);
            osc.render(&table, &target, None, [&mut l, &mut r], &mut m);
            wave.extend(m);
        }
        write_wav(&folder.join(format!("{}.wav", t.key)), &wave)?;
        let peak = wave.iter().fold(0.0f32, |m, v| m.max(v.abs()));
        let rms = (wave.iter().map(|v| v * v).sum::<f32>() / wave.len() as f32).sqrt();
        let (range, moves) = movement(&table);
        let level = 20.0 * rms.log10();
        println!("{:16} {level:6.1} {range:6.1} {moves:6.1}  {peak:4.2} {rms:4.2} {built:6}  {:.1}", t.key, table.bytes() as f64 / 1e6);
    }
    Ok(())
}

/// How far third-octave bands between 300 Hz and 4 kHz swing over the table (mean, in dB), and how
/// far they travel in total.
fn movement(table: &Wavetable) -> (f64, f64) {
    const STEPS: usize = 48;
    let bands: Vec<(usize, usize)> = (0..11).map(|b| 300.0 * 2f64.powf(b as f64 / 3.0) / 43.65).map(|h| (h as usize, (h * 1.26) as usize)).collect();
    let mut levels = vec![Vec::new(); bands.len()];
    for k in 0..STEPS {
        let mut cycle = [0.0f32; 1024];
        table.draw(k as f32 / (STEPS - 1) as f32, &mut cycle);
        for (level, (from, to)) in levels.iter_mut().zip(&bands) {
            let power: f64 = (*from..*to)
                .map(|h| {
                    let (mut re, mut im) = (0.0, 0.0);
                    for (i, v) in cycle.iter().enumerate() {
                        let (s, c) = (std::f64::consts::TAU * ((h * i) % 1024) as f64 / 1024.0).sin_cos();
                        re += f64::from(*v) * c;
                        im += f64::from(*v) * s;
                    }
                    (re * re + im * im) / (512.0 * 512.0)
                })
                .sum();
            level.push(10.0 * (power + 1e-7).log10());
        }
    }
    let n = levels.len() as f64;
    let range = levels.iter().map(|l| l.iter().fold(-200.0f64, |m, v| m.max(*v)) - l.iter().fold(200.0f64, |m, v| m.min(*v))).sum::<f64>() / n;
    let moves = levels.iter().map(|l| l.windows(2).map(|w| (w[1] - w[0]).abs()).sum::<f64>()).sum::<f64>() / n;
    (range, moves)
}

fn write_wav(path: &std::path::Path, wave: &[f32]) -> std::io::Result<()> {
    let mut f = std::io::BufWriter::new(std::fs::File::create(path)?);
    let bytes = wave.len() as u32 * 4;
    f.write_all(b"RIFF")?;
    f.write_all(&(36 + bytes).to_le_bytes())?;
    f.write_all(b"WAVEfmt ")?;
    f.write_all(&16u32.to_le_bytes())?;
    // 32-bit float, mono.
    for v in [3u16, 1] {
        f.write_all(&v.to_le_bytes())?;
    }
    f.write_all(&(RATE as u32).to_le_bytes())?;
    f.write_all(&(RATE as u32 * 4).to_le_bytes())?;
    for v in [4u16, 32] {
        f.write_all(&v.to_le_bytes())?;
    }
    f.write_all(b"data")?;
    f.write_all(&bytes.to_le_bytes())?;
    wave.iter().try_for_each(|v| f.write_all(&v.to_le_bytes()))
}
