//! Offline audition: a loop, a stab and a voice, all made here, dry and then through the machines. Writes
//! a WAV file.
//!
//! cargo run --release -p grit-engine --example grit-render -- OUT.wav [PRESET NAME]
//!
//! With the name of a factory preset, or a part of it, only that one is played.

use grit_engine::{factory_presets, render, Engine, Job, Model, Settings};
use std::f64::consts::TAU;
use std::time::Instant;

const SR: f64 = 48_000.0;
const BPM: f64 = 165.0;

type Stereo = [Vec<f32>; 2];

fn beats(n: f64) -> usize {
    (n * 60.0 / BPM * SR) as usize
}

/// The time in seconds since the latest of `hits` (beats within four) at `beat`.
fn since(beat: f64, hits: &[f64]) -> f64 {
    let bar = (beat / 4.0).floor() * 4.0;
    let all = hits.iter().map(|h| bar + h).chain(hits.iter().map(|h| bar - 4.0 + h));
    all.filter(|h| *h <= beat).map(|h| beat - h).fold(f64::INFINITY, f64::min) * 60.0 / BPM
}

/// Two bars of a broken beat.
fn drums() -> Stereo {
    let frames = beats(8.0);
    let mut seed = 0x2545_f491_4f6c_dd1du64;
    let mut noise = move || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed >> 11) as f64 / (1u64 << 52) as f64 - 1.0
    };
    let (mut l, mut r) = (Vec::new(), Vec::new());
    let (mut phase, mut low, mut last) = (0.0f64, 0.0f64, 0.0f64);
    for n in 0..frames {
        let beat = n as f64 / SR * BPM / 60.0;
        let kick = since(beat, &[0.0, 0.5, 2.5, 2.75]);
        phase += TAU * (52.0 + 130.0 * (-kick * 35.0).exp()) / SR;
        let white = noise();
        low += 0.35 * (white - low);
        let snare = since(beat, &[1.0, 1.75, 2.25, 3.0, 3.75]);
        let ghost = if snare == since(beat, &[1.0, 3.0]) { 1.0 } else { 0.35 };
        let hat = since(beat, &[0.0, 0.5, 1.0, 1.5, 2.0, 2.5, 3.0, 3.5]);
        let body = phase.sin() * (-kick * 9.0).exp() * 0.75;
        let rattle = ghost * (low * (-snare * 17.0).exp() * 0.8 + (TAU * 190.0 * snare).sin() * (-snare * 26.0).exp() * 0.4);
        let tick = (white - last) * (-hat * 60.0).exp() * 0.12;
        last = white;
        l.push((body + rattle + 0.6 * tick) as f32);
        r.push((body + 0.9 * rattle + tick) as f32);
    }
    [l, r]
}

/// A minor chord of detuned saws, hit on the off-beats.
fn stab() -> Stereo {
    let side = |detune: f64| {
        (0..beats(4.0))
            .map(|n| {
                let t = n as f64 / SR;
                let into = since(t * BPM / 60.0, &[0.0, 1.5, 2.5]);
                let chord: f64 = [220.0, 261.6, 329.6, 440.0]
                    .iter()
                    .map(|f| (1..12).map(|k| (TAU * f * detune * f64::from(k) * t).sin() / f64::from(k)).sum::<f64>())
                    .sum();
                (0.14 * chord * (-into * 7.0).exp()) as f32
            })
            .collect()
    };
    [side(0.997), side(1.003)]
}

/// Someone singing vowels, by formants.
fn voice() -> Stereo {
    let mut bands = [[0.0f64; 2]; 3];
    let mut phase = 0.0f64;
    let mono: Vec<f32> = (0..beats(8.0))
        .map(|n| {
            let t = n as f64 / SR;
            let glide = 0.5 - 0.5 * (TAU * t * 0.7).cos();
            let hz = 150.0 * (1.0 + 0.02 * (TAU * 5.2 * t).sin());
            // A pulse for each opening of the voice.
            phase += hz / SR;
            let pulse = if phase >= 1.0 { 1.0 } else { 0.0 };
            phase -= pulse;
            let formants = [(700.0 - 400.0 * glide, 0.9), (1_200.0 + 900.0 * glide, 0.6), (2_600.0, 0.35)];
            let sum: f64 = formants
                .iter()
                .zip(&mut bands)
                .map(|((f, gain), z)| {
                    let (radius, turn) = (0.992f64, TAU * f / SR);
                    let y = pulse + 2.0 * radius * turn.cos() * z[0] - radius * radius * z[1];
                    *z = [y, z[0]];
                    y * gain * turn.sin()
                })
                .sum();
            let words = (TAU * t * 1.4).sin().max(0.0).sqrt();
            (sum * words * 0.75) as f32
        })
        .collect();
    [mono.clone(), mono]
}

