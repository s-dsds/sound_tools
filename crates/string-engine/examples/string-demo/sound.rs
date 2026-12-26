//! Loudness, mixing, the limiter at the end, and files.

use std::path::Path;

pub const RATE: f64 = 48_000.0;

/// Left and right.
pub type Sound = [Vec<f32>; 2];

pub fn silence(frames: usize) -> Sound {
    [vec![0.0; frames], vec![0.0; frames]]
}
pub fn db(x: f32) -> f32 {
    20.0 * x.max(1e-9).log10()
}
pub fn gain(db: f32) -> f32 {
    10f32.powf(db / 20.0)
}
pub fn peak(sound: &Sound) -> f32 {
    sound.iter().flatten().fold(0.0, |m, x| m.max(x.abs()))
}
pub fn frames(seconds: f64) -> usize {
    (seconds * RATE).round() as usize
}

/// Mean power, weighted as ITU-R BS.1770 does at 48 kHz, of pieces of 0.4 s that start every 0.1 s.
fn blocks(sound: &Sound) -> Vec<f64> {
    const SHELF: [f64; 5] =
        [1.535_124_859_586_97, -2.691_696_189_406_38, 1.198_392_810_852_85, -1.690_659_293_182_41, 0.732_480_774_215_85];
    const HIGH: [f64; 5] = [1.0, -2.0, 1.0, -1.990_047_454_833_98, 0.990_072_250_366_21];
    const HOP: usize = 4800;
    let mut hops = vec![0.0; sound[0].len().div_ceil(HOP)];
    for side in sound {
        let mut state = [[0.0f64; 2]; 2];
        for (i, x) in side.iter().enumerate() {
            let mut v = f64::from(*x);
            for (c, s) in [SHELF, HIGH].iter().zip(&mut state) {
                let y = c[0] * v + s[0];
                *s = [c[1] * v - c[3] * y + s[1], c[2] * v - c[4] * y];
                v = y;
            }
            hops[i / HOP] += v * v / HOP as f64;
        }
    }
    hops.windows(4.min(hops.len()).max(1)).map(|w| w.iter().sum::<f64>() / 4.0).collect()
}

/// Integrated loudness in LUFS, with the gates of BS.1770: pauses do not count.
pub fn loudness(sound: &Sound) -> f32 {
    let lufs = |power: f64| 10.0 * power.max(1e-15).log10() - 0.691;
    let mean = |x: &[f64]| x.iter().sum::<f64>() / x.len().max(1) as f64;
    let heard: Vec<f64> = blocks(sound).into_iter().filter(|b| lufs(*b) > -70.0).collect();
    let gate = lufs(mean(&heard)) - 10.0;
    let loud: Vec<f64> = heard.into_iter().filter(|b| lufs(*b) > gate).collect();
    lufs(mean(&loud)) as f32
}

/// Adds `sound` to the mix: a balance, not a pan law, as the instruments are stereo already.
pub fn add(mix: &mut Sound, sound: &Sound, gain_db: f32, pan: f32) {
    let sides = [(1.0 - pan).min(1.0), (1.0 + pan).min(1.0)];
    for ((to, from), side) in mix.iter_mut().zip(sound).zip(sides) {
        let g = side * gain(gain_db);
        to.iter_mut().zip(from).for_each(|(a, b)| *a += b * g);
    }
}

/// Highest sample of a finished file. What lies between samples goes higher, and what an MP3 makes of it
/// higher still: this leaves a good decibel for both under -1 dBFS.
const CEILING: f32 = 0.78;

/// What the limiter had to do.
#[derive(Clone, Copy, Default)]
pub struct Held {
    /// The most it took off, in dB.
    pub most: f32,
    /// The part of the time in which it took off more than 2 dB: now and then a stroke is fine, much more pumps.
    pub often: f32,
}

