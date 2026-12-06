//! Fits a model's parameters to a recorded hit: searches for the settings whose band-energy
//! envelopes (24 bands, 5 ms frames, each hit level-normalised) are closest to the recording's,
//! and says where the best one still differs. A band that never gets close points to a part the
//! model lacks; fix the model, not the settings.
//!
//! cargo run --release -p drum-synth --example drum-fit -- <file> <sound or model name>
//!     [hit=N | at=SECONDS] [evals=N] [seconds=S] [set=key:value,…] [fix=key,…] [seed=N] [out=DIR]
//!     [noise=WEIGHT]
//!
//! `hit` picks a hit in the file (1-based; default: the loudest), `at` takes the hit starting
//! near that time instead (for busy recordings), `set` changes the starting sound, `fix` keeps
//! parameters at the starting sound's values, `out` writes the reference hit and the best fit
//! as WAVs. The envelopes cannot tell noise from a cluster of lines; `noise` adds the mean
//! difference in noisiness (see `analysis::noisiness`), times WEIGHT, to the distance.

mod common;

use drum_synth::analysis::*;
use drum_synth::{render, Hit, Model, Sound};
use std::path::Path;

const BANDS: usize = 24;
const LOW: f64 = 40.0;
const HIGH: f64 = 16_000.0;
const HOP: f64 = 0.005;
const RANGE: f32 = 60.0;

struct Target {
    env: Envelopes,
    noise: Vec<Vec<Option<f32>>>,
    noise_weight: f32,
    /// Frames of each hit the noisiness looks at.
    noise_len: usize,
    rate: f64,
    frames: usize,
}

/// Mean absolute difference of two noisiness grids, over the cells both have.
fn noise_distance(a: &[Vec<Option<f32>>], b: &[Vec<Option<f32>>]) -> f32 {
    let pairs: Vec<f32> =
        a.iter().flatten().zip(b.iter().flatten()).filter_map(|(x, y)| Some((x.as_ref()? - y.as_ref()?).abs())).collect();
    if pairs.is_empty() {
        0.0
    } else {
        pairs.iter().sum::<f32>() / pairs.len() as f32
    }
}

fn print_noise(name: &str, grid: &[Vec<Option<f32>>]) {
    for (&(from, to), row) in NOISE_SPANS.iter().zip(grid) {
        let cells: Vec<String> = row.iter().map(|v| v.map_or(format!("{:>7}", "-"), |v| format!("{v:>7.2}"))).collect();
        println!("  {name:<9} {:>4.0}-{:<4.0} ms {}", from * 1e3, to * 1e3, cells.join(""));
    }
}

/// A sound plus the hit's velocity, which the search also moves (nobody knows how hard the
/// recording was hit).
#[derive(Clone, Copy)]
struct Candidate {
    sound: Sound,
    velocity: f32,
}

