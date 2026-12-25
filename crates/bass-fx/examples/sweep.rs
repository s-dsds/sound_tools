//! Sweeps every filter and effect over a saw at F1 and writes WAVs and, with ffmpeg on the PATH,
//! spectrograms. `cargo run --release -p bass-fx --example sweep -- <directory> [name part]`

mod common;
use bass_fx::*;
use common::*;
use std::path::{Path, PathBuf};
use std::process::Command;

const SR: f64 = 96_000.0;
const SECONDS: f64 = 4.0;

fn save(dir: &Path, name: &str, l: &[f32], r: &[f32], sr: f64) {
    let wav: PathBuf = dir.join(format!("{name}.wav"));
    write_wav(&wav, l, r, sr);
    let peak = l.iter().chain(r).fold(0.0f32, |m, v| m.max(v.abs()));
    println!("{name:24} rms {:6.1} dB  peak {:5.2}", db(rms(l)), peak);
    let _ = Command::new("ffmpeg")
        .args(["-loglevel", "error", "-y", "-i"])
        .arg(&wav)
        .args(["-lavfi", "aresample=48000,pan=mono|c0=c0,showspectrumpic=s=700x360:legend=0:scale=log:fscale=log:drange=80:start=30:stop=16000"])
        .arg(dir.join(format!("{name}.png")))
        .status();
}

fn main() {
    let mut args = std::env::args().skip(1);
    let dir = PathBuf::from(args.next().unwrap_or_else(|| "sweeps".into()));
    let only = args.next().unwrap_or_default();
    std::fs::create_dir_all(&dir).expect("make the directory");
    let frames = (SR * SECONDS) as usize;
    let input = saw(43.65, 0.5, SR, frames);
    let wants = |name: &str| name.contains(&only);

    for &kind in FilterKind::ALL {
        for (tag, reso, drive) in [("mild", 0.3, 0.0), ("hot", 0.85, 0.3)] {
            let name = format!("filter_{kind:?}_{tag}");
            if !wants(&name) {
                continue;
            }
            let mut f = Filter::new(SR);
            let (mut l, mut r) = (input.clone(), input.clone());
            for (i, (l, r)) in l.chunks_mut(64).zip(r.chunks_mut(64)).enumerate() {
                let t = i as f64 * 64.0 / frames as f64;
                // Down and up again; the vowel stays put and talks instead.
                let sweep = (1.0 - (t * 2.0 - 1.0).abs()) as f32;
                let mut s = FilterSettings { kind, cutoff: 80.0 * 100f32.powf(sweep), reso, drive, ..Default::default() };
                match kind {
                    FilterKind::Vowel => (s.cutoff, s.morph) = (800.0, t as f32),
                    FilterKind::Phaser => s.morph = 0.4,
                    _ => {}
                }
                f.set(&s);
                f.process(l, r);
            }
            save(&dir, &name, &l, &r, SR);
        }
    }
    effects(&dir, &wants);
}

/// Runs `step(progress, left, right)` over a saw at 48 kHz.
fn effect(dir: &Path, name: &str, wants: &dyn Fn(&str) -> bool, level: f32, mut step: impl FnMut(f32, &mut [f32], &mut [f32])) {
    if !wants(name) {
        return;
    }
    let sr = 48_000.0;
    let frames = (sr * 6.0) as usize;
    let mut l = saw(43.65, level, sr, frames);
    let mut r = l.clone();
    for (i, (l, r)) in l.chunks_mut(32).zip(r.chunks_mut(32)).enumerate() {
        step(i as f32 * 32.0 / frames as f32, l, r);
    }
    save(dir, name, &l, &r, sr);
}

fn effects(dir: &Path, wants: &dyn Fn(&str) -> bool) {
    let sr = 48_000.0;
    for &kind in DistKind::ALL {
        let mut u = Dist::new(sr);
        effect(dir, &format!("dist_{kind:?}"), wants, 0.25, |t, l, r| {
            u.set(&DistSettings { kind, drive: t, ..Default::default() });
            u.process(l, r);
        });
    }
    for &kind in PhaserKind::ALL {
        let mut u = Phaser::new(sr);
        effect(dir, &format!("phaser_{kind:?}"), wants, 0.5, |_, l, r| {
            u.set(&PhaserSettings { kind, feedback: 0.6, depth: 0.6, ..Default::default() });
            u.process(l, r);
        });
    }
    let mut u = Squash::new(sr);
    effect(dir, "squash", wants, 0.5, |t, l, r| {
        u.set(&SquashSettings { depth: t, ..Default::default() });
        u.process(l, r);
    });
    let mut u = Hyper::new(sr);
    effect(dir, "hyper", wants, 0.5, |t, l, r| {
        u.set(&HyperSettings { mix: 0.6, detune: t, size: t, ..Default::default() });
        u.process(l, r);
    });
    let mut u = Shifter::new(sr);
    effect(dir, "shifter", wants, 0.5, |t, l, r| {
        u.set(&ShifterSettings { shift: (t * 2.0 - 1.0) * 1000.0, mix: 1.0, ..Default::default() });
        u.process(l, r);
    });
    let mut u = Delay::new(sr);
    effect(dir, "delay", wants, 0.5, |t, l, r| {
        if t % 0.33 > 0.04 {
            l.fill(0.0);
            r.fill(0.0);
        }
        u.set(&DelaySettings { mix: 0.8, feedback: 0.7, time: 0.15, ..Default::default() });
        u.process(l, r);
    });
    let mut u = Reverb::new(sr);
    effect(dir, "reverb", wants, 0.5, |t, l, r| {
        if t > 0.1 {
            l.fill(0.0);
            r.fill(0.0);
        }
        u.set(&ReverbSettings { mix: 1.0, decay: 3.0, ..Default::default() });
        u.process(l, r);
    });
    let mut u = Output::new(sr);
    effect(dir, "output", wants, 0.9, |t, l, r| {
        u.set(&OutputSettings { volume: 0.0, clip: t, ..Default::default() });
        u.process(l, r);
    });
}