/// Brings the mix to a loudness and holds its peaks.
pub fn master(sound: &mut Sound, lufs: f32) -> Held {
    let mut drive = lufs - loudness(sound);
    let mut done = (sound.clone(), Held::default());
    // What the limiter takes is given back, until it comes out right.
    for _ in 0..4 {
        done = limit(sound, gain(drive));
        let off = lufs - loudness(&done.0);
        if off.abs() < 0.05 {
            break;
        }
        drive += off;
    }
    *sound = done.0;
    done.1
}

/// Looks 3 ms ahead and lets go within a tenth of a second.
fn limit(sound: &Sound, drive: f32) -> (Sound, Held) {
    let n = sound[0].len();
    let ahead = frames(0.003);
    let level = |i: usize| drive * sound[0][i].abs().max(sound[1][i].abs());
    let need: Vec<f32> = (0..n).map(|i| (CEILING / level(i).max(1e-6)).min(1.0)).collect();
    // The lowest gain that is needed within the look-ahead: a queue of candidates, lowest first.
    let mut soon = vec![1.0f32; n];
    let mut queue = std::collections::VecDeque::<usize>::new();
    for i in (0..n).rev() {
        while queue.back().is_some_and(|j| need[*j] >= need[i]) {
            queue.pop_back();
        }
        queue.push_back(i);
        while queue.front().is_some_and(|j| *j > i + ahead) {
            queue.pop_front();
        }
        soon[i] = need[queue[0]];
    }
    let release = 1.0 - (-1.0 / (0.1 * RATE as f32)).exp();
    let (mut held, mut sum, mut least, mut often) = (1.0f32, ahead as f32, 1.0f32, 0);
    let mut gains = Vec::with_capacity(n);
    let mut out = silence(n);
    for i in 0..n {
        held = (held + (1.0 - held) * release).min(soon[i]);
        gains.push(held);
        // Averaged over the look-ahead, so that it moves without a corner.
        sum += held - if i >= ahead { gains[i - ahead] } else { 1.0 };
        let g = sum / ahead as f32;
        least = least.min(g);
        often += usize::from(g < 0.794);
        for (to, from) in out.iter_mut().zip(sound) {
            to[i] = (from[i] * g * drive).clamp(-CEILING, CEILING);
        }
    }
    (out, Held { most: -db(least), often: often as f32 / n.max(1) as f32 })
}

/// Straight fades at the start and the end, in seconds.
pub fn fade(sound: &mut Sound, start: f64, end: f64) {
    for side in sound {
        let n = side.len();
        let (a, b) = (frames(start).min(n), frames(end).min(n));
        (0..a).for_each(|i| side[i] *= i as f32 / a as f32);
        (0..b).for_each(|i| side[n - 1 - i] *= i as f32 / b as f32);
    }
}

/// 24 bits, 48 kHz.
pub fn write_wav(file: &Path, sound: &Sound) -> Result<(), String> {
    let samples = sound[0].iter().zip(&sound[1]).flat_map(|(l, r)| [*l, *r]);
    let whole = |x: f32| (x.clamp(-1.0, 1.0) * 8_388_607.0).round() as i32;
    let data: Vec<u8> = samples.flat_map(|x| whole(x).to_le_bytes().into_iter().take(3)).collect();
    let mut w = Vec::with_capacity(data.len() + 44);
    w.extend(b"RIFF");
    w.extend((36 + data.len() as u32).to_le_bytes());
    w.extend(b"WAVEfmt ");
    w.extend(16u32.to_le_bytes());
    // Integers, two channels, frames of six bytes.
    w.extend(1u16.to_le_bytes());
    w.extend(2u16.to_le_bytes());
    w.extend((RATE as u32).to_le_bytes());
    w.extend((RATE as u32 * 6).to_le_bytes());
    w.extend(6u16.to_le_bytes());
    w.extend(24u16.to_le_bytes());
    w.extend(b"data");
    w.extend((data.len() as u32).to_le_bytes());
    w.extend(data);
    let folder = file.parent().ok_or("a file without a folder")?;
    std::fs::create_dir_all(folder).map_err(|e| format!("{}: {e}", folder.display()))?;
    std::fs::write(file, w).map_err(|e| format!("{}: {e}", file.display()))
}
