//! What a bass needs to sit under drums at 174: a fundamental that stands still, a start and an
//! end that leave room for the next note, lows in the middle, mids that a small speaker plays, and
//! movement that comes round with the bar. Shared by `tests/presets.rs` and the `growl-demo` example.

use super::loudness::{db, Biquad, Sound};
use bass_engine::{render, Patch, RenderNote};

const RATE: f64 = 48_000.0;
pub const BPM: f64 = 174.0;
/// F1, where the lines of this music live.
const KEY: u8 = 29;
const HZ: f64 = 43.653_5;
const BEAT: f64 = 60.0 / BPM;

// The tests ask for fewer of them than the table prints.
#[allow(dead_code)]
pub struct Tight {
    /// Between the loudest and the quietest moment of the fundamental of a held note, dB.
    pub sub_range: f32,
    /// From the start of a short note, one of many, to half of its peak, in ms.
    pub attack: f32,
    /// From the end of a held note to 40 dB down, in ms.
    pub release: f32,
    /// How alike left and right are, 1 to -1: 60 to 120 Hz, to 200, to 800, over 800.
    pub alike: [f32; 4],
    /// Level against the whole sound, dB: under 62 Hz, to 120, to 250, to 600, to 2000, to 6000, over.
    pub bands: [f32; 7],
    /// What a speaker that starts at 180 Hz plays of it, dB against the whole.
    pub small_speaker: f32,
    pub crest: f32,
    /// How well the movement of bars three and four follows that of one and two, 1 is exactly.
    pub in_time: f32,
}

fn rms(x: &[f32]) -> f32 {
    (x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32).sqrt()
}

/// 24 dB per octave on both ends; an end at 0 is left open.
fn band(x: &[f32], from: f64, to: f64) -> Vec<f32> {
    let mut y = x.to_vec();
    for (kind, hz) in [('h', from), ('l', to)] {
        if hz > 0.0 {
            for q in [0.54, 1.31] {
                y = Biquad::new(kind, hz, q, RATE).run(&y);
            }
        }
    }
    y
}

/// Level of the fundamental over time, a value every quarter of a cycle: averaged over four
/// cycles with a soft window, which leaves out all harmonics.
fn fundamental(x: &[f32]) -> Vec<f32> {
    let quarter = RATE / HZ / 4.0;
    let parts: Vec<(f64, f64)> = (0..(x.len() as f64 / quarter) as usize)
        .map(|i| {
            let (from, to) = ((i as f64 * quarter) as usize, ((i + 1) as f64 * quarter) as usize);
            x[from..to].iter().enumerate().fold((0.0, 0.0), |(re, im), (n, v)| {
                let (s, c) = (std::f64::consts::TAU * HZ * (from + n) as f64 / RATE).sin_cos();
                (re + f64::from(*v) * c, im + f64::from(*v) * s)
            })
        })
        .collect();
    let window: Vec<f64> = (0..16).map(|i| 1.0 - ((i as f64 + 0.5) / 16.0 * std::f64::consts::TAU).cos()).collect();
    parts
        .windows(16)
        .map(|w| {
            let (re, im) = w.iter().zip(&window).fold((0.0, 0.0), |(re, im), (p, g)| (re + p.0 * g, im + p.1 * g));
            db((2.0 * re.hypot(im) / (16.0 * quarter)) as f32)
        })
        .collect()
}

/// Largest value within a cycle of the note, looked at every millisecond.
fn peaks(x: &[f32], span_ms: usize) -> Vec<f32> {
    let ms: Vec<f32> = x.chunks(48).map(|c| c.iter().fold(0.0, |m: f32, v| m.max(v.abs()))).collect();
    (0..ms.len()).map(|i| ms[i..(i + span_ms).min(ms.len())].iter().fold(0.0, |m: f32, v| m.max(*v))).collect()
}

