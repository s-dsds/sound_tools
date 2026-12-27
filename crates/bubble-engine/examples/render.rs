//! Renders factory sounds, each with a phrase that suits it, to a WAV file (32-bit float, stereo,
//! 48 kHz).
//!
//! `cargo run --release -p bubble-engine --example bubble-render -- OUT.wav [--preset NAME]... [--list]`
//!
//! Without `--preset` all of them, one after the other. `--list` prints them with their levels.

use bubble_engine::{factory, render, Preset};

const SR: f64 = 48_000.0;

fn main() {
    if let Err(e) = run() {
        eprintln!("{e}");
        std::process::exit(1);
    }
}

fn play(preset: &Preset) -> [Vec<f32>; 2] {
    let line = preset.phrase.line();
    render(&preset.patch, SR, &line.notes, &line.changes, line.bpm, line.beats * 60.0 / line.bpm + 1.2)
}

fn run() -> Result<(), String> {
    let mut args = std::env::args().skip(1);
    let (mut out, mut wanted, mut list) = (None, Vec::new(), false);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--preset" => wanted.push(args.next().ok_or("--preset needs a name")?),
            "--list" => list = true,
            _ if out.is_none() && !arg.starts_with("--") => out = Some(arg),
            _ => return Err(format!("{arg}?")),
        }
    }
    if let Some(name) = wanted.iter().find(|name| !factory().iter().any(|p| p.patch.name.eq_ignore_ascii_case(name))) {
        return Err(format!("there is no preset {name}"));
    }
    let chosen = |p: &&Preset| wanted.is_empty() || wanted.iter().any(|name| p.patch.name.eq_ignore_ascii_case(name));
    let mut sound = [Vec::new(), Vec::new()];
    for preset in factory().iter().filter(chosen) {
        let one = play(preset);
        if list {
            let peak = one.iter().flatten().fold(0.0f32, |m, v| m.max(v.abs()));
            println!("{:14} {:26} {:5.1} s, peak {:5.1} dB", preset.patch.category, preset.patch.name, one[0].len() as f64 / SR, 20.0 * peak.log10());
        }
        sound.iter_mut().zip(one).for_each(|(all, one)| all.extend(one));
    }
    match out {
        Some(out) => std::fs::write(&out, wav(&sound)).map_err(|e| format!("{out}: {e}")),
        None if list => Ok(()),
        None => Err("where to? bubble-render OUT.wav [--preset NAME]... [--list]".into()),
    }
}

fn wav(sound: &[Vec<f32>; 2]) -> Vec<u8> {
    let bytes = (sound[0].len() * 8) as u32;
    let mut w = Vec::with_capacity(bytes as usize + 44);
    w.extend(b"RIFF");
    w.extend((36 + bytes).to_le_bytes());
    w.extend(b"WAVEfmt ");
    w.extend(16u32.to_le_bytes());
    // Float, two channels.
    w.extend([3u16, 2].map(u16::to_le_bytes).as_flattened());
    w.extend([SR as u32, SR as u32 * 8].map(u32::to_le_bytes).as_flattened());
    w.extend([8u16, 32].map(u16::to_le_bytes).as_flattened());
    w.extend(b"data");
    w.extend(bytes.to_le_bytes());
    w.extend(sound[0].iter().zip(&sound[1]).flat_map(|(l, r)| [*l, *r]).flat_map(f32::to_le_bytes));
    w
}
