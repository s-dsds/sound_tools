//! Renders a patch to a WAV file (32-bit float, stereo, 48 kHz).
//!
//! `cargo run --release -p bass-engine --example growl-render -- OUT.wav [--patch FILE|NAME]
//! [--bpm N] [--seconds N] [--notes F1:0:4,C6:2:1] [--resample] [--save FILE.growl] [--list]`
//!
//! A note is KEY:BEAT:BEATS or KEY:BEAT:BEATS:VELOCITY, the key by name (C4 = 60) or number.

use bass_engine::{factory_patches, render, resample, Patch, RenderNote};
use dsp_kit::spec::{Shape, Spec};

const KEY: Spec = Spec { key: "key", name: "Key", min: 0.0, max: 127.0, default: 29.0, shape: Shape::Key { off: false }, hint: "" };

fn main() {
    if let Err(e) = run() {
        eprintln!("{e}");
        std::process::exit(1);
    }
}

fn run() -> Result<(), String> {
    let mut args = std::env::args().skip(1);
    let (mut out, mut patch, mut bpm, mut seconds, mut notes) = (None, Patch::init(), 140.0, None, None);
    let (mut again, mut save) = (false, None);
    while let Some(arg) = args.next() {
        let mut value = || args.next().ok_or(format!("{arg} needs a value"));
        match arg.as_str() {
            "--patch" => patch = find(&value()?)?,
            "--bpm" => bpm = number(&value()?)?,
            "--seconds" => seconds = Some(number(&value()?)?),
            "--notes" => notes = Some(value()?.split(',').map(note).collect::<Result<Vec<_>, _>>()?),
            "--resample" => again = true,
            "--save" => save = Some(value()?),
            "--list" => {
                factory_patches().iter().for_each(|p| println!("{} ({})", p.name, p.category));
                return Ok(());
            }
            _ if out.is_none() && !arg.starts_with("--") => out = Some(arg),
            _ => return Err(format!("{arg}?")),
        }
    }
    let out = out.ok_or("where to? growl-render OUT.wav [--patch FILE|NAME] [--bpm N] [--seconds N] [--notes F1:0:4,...]")?;
    if again {
        patch = resample(&patch);
    }
    if let Some(file) = save {
        std::fs::write(&file, patch.to_json()).map_err(|e| format!("{file}: {e}"))?;
    }
    let notes = notes.unwrap_or_else(|| {
        [(29, 0.0, 3.5), (29, 4.0, 1.5), (32, 6.0, 1.5), (27, 8.0, 3.5)]
            .map(|(key, beat, beats)| RenderNote { beat, beats, key, velocity: 0.9 })
            .to_vec()
    });
    let end = notes.iter().map(|n| n.beat + n.beats).fold(0.0, f64::max) * 60.0 / bpm;
    let sound = render(&patch, 48_000.0, &notes, bpm, seconds.unwrap_or(end + 0.5));
    let peak = sound.iter().flatten().fold(0.0f32, |p, x| p.max(x.abs()));
    println!("{}: {:.2} s, peak {:.1} dB", patch.name, sound[0].len() as f64 / 48_000.0, 20.0 * peak.max(1e-9).log10());
    std::fs::write(&out, wav(&sound)).map_err(|e| format!("{out}: {e}"))
}

fn number(text: &str) -> Result<f64, String> {
    text.parse().map_err(|_| format!("{text} is no number"))
}

fn note(text: &str) -> Result<RenderNote, String> {
    let bad = || format!("{text}: a note is KEY:BEAT:BEATS");
    let parts: Vec<&str> = text.split(':').collect();
    let [key, beat, beats, velocity @ ..] = parts.as_slice() else { return Err(bad()) };
    Ok(RenderNote {
        key: KEY.parse(key).ok_or_else(bad)? as u8,
        beat: number(beat)?,
        beats: number(beats)?,
        velocity: velocity.first().map_or(Ok(0.9), |v| number(v))? as f32,
    })
}

fn find(name: &str) -> Result<Patch, String> {
    if let Some(p) = factory_patches().iter().find(|p| p.name.eq_ignore_ascii_case(name)) {
        return Ok(p.clone());
    }
    let bytes = std::fs::read(name).map_err(|e| format!("{name}: no factory patch, and no file ({e})"))?;
    Patch::from_json(&bytes).map_err(|e| format!("{name}: {e}"))
}

fn wav(sound: &[Vec<f32>; 2]) -> Vec<u8> {
    let data: Vec<u8> = sound[0].iter().zip(&sound[1]).flat_map(|(l, r)| [*l, *r]).flat_map(f32::to_le_bytes).collect();
    let mut w = Vec::with_capacity(data.len() + 44);
    w.extend(b"RIFF");
    w.extend((36 + data.len() as u32).to_le_bytes());
    w.extend(b"WAVEfmt ");
    w.extend(16u32.to_le_bytes());
    // Float, two channels.
    w.extend(3u16.to_le_bytes());
    w.extend(2u16.to_le_bytes());
    w.extend(48_000u32.to_le_bytes());
    w.extend((48_000u32 * 8).to_le_bytes());
    w.extend(8u16.to_le_bytes());
    w.extend(32u16.to_le_bytes());
    w.extend(b"data");
    w.extend((data.len() as u32).to_le_bytes());
    w.extend(data);
    w
}