fn measure(c: &Candidate, t: &Target) -> f32 {
    let hit = Hit { velocity: c.velocity, ..Hit::default() };
    let (x, _) = render(&c.sound, hit, t.rate, t.frames as f64 * HOP + 0.05);
    let x = &x[onset(&x).min(x.len())..];
    let env = envelopes(x, t.rate, BANDS, LOW, HIGH, HOP, t.frames, RANGE);
    let noise = if t.noise_weight > 0.0 {
        noise_distance(&noisiness_grid(&x[..x.len().min(t.noise_len)], t.rate), &t.noise) * t.noise_weight
    } else {
        0.0
    };
    distance(&env, &t.env).0 + noise
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 3 {
        eprintln!("usage: drum-fit <file> <sound or model> [hit=N] [evals=N] [seconds=S] [fix=a,b] [seed=N] [out=DIR]");
        std::process::exit(2);
    }
    let option = |key: &str| args.iter().find_map(|a| a.strip_prefix(&format!("{key}=")).map(str::to_string));
    let evals: usize = option("evals").and_then(|v| v.parse().ok()).unwrap_or(1500);
    let fixed: Vec<String> = option("fix").map(|v| v.split(',').map(str::to_string).collect()).unwrap_or_default();
    let mut rng = option("seed").and_then(|v| v.parse::<u64>().ok()).unwrap_or(1);

    let (x, rate) = common::load_mono(Path::new(&args[1])).unwrap_or_else(|e| {
        eprintln!("{e}");
        std::process::exit(1);
    });
    let x = band(&x, rate, 30.0, f64::INFINITY);
    let hits = match option("at").and_then(|v| v.parse::<f64>().ok()) {
        // A hit in a busy recording: from just before that time to the end (cut by `seconds`).
        Some(at) => vec![(((at - 0.01).max(0.0) * rate) as usize, x.len())],
        None => split_hits(&x, rate),
    };
    if hits.is_empty() {
        eprintln!("no hit found");
        std::process::exit(1);
    }
    let pick = option("hit").and_then(|v| v.parse::<usize>().ok()).map(|h| h.clamp(1, hits.len()) - 1).unwrap_or_else(|| {
        (0..hits.len()).max_by(|&a, &b| peak(&x[hits[a].0..hits[a].1]).total_cmp(&peak(&x[hits[b].0..hits[b].1]))).unwrap()
    });
    let (s, e) = hits[pick];
    let reference = &x[s..e];
    let reference = &reference[onset(reference)..];
    let longest = option("seconds").and_then(|v| v.parse::<f64>().ok()).unwrap_or(1.5);
    let seconds = (reference.len() as f64 / rate).min(longest);
    let frames = (seconds / HOP) as usize;
    let noise_len = ((seconds * rate) as usize).min(reference.len());
    let target = Target {
        env: envelopes(reference, rate, BANDS, LOW, HIGH, HOP, frames, RANGE),
        noise: noisiness_grid(&reference[..noise_len], rate),
        noise_len,
        noise_weight: option("noise").and_then(|v| v.parse().ok()).unwrap_or(0.0),
        rate,
        frames,
    };
    println!("reference: hit {} of {} at {:.3} s, {:.0} ms used", pick + 1, hits.len(), s as f64 / rate, seconds * 1e3);

    let start = match common::find_sound(&args[2]) {
        Some((_, sound)) => sound,
        None => match Model::ALL.into_iter().find(|m| m.name().eq_ignore_ascii_case(&args[2])) {
            Some(m) => Sound::new(m),
            None => {
                eprintln!("unknown sound or model {}", args[2]);
                std::process::exit(2);
            }
        },
    };
    let mut start = start;
    // `set=key:value,key:value` changes the starting sound (handy with `fix`).
    for pair in option("set").unwrap_or_default().split(',').filter(|p| !p.is_empty()) {
        if let Some((key, value)) = pair.split_once(':') {
            start = start.with(key, value.parse().unwrap_or(0.0));
        }
    }
    let specs = start.model.specs();
    let free: Vec<usize> = (0..specs.len()).filter(|&i| !fixed.iter().any(|f| f == specs[i].key)).collect();

    let mut rand = move || {
        rng ^= rng << 13;
        rng ^= rng >> 7;
        rng ^= rng << 17;
        (rng >> 11) as f64 / (1u64 << 53) as f64
    };
    // Positions 0..1 of every parameter (plus velocity last) and the sound they make.
    let to_candidate = |pos: &[f64]| {
        let mut sound = start;
        for &i in &free {
            sound.values[i] = specs[i].from_normalized(pos[i] as f32);
        }
        Candidate { sound, velocity: (0.2 + 0.8 * pos[specs.len()]) as f32 }
    };
    let mut best_pos: Vec<f64> = (0..specs.len()).map(|i| f64::from(specs[i].to_normalized(start.values[i]))).collect();
    best_pos.push(1.0);
    let mut best = measure(&to_candidate(&best_pos), &target);
    println!("start: distance {best:.2} dB");
    let mut dims: Vec<usize> = free.clone();
    dims.push(specs.len());

    // Random search around the best so far with a shrinking radius, then coordinate descent.
    let mut used = 1;
    let mut radius = 0.5;
    while used < evals * 2 / 3 {
        let mut pos = best_pos.clone();
        for &d in &dims {
            if rand() < 0.4 {
                pos[d] = (pos[d] + (rand() * 2.0 - 1.0) * radius).clamp(0.0, 1.0);
            }
        }
        let d = measure(&to_candidate(&pos), &target);
        used += 1;
        if d < best {
            best = d;
            best_pos = pos;
        }
        if used % 100 == 0 {
            radius = (radius * 0.8).max(0.05);
        }
    }
    let mut step = 0.1;
    while used < evals && step > 0.005 {
        let mut improved = false;
        for &d in &dims {
            for dir in [-1.0, 1.0] {
                let mut pos = best_pos.clone();
                pos[d] = (pos[d] + dir * step).clamp(0.0, 1.0);
                let m = measure(&to_candidate(&pos), &target);
                used += 1;
                if m < best {
                    best = m;
                    best_pos = pos;
                    improved = true;
                }
            }
        }
        if !improved {
            step /= 2.0;
        }
    }

    let c = to_candidate(&best_pos);
    println!("best after {used} renders: distance {best:.2} dB, velocity {:.2}", c.velocity);
    let settings: Vec<String> =
        specs.iter().zip(&c.sound.values).map(|(s, v)| format!("(\"{}\", {:.3})", s.key, v)).collect();
    println!("settings: &[{}]", settings.join(", "));
    let hit = Hit { velocity: c.velocity, ..Hit::default() };
    let (mine, _) = render(&c.sound, hit, rate, frames as f64 * HOP + 0.05);
    let mine = &mine[onset(&mine)..];
    let mine_env = envelopes(mine, rate, BANDS, LOW, HIGH, HOP, frames, RANGE);
    let (envelope_distance, per_band) = distance(&mine_env, &target.env);
    let mine_noise = noisiness_grid(&mine[..mine.len().min(noise_len)], rate);
    println!(
        "envelope distance {envelope_distance:.2} dB; noisiness distance {:.3} (mean |fit - reference|)",
        noise_distance(&mine_noise, &target.noise)
    );
    let bands: Vec<String> = NOISE_BANDS.iter().map(|(lo, hi)| format!("{:>7}", format!("{}-{}k", lo / 1000.0, hi / 1000.0))).collect();
    println!("noisiness (1 = noise, 0 = lines)   {}", bands.join(""));
    print_noise("reference", &target.noise);
    print_noise("fit", &mine_noise);
    println!("remaining distance per band (dB), with the mean level difference (fit - reference):");
    for (k, d) in per_band.iter().enumerate() {
        let bias: f32 =
            (0..frames).map(|f| mine_env.db[f][k] - target.env.db[f][k]).sum::<f32>() / frames.max(1) as f32;
        let bar = "#".repeat((d / 2.0).round() as usize);
        println!("{:>7.0} Hz {d:>5.1} {bias:>+6.1} {bar}", mine_env.centres[k]);
    }
    let times = [0.0, 0.01, 0.03, 0.1, 0.3];
    println!("level per band at 0/10/30/100/300 ms, reference | fit (dB from loudest):");
    for (k, centre) in target.env.centres.iter().enumerate().step_by(2) {
        let row = |env: &Envelopes| -> String {
            times
                .iter()
                .map(|&t| {
                    let f = ((t / HOP) as usize).min(frames.saturating_sub(1));
                    format!("{:>5.0}", env.db[f][k])
                })
                .collect()
        };
        println!("{:>7.0} Hz {} | {}", centre, row(&target.env), row(&mine_env));
    }
    if let Some(dir) = option("out") {
        let dir = Path::new(&dir);
        let _ = std::fs::create_dir_all(dir);
        let _ = common::write_wav(&dir.join("reference.wav"), &[reference], rate);
        let _ = common::write_wav(&dir.join("fit.wav"), &[mine], rate);
        println!("wrote {}", dir.display());
    }
}
