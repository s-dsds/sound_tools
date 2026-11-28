//! Offline audition: plays every factory move on a file and writes the result as a WAV.
//!
//! cargo run --release -p scratch-engine --features decode --example render -- in.flac out.wav [cue_seconds] [bpm]

use scratch_engine::{factory_moves, loader, Engine, Program};
use std::io::Write;
use std::sync::Arc;

const SR: f64 = 48_000.0;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 3 {
        eprintln!("usage: render <input> <output.wav> [cue_seconds] [bpm]");
        std::process::exit(2);
    }
    let cue: f64 = args.get(3).map_or(Ok(1.0), |s| s.parse())?;
    let bpm: f64 = args.get(4).map_or(Ok(100.0), |s| s.parse())?;
    let sample = loader::load(std::path::Path::new(&args[1]))?;
    eprintln!("loaded {:.1} s, {} ch, {} Hz", sample.duration(), sample.channels().len(), sample.sample_rate());

    let defs = factory_moves();
    let mut engine = Engine::new(SR);
    engine.set_program(Arc::new(Program {
        cues: vec![cue],
        moves: defs.iter().map(|m| m.compile()).collect(),
        ..Program::default()
    }));
    engine.set_sample(Some(Arc::new(sample)));

    let beat = 60.0 / bpm;
    let mut out: Vec<f32> = Vec::new();
    let mut render = |engine: &mut Engine, seconds: f64| {
        let (mut l, mut r) = ([0.0f32; 64], [0.0f32; 64]);
        for _ in 0..(seconds * SR / 64.0).round() as usize {
            engine.process(&mut l, &mut r, bpm);
            out.extend(l.iter().zip(&r).flat_map(|(a, b)| [*a, *b]));
        }
    };
    // The untouched sound first, then each move held for two bars with a beat of rest.
    engine.controls.motor = true;
    engine.select_cue(0);
    render(&mut engine, 4.0 * beat);
    engine.controls.motor = false;
    render(&mut engine, 2.0 * beat);
    for (i, def) in defs.iter().enumerate() {
        eprintln!("{:>2}  {}", i, def.name);
        engine.note_on(60 + i as u8);
        render(&mut engine, 7.5 * beat);
        engine.note_off(60 + i as u8);
        render(&mut engine, 2.5 * beat);
    }

    let mut file = std::io::BufWriter::new(std::fs::File::create(&args[2])?);
    let data_len = (out.len() * 2) as u32;
    file.write_all(b"RIFF")?;
    file.write_all(&(36 + data_len).to_le_bytes())?;
    file.write_all(b"WAVEfmt ")?;
    file.write_all(&16u32.to_le_bytes())?;
    file.write_all(&1u16.to_le_bytes())?; // PCM
    file.write_all(&2u16.to_le_bytes())?;
    file.write_all(&(SR as u32).to_le_bytes())?;
    file.write_all(&(SR as u32 * 4).to_le_bytes())?;
    file.write_all(&4u16.to_le_bytes())?;
    file.write_all(&16u16.to_le_bytes())?;
    file.write_all(b"data")?;
    file.write_all(&data_len.to_le_bytes())?;
    for v in out {
        file.write_all(&((v.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes())?;
    }
    eprintln!("wrote {}", args[2]);
    Ok(())
}