fn alike(l: &[f32], r: &[f32]) -> f32 {
    let (a, b) = (rms(l), rms(r));
    if a * b < 1e-9 { 1.0 } else { l.iter().zip(r).map(|(x, y)| x * y).sum::<f32>() / l.len() as f32 / (a * b) }
}

/// Fourteen bands over 160 Hz, 25 ms apart, each around its own average: the second half against
/// the first.
fn in_time(x: &[f32]) -> f32 {
    let half = x.len() / 2400;
    let (mut both, mut first, mut second) = (0.0, 1e-9, 1e-9);
    for k in 0..14 {
        let y = Biquad::new('b', 160.0 * 1.32f64.powi(k), 4.0, RATE).run(x);
        let v: Vec<f32> = y.chunks(1200).map(|c| db(rms(c)).max(-66.0)).collect();
        let v = &v[..2 * half];
        let mean = v.iter().sum::<f32>() / v.len() as f32;
        for (a, b) in v[..half].iter().zip(&v[half..]) {
            both += (a - mean) * (b - mean);
            first += (a - mean).powi(2);
            second += (b - mean).powi(2);
        }
    }
    both / (first * second).sqrt()
}

pub fn measure(p: &Patch) -> Tight {
    let note = |beat: f64, beats: f64| RenderNote { beat, beats, key: KEY, velocity: 0.9 };
    let frame = |beats: f64| (beats * BEAT * RATE) as usize;
    let held: Sound = render(p, RATE, &[note(0.0, 16.0)], BPM, 16.0 * BEAT + 0.4);
    let end = frame(16.0);
    let [l, r] = [&held[0][..end], &held[1][..end]];
    let middle: Vec<f32> = l.iter().zip(r).map(|(l, r)| 0.5 * (l + r)).collect();
    let whole = db(rms(&middle));

    // Without the first tenth of a second, which belongs to the start.
    let low = fundamental(&middle);
    let low = &low[(0.1 * HZ * 4.0) as usize..];
    let sub_range = low.iter().copied().fold(f32::MIN, f32::max) - low.iter().copied().fold(f32::MAX, f32::min);

    let edges = [0.0, 62.0, 120.0, 250.0, 600.0, 2000.0, 6000.0, 0.0];
    let bands = std::array::from_fn(|i| db(rms(&band(&middle, edges[i], edges[i + 1]))) - whole);
    let sides = [(60.0, 120.0), (120.0, 200.0), (200.0, 800.0), (800.0, 0.0)];
    let alike = sides.map(|(from, to)| alike(&band(l, from, to), &band(r, from, to)));

    let both: Vec<f32> = held[0].iter().zip(&held[1]).map(|(l, r)| l.abs().max(r.abs())).collect();
    let before = peaks(&both[end - 9600..end], 24).iter().take(170).sum::<f32>() / 170.0;
    let after = peaks(&both[end..], 24);
    let release = after.iter().position(|v| *v < 0.01 * before).unwrap_or(after.len()) as f32;

    // Eighths with a gap: each has to start by itself.
    let hits: Vec<RenderNote> = (0..8).map(|i| note(0.5 * f64::from(i), 0.4)).collect();
    let [l, r] = render(p, RATE, &hits, BPM, 4.0 * BEAT);
    let mut attacks: Vec<f32> = (1..8)
        .map(|i| {
            let from = frame(0.5 * f64::from(i));
            let hit: Vec<f32> = l[from..from + 6000].iter().zip(&r[from..]).map(|(l, r)| l.abs().max(r.abs())).collect();
            let top = hit.iter().copied().fold(0.0, f32::max);
            hit.iter().position(|v| *v > 0.5 * top).unwrap_or(6000) as f32 / 48.0
        })
        .collect();
    attacks.sort_by(f32::total_cmp);

    Tight {
        sub_range,
        attack: attacks[3],
        release,
        alike,
        bands,
        small_speaker: db(rms(&band(&middle, 180.0, 0.0))) - whole,
        crest: db(middle.iter().fold(0.0, |m: f32, v| m.max(v.abs()))) - whole,
        in_time: in_time(&middle),
    }
}
