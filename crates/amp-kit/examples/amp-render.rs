//! Sends synthetic chords, scratches and bass notes through typical chains and writes WAVs and,
//! with ffmpeg on the PATH, spectrograms.
//! `cargo run --release -p amp-kit --example amp-render -- <directory> [name part]`

mod common;
#[path = "common/rigs.rs"]
mod rigs;
use amp_kit::*;
use common::*;
use std::path::{Path, PathBuf};
use std::process::Command;

const SR: f64 = 48_000.0;

/// Longest and highest: seconds and Hz of the picture.
fn save(dir: &Path, name: &str, [l, r]: [&[f32]; 2], top: u32) {
    let wav = dir.join(format!("{name}.wav"));
    write_wav(&wav, l, r, SR);
    println!("{name:26} rms {:6.1} dB  peak {:5.2}", db(rms(l)), peak(l).max(peak(r)));
    let look = "showspectrumpic=s=1100x420:legend=0:scale=log:drange=75:win_func=hann";
    let picture = format!("aresample={},pan=mono|c0=c0,{look}", 2 * top);
    let mut ffmpeg = Command::new("ffmpeg");
    ffmpeg.args(["-loglevel", "error", "-y", "-i"]).arg(&wav).args(["-lavfi", &picture]).arg(dir.join(format!("{name}.png")));
    // Without ffmpeg there are no pictures, and that is fine.
    let _ = ffmpeg.status();
}

fn frames(seconds: f64) -> Vec<f32> {
    vec![0.0; (seconds * SR) as usize]
}

/// Runs `f(block number, block)` over a signal.
fn each(x: &mut [f32], mut f: impl FnMut(usize, &mut [f32])) {
    x.chunks_mut(32).enumerate().for_each(|(i, x)| f(i, x));
}

fn cab(kind: CabKind, mic: f32, direct: f32, amp: &[f32], cable: &[f32]) -> [Vec<f32>; 2] {
    let (mut l, mut r) = (vec![0.0; amp.len()], vec![0.0; amp.len()]);
    let mut u = Cab::new(SR);
    u.set(&CabSettings { kind, mic, direct });
    u.process(amp, cable, &mut l, &mut r);
    [l, r]
}

fn add(to: &mut [Vec<f32>; 2], from: &[Vec<f32>; 2]) {
    for (to, from) in to.iter_mut().zip(from) {
        to.iter_mut().zip(from).for_each(|(a, b)| *a += b);
    }
}

fn springs(s: SpringSettings, x: &[Vec<f32>; 2]) -> [Vec<f32>; 2] {
    let mut wet = x.clone();
    let mut u = Spring::new(SR);
    u.set(&s);
    let [l, r] = &mut wet;
    u.process([&x[0], &x[1]], [l, r]);
    wet
}

/// A click through the tank, three drips, then a kick.
fn tank(dir: &Path) {
    for (name, drip) in [("tight", 0.0), ("middle", 0.5), ("wet", 1.0)] {
        let mut x = frames(1.2);
        x[480] = 0.5;
        let x = [x.clone(), x];
        let wet = springs(SpringSettings { drip, mix: 1.0, ..Default::default() }, &x);
        save(dir, &format!("spring_click_{name}"), wet.each_ref().map(|v| &v[..]), 6000);
    }
    let mut wet = [frames(2.5), frames(2.5)];
    let mut u = Spring::new(SR);
    u.set(&SpringSettings { mix: 1.0, ..Default::default() });
    for (i, at) in (0..wet[0].len()).step_by(64).enumerate() {
        if i == 40 {
            u.kick(1.0);
        }
        let [l, r] = &mut wet;
        let end = (at + 64).min(l.len());
        u.process([&[0.0; 64][..end - at]; 2], [&mut l[at..end], &mut r[at..end]]);
    }
    save(dir, "spring_kick", wet.each_ref().map(|v| &v[..]), 6000);
}

