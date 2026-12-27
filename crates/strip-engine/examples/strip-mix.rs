//! Renders a test mix (drums and a bass) dry and through some presets, and prints peak and loudness.
//!
//! `cargo run --release -p strip-engine --example strip-mix -- FOLDER [PRESET...]`

use bass_engine::{factory_patches, render, RenderNote};
use drum_synth::{factory_kit, Hit};
use strip_engine::loudness::integrated;
use strip_engine::params::OUT_GAIN;
use strip_engine::truepeak::true_peak;
use strip_engine::{presets, Settings, Strip};

const SR: f64 = 48_000.0;
const BPM: f64 = 140.0;
const BARS: usize = 8;

type Stereo = [Vec<f32>; 2];

fn main() {
    if let Err(e) = run() {
        eprintln!("{e}");
        std::process::exit(1);
    }
}

/// The hits of one drum: a letter is a loud one, a dot nothing, a comma a soft one.
fn drum(pad: usize, steps: &str, frames: usize) -> Stereo {
    let kit = factory_kit();
    let step = 60.0 / BPM / 4.0 * SR;
    let mut out = [vec![0.0; frames], vec![0.0; frames]];
    for (i, c) in steps.chars().cycle().take(BARS * 16).enumerate().filter(|(_, c)| *c != '.') {
        let hit = Hit { velocity: if c == ',' { 0.4 } else { 0.95 }, tune: 0.0, vary: (i * 7 % 10) as f32 / 10.0, seed: i as u32 };
        let (l, r) = drum_synth::render(&kit[pad].1, hit, SR, 2.0);
        let at = (i as f64 * step) as usize;
        for (out, x) in out.iter_mut().zip([l, r]) {
            out[at..].iter_mut().zip(x).for_each(|(o, x)| *o += x);
        }
    }
    out
}

fn add(to: &mut Stereo, x: &Stereo, level: f64) {
    let g = 10f64.powf(level / 20.0) as f32;
    to.iter_mut().zip(x).for_each(|(to, x)| to.iter_mut().zip(x).for_each(|(o, x)| *o += g * x));
}

/// Through the strip, and back in time by its latency.
fn through(settings: &Settings, x: &Stereo, key: Option<&Stereo>) -> Stereo {
    let mut strip = Strip::new(SR);
    let late = strip.latency();
    let mut out = x.clone().map(|mut c| {
        c.extend(vec![0.0; late]);
        c
    });
    let key = key.cloned().map(|k| k.map(|mut c| {
        c.extend(vec![0.0; late]);
        c
    }));
    strip.set(settings);
    let [l, r] = &mut out;
    strip.process(l, r, key.as_ref().map(|k| [&k[0][..], &k[1][..]]));
    out.map(|c| c[late..].to_vec())
}

fn report(name: &str, x: &Stereo, folder: &str) -> Result<(), String> {
    let peak = 20.0 * true_peak(&x[0]).max(true_peak(&x[1])).max(1e-9).log10();
    let loud = integrated(&x[0], &x[1], SR);
    println!("{name:28} true peak {peak:6.2} dB  loudness {loud:6.1} LUFS  peak to loudness {:5.1}", peak - loud);
    let file = format!("{folder}/{}.wav", name.to_lowercase().replace(' ', "-"));
    std::fs::write(&file, wav(x)).map_err(|e| format!("{file}: {e}"))
}

fn run() -> Result<(), String> {
    let mut args = std::env::args().skip(1);
    let folder = args.next().ok_or("where to? strip-mix FOLDER [PRESET...]")?;
    let named: Vec<String> = args.collect();
    let seconds = BARS as f64 * 4.0 * 60.0 / BPM + 1.0;
    let frames = (seconds * SR) as usize;

    let kick = drum(0, "x.....x...x.....", frames);
    let mut drums = kick.clone();
    add(&mut drums, &drum(2, "....x.......x..,", frames), -2.0);
    add(&mut drums, &drum(6, "x,x,x,x,x,x,x,x,", frames), -8.0);
    let patch = &factory_patches()[0];
    let notes: Vec<RenderNote> = (0..BARS * 2)
        .map(|i| RenderNote { beat: 2.0 * i as f64, beats: 1.8, key: [29, 29, 32, 27][i % 4], velocity: 0.9 })
        .collect();
    let mut bass = render(patch, SR, &notes, BPM, seconds);
    bass.iter_mut().for_each(|c| c.resize(frames, 0.0));

    let find = |name: &str| presets().iter().find(|p| p.name.eq_ignore_ascii_case(name)).ok_or(format!("no preset {name}"));
    // The rough mix: the bass against the drums as it comes, peaks near -3 dB as songs reach a master.
    let rough = |bass: &Stereo| {
        let mut mix = [vec![0.0; frames], vec![0.0; frames]];
        add(&mut mix, &drums, -1.0);
        add(&mut mix, bass, -2.0);
        mix
    };
    let dry = rough(&bass);
    report("dry", &dry, &folder)?;
    let ducked = through(&find("Bass Ducked by Key")?.settings(), &bass, Some(&kick));
    let mix = rough(&ducked);
    report("bass ducked", &mix, &folder)?;
    let names: Vec<&str> = if named.is_empty() {
        vec!["Clean Master", "Loud Master", "Dub Master", "Rave Master", "Warm Tape Master", "Drum Bus"]
    } else {
        named.iter().map(String::as_str).collect()
    };
    for name in names {
        let x = if name == "Drum Bus" { &drums } else { &mix };
        report(name, &through(&find(name)?.settings(), x, Some(&kick)), &folder)?;
    }
    // How loud it gets with the output turned down to where the dry mix was: what is left of the punch.
    let quiet = find("Loud Master")?.settings().with(OUT_GAIN, -8.0);
    report("loud master turned down", &through(&quiet, &mix, None), &folder)
}

/// 32-bit float, stereo.
fn wav(x: &Stereo) -> Vec<u8> {
    let bytes = (x[0].len() * 8) as u32;
    let mut out = Vec::with_capacity(44 + bytes as usize);
    out.extend(b"RIFF");
    out.extend((36 + bytes).to_le_bytes());
    out.extend(b"WAVEfmt ");
    out.extend(16u32.to_le_bytes());
    out.extend(3u16.to_le_bytes());
    out.extend(2u16.to_le_bytes());
    out.extend((SR as u32).to_le_bytes());
    out.extend((SR as u32 * 8).to_le_bytes());
    out.extend(8u16.to_le_bytes());
    out.extend(32u16.to_le_bytes());
    out.extend(b"data");
    out.extend(bytes.to_le_bytes());
    for (l, r) in x[0].iter().zip(&x[1]) {
        out.extend(l.to_le_bytes());
        out.extend(r.to_le_bytes());
    }
    out
}
