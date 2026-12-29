//! What the factory sounds are made of, in numbers, for those who cannot listen: levels, partials,
//! brightness and decays. With a folder it writes the phrases there as well.
//!
//!     glass-look [part of a name] [--key N] [--write FOLDER]

#[path = "../tests/common/spectrum.rs"]
mod spectrum;

use glass_engine::render::RenderNote;
use glass_engine::{presets, render, Patch};
use spectrum::Spectrum;
use std::io::Write;

const SR: f64 = 48_000.0;

fn rms(x: &[f32]) -> f64 {
    10.0 * (x.iter().map(|v| f64::from(*v).powi(2)).sum::<f64>() / x.len().max(1) as f64).max(1e-18).log10()
}

fn one(patch: &Patch, key: u8, velocity: f32, seconds: f64) -> Vec<f32> {
    let note = RenderNote { beat: 0.0, beats: 0.8 * seconds, key, velocity };
    let [l, r] = render(patch, SR, &[note], 60.0, seconds);
    l.iter().zip(&r).map(|(l, r)| 0.5 * (l + r)).collect()
}

fn wav(path: &std::path::Path, [l, r]: &[Vec<f32>; 2]) -> std::io::Result<()> {
    let mut f = std::io::BufWriter::new(std::fs::File::create(path)?);
    let bytes = (l.len() * 8) as u32;
    f.write_all(b"RIFF")?;
    f.write_all(&(36 + bytes).to_le_bytes())?;
    f.write_all(b"WAVEfmt ")?;
    f.write_all(&16u32.to_le_bytes())?;
    f.write_all(&[3, 0, 2, 0])?;
    f.write_all(&(SR as u32).to_le_bytes())?;
    f.write_all(&(SR as u32 * 8).to_le_bytes())?;
    f.write_all(&[8, 0, 32, 0])?;
    f.write_all(b"data")?;
    f.write_all(&bytes.to_le_bytes())?;
    for (l, r) in l.iter().zip(r) {
        f.write_all(&l.to_le_bytes())?;
        f.write_all(&r.to_le_bytes())?;
    }
    f.flush()
}

fn main() {
    let (mut part, mut key, mut folder) = (String::new(), None, None);
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--key" => key = args.next().and_then(|k| k.parse::<u8>().ok()),
            "--write" => folder = args.next(),
            _ => part = arg,
        }
    }
    for p in presets::factory().iter().filter(|p| p.patch.name.contains(&part)) {
        let key = key.unwrap_or(if p.patch.group == "Basses" { 36 } else { 60 });
        let hz = 440.0 * 2f64.powf((f64::from(key) - 69.0) / 12.0);
        println!("{} (key {key})", p.patch.name);
        for velocity in [0.25, 0.6, 1.0] {
            let x = one(&p.patch, key, velocity, 2.5);
            let ms = |a: f64, b: f64| &x[(a * 48.0) as usize..(b * 48.0) as usize];
            let (start, late) = (Spectrum::of(ms(0.0, 86.0), SR), Spectrum::of(ms(1000.0, 1175.0), SR));
            let first = start.at(hz);
            let partials: Vec<String> = [1, 2, 3, 4, 5, 6, 8, 10, 13, 15, 20].iter().map(|n| format!("{:.0}", start.at(f64::from(*n) * hz) - first)).collect();
            let over: Vec<String> = [(0.0, 10.0), (10.0, 30.0), (30.0, 80.0), (80.0, 250.0), (250.0, 500.0), (500.0, 1000.0), (1000.0, 2000.0), (2100.0, 2300.0)]
                .iter()
                .map(|(a, b)| format!("{:.0}", rms(ms(*a, *b))))
                .collect();
            println!("  v{velocity:<4} mean {:>5.0} Hz, at 1 s {:>5.0}   H1..6 8 10 13 15 20: {}   level: {}", start.middle(), late.middle(), partials.join(" "), over.join(" "));
        }
        if let Some(folder) = &folder {
            let sound = render(&p.patch, SR, &p.phrase.notes(), p.phrase.bpm, p.phrase.seconds());
            wav(&std::path::Path::new(folder).join(format!("{}.wav", p.patch.name)), &sound).expect("cannot write");
        }
    }
}