/// Offbeat chops: Am and G, black panel, into the springs.
fn skank(dir: &Path) {
    let mut x = frames(4.0);
    for bar in 0..8 {
        let t = 0.25 + 0.5 * bar as f64;
        let notes = if bar / 2 % 2 == 0 { [440.0, 523.25, 659.26, 880.0] } else { [392.0, 493.88, 587.33, 783.99] };
        chord(&mut x, t, &notes, 0.2, 0.07, 0.009, bar % 2 == 1, SR);
    }
    let dry = x.clone();
    let mut a = Amp::new(SR);
    each(&mut x, |_, x| {
        a.set(&AmpSettings { drive: 0.22, bass: 0.35, treble: 0.6, ..Default::default() });
        a.process(x);
    });
    println!("  chops in {:.1} dB, amp {:.1} dB", db(rms(&dry)), db(rms(&x)));
    for (name, kind) in [("2x12", CabKind::Open2x12), ("4x10", CabKind::Open4x10)] {
        let mut y = cab(kind, 0.35, 0.0, &x, &dry);
        save(dir, &format!("skank_{name}_dry"), y.each_ref().map(|v| &v[..]), 10_000);
        let wet = springs(SpringSettings { mix: 0.5, ..Default::default() }, &y);
        println!("  springs {:.1} dB", db(rms(&wet[0])));
        add(&mut y, &wet);
        save(dir, &format!("skank_{name}_spring"), y.each_ref().map(|v| &v[..]), 10_000);
    }
}

/// Sixteenths: scratches with two stabs in a bar, and a foot that closes on down and opens on up.
fn wacka(dir: &Path) {
    let step = 60.0 / 104.0 / 4.0;
    let mut input = frames(step * 32.0 + 0.3);
    let mut rng = Rng(9);
    for i in 0..32 {
        let (t, up) = (i as f64 * step, i % 2 == 1);
        match i % 16 {
            0 | 7 | 10 => chord(&mut input, t, &[261.63, 329.63, 392.0, 466.16], 0.2, 0.11, 0.008, up, SR),
            4 | 12 => scratch(&mut input, t, 0.5, up, &mut rng, SR),
            _ => scratch(&mut input, t, 0.3, up, &mut rng, SR),
        }
    }
    save(dir, "wacka_input", [&input, &input], 8000);
    for &model in WahModel::ALL {
        let mut x = input.clone();
        let (mut c, mut w, mut a) = (Comp::new(SR), Wah::new(SR), Amp::new(SR));
        let mut foot = 0.4f32;
        each(&mut x, |i, x| {
            let t = i as f64 * 32.0 / SR;
            let up = (t / step) as usize % 2 == 1;
            let to = if up { 0.75 } else { 0.1 };
            foot += (to - foot) * (1.0 - (-32.0 / (0.03 * SR) as f32).exp());
            c.set(&CompSettings::default());
            c.process(x);
            let pedal = if model == WahModel::Envelope { 0.1 } else { foot };
            w.set(&WahSettings { model, pedal, ..Default::default() });
            w.process(x);
            a.set(&AmpSettings::default());
            a.process(x);
        });
        let y = cab(CabKind::Open2x12, 0.35, 0.0, &x, &input);
        save(dir, &format!("wacka_{model:?}"), y.each_ref().map(|v| &v[..]), 8000);
    }
    // Hiss alone, heel to toe and back: a hi-hat with a mouth.
    for &model in &WahModel::ALL[..3] {
        let mut x: Vec<f32> = (0..(2.0 * SR) as usize).map(|_| 0.2 * rng.noise() as f32).collect();
        let mut w = Wah::new(SR);
        let n = x.len() as f32 / 32.0;
        each(&mut x, |i, x| {
            w.set(&WahSettings { model, pedal: 1.0 - (i as f32 / n * 2.0 - 1.0).abs(), ..Default::default() });
            w.process(x);
        });
        save(dir, &format!("wah_hiss_{model:?}"), [&x, &x], 8000);
    }
}

