//! What the piano makes in numbers, for those who cannot listen: levels, brightness, partials and decays
//! over the keys. With `--write FOLDER` the phrases of the sounds as well.
//!
//!     piano-look [part of a name] [--brief] [--write FOLDER] [KEY=VALUE ...]

#[path = "../tests/common/spectrum.rs"]
mod spectrum;

use piano_engine::render::{engine, RenderNote};
use piano_engine::{presets, render, Note, Patch};
use spectrum::Spectrum;
use std::io::Write;

const SR: f64 = 48_000.0;

fn rms(x: &[f32]) -> f64 {
    10.0 * (x.iter().map(|v| f64::from(*v).powi(2)).sum::<f64>() / x.len().max(1) as f64).max(1e-18).log10()
}

fn one(patch: &Patch, key: u8, velocity: f32, held: f64, seconds: f64) -> Vec<f32> {
    let note = RenderNote { beat: 0.0, beats: held, key, velocity };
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

/// Loudness of every key, to even them out by.
fn keys(patch: &Patch) {
    for key in 21..=108u8 {
        println!("({key}.0, {:.1}),", rms(&one(patch, key, 0.7, 1.0, 0.3)));
    }
}

fn look(patch: &Patch, brief: bool) {
    for key in [24u8, 36, 48, 60, 72, 84, 96, 108] {
        let hz = piano_engine::keybed::hz(f64::from(key), f64::from(patch.values[0]));
        for velocity in [0.1f32, 0.2, 0.5, 1.0] {
            if brief {
                let x = one(patch, key, velocity, 1.2, 0.35);
                let start = Spectrum::of(&x[..4800], SR);
                let (long, first) = (Spectrum::of(&x, SR), hz * (1.0 + 0.0));
                let line: Vec<String> = (1..=10)
                    .map(|n| {
                        let b = piano_engine::keybed::stiffness(f64::from(key), f64::from(patch.values[0]));
                        let n = f64::from(n);
                        format!("{:.0}", long.at(n * hz * ((1.0 + b * n * n) / (1.0 + b)).sqrt()) - long.at(first))
                    })
                    .collect();
                println!("{key:>3} v{velocity:<4} {:>6.1} dB, middle {:>5.0} Hz, H1..10 {}", rms(&x[..14_400]), start.middle(), line.join(" "));
                continue;
            }
            let x = one(patch, key, velocity, 3.0, 3.8);
            let ms = |a: f64, b: f64| &x[(a * 48.0) as usize..(b * 48.0) as usize];
            let start = Spectrum::of(ms(0.0, 100.0), SR);
            let line: Vec<String> = (1..=12)
                .map(|n| format!("{:.0}", start.at(f64::from(n) * hz) - start.at(hz)))
                .collect();
            let over: Vec<String> = [(0.0, 10.0), (10.0, 60.0), (60.0, 150.0), (200.0, 400.0), (800.0, 1000.0), (1800.0, 2000.0), (2800.0, 3000.0), (3150.0, 3200.0), (3400.0, 3500.0)]
                .iter()
                .map(|(a, b)| format!("{:.0}", rms(ms(*a, *b))))
                .collect();
            let peak = 20.0 * x.iter().fold(1e-9f32, |m, v| m.max(v.abs())).log10();
            println!("{key:>3} v{velocity:<4} peak {peak:>5.1} middle {:>5.0} Hz  H1..12 {}  level {}", start.middle(), line.join(" "), over.join(" "));
        }
    }
    let mut e = engine(patch, SR);
    for key in [36, 43, 48, 52, 55, 60, 64, 67, 72, 76] {
        e.note_on(Note { key, channel: 0, id: None }, 0.9);
    }
    let (mut l, mut r) = ([0.0; 480], [0.0; 480]);
    let awake: Vec<String> = (0..500)
        .filter_map(|i| {
            e.process(&mut l, &mut r);
            [0, 10, 50, 100, 200, 499].contains(&i).then(|| e.partials().to_string())
        })
        .collect();
    println!("ten notes: partials awake at 0, .1, .5, 1, 2, 5 s: {}", awake.join(" "));
}

fn main() {
    let mut brief = false;
    let (mut part, mut folder, mut sets) = (String::new(), None, Vec::new());
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match (arg.as_str(), arg.split_once('=')) {
            ("--brief", _) => brief = true,
            ("--write", _) => folder = args.next(),
            (_, Some((key, value))) => sets.push((key.to_owned(), value.parse::<f32>().expect("a number"))),
            _ => part = arg,
        }
    }
    for p in presets::factory().iter().filter(|p| p.patch.name.contains(&part)) {
        let patch = sets.iter().fold(p.patch.clone(), |p, (key, value)| p.with(key, *value));
        println!("{}", patch.name);
        if part.is_empty() && brief {
            println!("{}", patch.name);
            keys(&patch);
            continue;
        }
        look(&patch, brief);
        if let Some(folder) = &folder {
            let sound = render(&patch, SR, &p.phrase.notes(), p.phrase.bpm, p.phrase.seconds());
            wav(&std::path::Path::new(folder).join(format!("{}.wav", patch.name)), &sound).expect("cannot write");
        }
    }
}
