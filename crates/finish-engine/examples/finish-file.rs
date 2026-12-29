//! Runs a recording through the effect and says how loud it got: for measuring on real mixes.
//!
//! `cargo run --release -p finish-engine --example finish-file -- IN.f32 OUT.f32 PRESET [KEY=VALUE...]`
//!
//! The files are bare 32-bit floats, left and right by turns, 48 kHz. What comes out is moved back by the
//! latency. A preset of the channel strip is called `Strip:NAME`, to compare.

use finish_engine::{db, params, presets, Finish, Settings};
use strip_engine::{loudness::integrated, truepeak::true_peak};

type Stereo = [Vec<f32>; 2];

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [from, to, preset, changes @ ..] = &args[..] else { return Err("finish-file IN OUT PRESET [KEY=VALUE...]".into()) };
    let bytes = std::fs::read(from).map_err(|e| format!("{from}: {e}"))?;
    let samples: Vec<f32> = bytes.chunks_exact(4).map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect();
    let side = |ch: usize| samples.iter().skip(ch).step_by(2).copied().collect::<Vec<f32>>();
    let x = [side(0), side(1)];
    let (out, share) = if let Some(other) = preset.strip_prefix("Strip:") {
        (strip(other, changes, x)?, 0.0)
    } else {
        finish(preset, changes, x)?
    };
    let loud = integrated(&out[0], &out[1], 48_000.0);
    let top = db(true_peak(&out[0]).max(true_peak(&out[1])));
    println!("{loud:.2} LUFS, true peak {top:.2} dB, peak to loudness {:.1}, most clipped {:.2} %", top - loud, 100.0 * share);
    let bytes: Vec<u8> = out[0].iter().zip(&out[1]).flat_map(|(l, r)| [l.to_le_bytes(), r.to_le_bytes()]).flatten().collect();
    std::fs::write(to, bytes).map_err(|e| format!("{to}: {e}"))
}

fn finish(preset: &str, changes: &[String], x: Stereo) -> Result<(Stereo, f32), String> {
    let mut settings = presets::find(preset).ok_or(format!("no preset {preset}"))?.settings();
    for change in changes {
        let (key, value) = change.split_once('=').ok_or("KEY=VALUE")?;
        settings.set(params::index_of(key).ok_or(format!("no parameter {key}"))?, value.parse().map_err(|_| "a number")?);
    }
    Ok(run(&settings, x))
}

/// The same through the strip, to compare.
fn strip(preset: &str, changes: &[String], mut x: Stereo) -> Result<Stereo, String> {
    let mut settings = strip_engine::presets::find(preset).ok_or(format!("no preset {preset}"))?.settings();
    for change in changes {
        let (key, value) = change.split_once('=').ok_or("KEY=VALUE")?;
        settings.set(strip_engine::params::index_of(key).ok_or(format!("no parameter {key}"))?, value.parse().map_err(|_| "a number")?);
    }
    let mut strip = strip_engine::Strip::new(48_000.0);
    strip.set(&settings);
    let late = strip.latency();
    x.iter_mut().for_each(|c| c.extend(vec![0.0; late]));
    let [l, r] = &mut x;
    strip.process(l, r, None);
    Ok(x.map(|c| c[late..].to_vec()))
}

fn run(settings: &Settings, mut x: Stereo) -> (Stereo, f32) {
    let mut finish = Finish::new(48_000.0);
    let late = finish.latency();
    x.iter_mut().for_each(|c| c.extend(vec![0.0; late]));
    finish.set(settings);
    let [l, r] = &mut x;
    let mut share = 0.0f32;
    for (l, r) in l.chunks_mut(512).zip(r.chunks_mut(512)) {
        finish.process(l, r);
        share = share.max(finish.telemetry().clipped);
    }
    (x.map(|c| c[late..].to_vec()), share)
}