/// A slow line in E minor through the bass rig, with a dub desk behind it.
fn roots(dir: &Path) {
    let mut input = frames(8.0);
    let line = [
        (0.0, 41.2, 0.7),
        (0.9, 41.2, 0.25),
        (1.2, 49.0, 0.35),
        (1.6, 55.0, 0.35),
        (2.0, 41.2, 0.8),
        (3.0, 61.7, 0.3),
        (3.4, 73.4, 0.4),
    ];
    for (t, hz, length) in line {
        pluck(&mut input, t, hz, 0.42, length, 0.05, SR);
    }
    for (name, model, kind) in [
        ("fliptop_1x15", AmpModel::FlipTop, CabKind::Bass1x15),
        ("fliptop_scoop", AmpModel::FlipTop, CabKind::Scoop2x18),
        ("solid_8x10", AmpModel::SolidState, CabKind::Bass8x10),
    ] {
        let mut x = input.clone();
        let (mut c, mut a) = (Comp::new(SR), Amp::new(SR));
        each(&mut x, |_, x| {
            c.set(&CompSettings::default());
            c.process(x);
        });
        let dry = x.clone();
        each(&mut x, |_, x| {
            a.set(&AmpSettings { model, ..Default::default() });
            a.process(x);
        });
        let mut y = cab(kind, 0.35, 0.35, &x, &dry);
        let [a, b, c, d] = [&input, &dry, &x, &y[0]].map(|x| db(rms(x)));
        println!("  bass in {a:.1}, comp {b:.1}, amp {c:.1}, cab {d:.1} dB");
        let mut w = Weight::new(SR);
        let mut pitch = 41.2;
        let [l, r] = &mut y;
        for (i, (l, r)) in l.chunks_mut(32).zip(r.chunks_mut(32)).enumerate() {
            let t = i as f64 * 32.0 / SR;
            if let Some((_, hz, _)) = line.iter().rev().find(|(at, ..)| *at <= t) {
                pitch = *hz;
            }
            w.set(&WeightSettings { amount: 0.35, pitch: pitch as f32 });
            w.process(l, r);
        }
        save(dir, &format!("roots_{name}"), y.each_ref().map(|v| &v[..]), 1500);
    }
}

/// A chop thrown into the echo, the time turned while it rings, feedback pushed over the edge and
/// back, and the big knob going round.
fn dub(dir: &Path) {
    let mut x = frames(14.0);
    for (i, t) in [0.25, 0.75, 1.25, 1.75].into_iter().enumerate() {
        chord(&mut x, t, &[440.0, 523.25, 659.26, 880.0], 0.2, 0.08, 0.009, i % 2 == 1, SR);
    }
    let y = cab(CabKind::Open2x12, 0.35, 0.0, &x, &x);
    let mut wet = y.clone();
    let (mut e, mut d) = (Echo::new(SR), Desk::new(SR));
    let knob = [0.0, 100.0, 250.0, 500.0, 1000.0, 2000.0, 500.0, 0.0];
    for i in 0..x.len() / 32 {
        let (at, t) = (i * 32, (i * 32) as f64 / SR);
        let feedback = if t < 4.0 { 0.6 } else if t < 8.0 { 1.0 } else { 0.7 };
        let time = if t < 3.0 { 0.375 } else if t < 5.0 { 0.25 } else if t < 7.0 { 0.5 } else { 0.375 };
        e.set(&EchoSettings { time, feedback, throw: (1.7..1.9).contains(&t), send: 0.0, wear: 0.5, ..Default::default() });
        let [l, r] = &mut wet;
        let (l, r) = (&mut l[at..at + 32], &mut r[at..at + 32]);
        e.process([&y[0][at..at + 32], &y[1][at..at + 32]], [l, r]);
        let step = if t < 9.0 { 0 } else { ((t - 9.0) / 0.5) as usize % 8 };
        d.set(&DeskSettings { highpass: knob[step], lowpass: 20_000.0 });
        d.process(l, r);
    }
    save(dir, "dub_echo_only", wet.each_ref().map(|v| &v[..]), 6000);
}