fn append(song: &mut Stereo, part: &[Vec<f32>]) {
    for (channel, new) in song.iter_mut().zip(part) {
        // A breath between two.
        channel.extend(new);
        channel.extend(std::iter::repeat_n(0.0, beats(1.0)));
    }
}

/// Live, over two rounds of the loop. A preset for holding catches the snare on the second beat of each
/// bar and keeps it to the end.
fn play(settings: Settings, source: &Stereo, holds: bool) -> Stereo {
    let mut engine = Engine::new(SR);
    engine.settings = settings;
    let mut out = source.clone();
    for channel in &mut out {
        channel.extend_from_within(..);
    }
    let [l, r] = &mut out;
    let step = beats(0.125);
    let caught = 8 + (settings.hold_beats * 8.0) as usize;
    for (i, (l, r)) in l.chunks_mut(step).zip(r.chunks_mut(step)).enumerate() {
        if holds && i % 32 == caught {
            engine.note_on(60);
        } else if i % 32 == 0 {
            engine.note_off(60);
        }
        engine.process(l, r, BPM);
    }
    out
}

fn write_wav(path: &str, [l, r]: &Stereo) -> std::io::Result<()> {
    let bytes = l.len() as u32 * 8;
    let mut file = Vec::with_capacity(bytes as usize + 44);
    file.extend(b"RIFF");
    file.extend((36 + bytes).to_le_bytes());
    file.extend(b"WAVEfmt ");
    file.extend(16u32.to_le_bytes());
    // 32-bit floating point, stereo.
    file.extend([3u16, 2].map(u16::to_le_bytes).concat());
    file.extend([SR as u32, SR as u32 * 8].map(u32::to_le_bytes).concat());
    file.extend([8u16, 32].map(u16::to_le_bytes).concat());
    file.extend(b"data");
    file.extend(bytes.to_le_bytes());
    file.extend(l.iter().zip(r).flat_map(|(l, r)| [l.to_le_bytes(), r.to_le_bytes()].concat()));
    std::fs::write(path, file)
}

fn main() {
    let mut args = std::env::args().skip(1);
    let path = args.next().expect("usage: grit-render OUT.wav [PRESET NAME]");
    let only = args.next().map(|name| name.to_lowercase());
    let (drums, stab, voice) = (drums(), stab(), voice());
    let mut song: Stereo = Default::default();
    let begun = Instant::now();
    let mut last: Option<&str> = None;
    for preset in factory_presets() {
        if only.as_ref().is_some_and(|only| !preset.name.to_lowercase().contains(only)) {
            continue;
        }
        let source = match preset.group {
            "Voices" => &voice,
            "Stabs" => &stab,
            _ => &drums,
        };
        if last != Some(preset.group) {
            println!("{:6.1} s  {}, dry", song[0].len() as f64 / SR, preset.group);
            append(&mut song, source);
            last = Some(preset.group);
        }
        println!("{:6.1} s  {}", song[0].len() as f64 / SR, preset.name);
        append(&mut song, &play(preset.settings, source, preset.group == "Hold"));
    }
    if only.is_none() {
        for (name, model, stretch, semitones) in [
            ("voice stretched to twice its length", Model::Rack12, 2.0, 0.0),
            ("drums a third slower, pitch kept", Model::Rack12, 1.33, 0.0),
            ("drums up five semitones by dropping samples", Model::Drum12, 1.0, 5.0),
        ] {
            println!("{:6.1} s  whole sample: {name}", song[0].len() as f64 / SR);
            let source = if name.starts_with("voice") { &voice } else { &drums };
            append(&mut song, &render(source, SR, &Job { settings: Settings { model, ..Settings::default() }, stretch, semitones }));
        }
    }
    let seconds = song[0].len() as f64 / SR;
    println!("{seconds:.0} s of sound in {:.2} s", begun.elapsed().as_secs_f64());
    write_wav(&path, &song).expect("cannot write the file");
}