/// One chord into the fuzz, from clean to dead battery.
fn fuzzed(dir: &Path) {
    for (name, gain, starve) in [("mild", 0.2, 0.0), ("full", 0.8, 0.0), ("starved", 0.6, 1.0)] {
        let mut x = frames(2.5);
        chord(&mut x, 0.05, &[110.0, 164.81, 220.0], 0.3, 2.3, 0.01, false, SR);
        let mut f = Fuzz::new(SR);
        each(&mut x, |_, x| {
            f.set(&FuzzSettings { gain, starve, ..Default::default() });
            f.process(x);
        });
        save(dir, &format!("fuzz_{name}"), [&x, &x], 10_000);
    }
}

/// Four bars for each instrument, and all rigs made for it.
fn rigged(dir: &Path) {
    let step = 60.0 / 78.0 / 4.0;
    let bar = 16.0 * step;
    let mut rng = Rng(31);
    let mut parts: [Vec<f32>; 4] = std::array::from_fn(|_| frames(2.0 * bar + 2.0));
    let [upright, offbeat, wacka, roots] = &mut parts;
    for (i, key) in [28.0, 35.0, 33.0, 35.0, 28.0, 31.0, 33.0, 34.0].into_iter().enumerate() {
        pluck(upright, i as f64 * 4.0 * step, midi(key), 0.42, 0.5, 0.25, SR);
    }
    for (at, key, length) in [(0.0, 28.0, 0.6), (5.0, 28.0, 0.2), (7.0, 31.0, 0.3), (10.0, 33.0, 0.3), (12.0, 28.0, 0.7)] {
        for start in [0.0, bar] {
            pluck(roots, start + at * step, midi(key), 0.45, length, 0.05, SR);
        }
    }
    for i in 0..8 {
        let notes = if i / 4 % 2 == 0 { [440.0, 523.25, 659.26, 880.0] } else { [392.0, 493.88, 587.33, 783.99] };
        chord(offbeat, (i as f64 * 4.0 + 2.0) * step, &notes, 0.2, 0.08, 0.009, i % 2 == 1, SR);
    }
    for i in 0..32 {
        let (t, up) = (i as f64 * step, i % 2 == 1);
        match i % 16 {
            0 | 7 | 10 => chord(wacka, t, &[261.63, 329.63, 392.0, 466.16], 0.2, 0.11, 0.008, up, SR),
            _ => scratch(wacka, t, if i % 8 == 4 { 0.5 } else { 0.3 }, up, &mut rng, SR),
        }
    }
    for rig in &rigs::RIGS {
        let x = &parts[rig.instrument as usize];
        let (mut l, mut r) = (x.clone(), x.clone());
        rigs::play(rig.chain, &mut l, &mut r, SR, |_, _, _| {});
        println!("{:20} for {:?}: {:+.1} dB against dry", rig.name, rig.instrument, db(rms(&l) / rms(x)));
        save(dir, &format!("rig_{}", rig.key), [&l, &r], 10_000);
    }
}

fn main() {
    let mut args = std::env::args().skip(1);
    let dir = PathBuf::from(args.next().unwrap_or_else(|| "amp-render".into()));
    let only = args.next().unwrap_or_default();
    std::fs::create_dir_all(&dir).expect("make the directory");
    let all: [(&str, fn(&Path)); 7] =
        [("tank", tank), ("skank", skank), ("wacka", wacka), ("roots", roots), ("dub", dub), ("fuzz", fuzzed), ("rig", rigged)];
    for (name, f) in all {
        if name.contains(&only) {
            f(&dir);
        }
    }
}
