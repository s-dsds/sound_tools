//! What the tests of the engine share.
#![allow(dead_code)]

#[path = "../../examples/common/mod.rs"]
pub mod measures;

#[allow(unused_imports)]
pub use measures::{db, keys, loudness, mono, notes, part, peak, rms, style_keys, SR};
use string_engine::{factory_take, Engine, Kind, Patch, RenderNote};

/// Runs on for a while. Left and right.
pub fn run(e: &mut Engine, seconds: f64) -> [Vec<f32>; 2] {
    let n = (seconds * e.sample_rate()) as usize;
    let (mut l, mut r) = (vec![0.0; n], vec![0.0; n]);
    e.process(&mut l, &mut r);
    [l, r]
}

/// Runs until nothing sounds; the seconds that took, or None after `most`.
pub fn until_idle(e: &mut Engine, most: f64) -> Option<f64> {
    let mut seconds = 0.0;
    while !e.is_idle() {
        if seconds > most {
            return None;
        }
        run(e, 0.02);
        seconds += 0.02;
    }
    Some(seconds)
}

/// Without chance, hum and tape machine, through new speakers: what is measured is the note.
pub fn dry(kind: Kind) -> Patch {
    dry_take(kind, 0)
}

/// The same in one of the takes of the instrument.
pub fn dry_take(kind: Kind, take: usize) -> Patch {
    let p = factory_take(kind, 0, take).clone().with("play_human", 0.0).with("tape_on", 0.0).with("amp_age", 0.0);
    if kind == Kind::Upright { p } else { p.with("pickup_hum", 0.0) }
}

/// Every take of every instrument.
pub fn every_take() -> Vec<(Kind, usize)> {
    Kind::INSTRUMENTS.into_iter().flat_map(|kind| (0..kind.takes().len()).map(move |take| (kind, take))).collect()
}

/// Every factory sound of an instrument in all its takes, with the name of the take.
pub fn all_takes(kind: Kind) -> impl Iterator<Item = (&'static str, &'static Patch)> {
    let sounds = string_engine::factory_patches(kind).len();
    let takes = kind.takes().iter().enumerate();
    takes.flat_map(move |(t, take)| (0..sounds).map(move |i| (take.name, factory_take(kind, i, t))))
}

/// How loud a sound is between two frequencies, in dB. Steep below, as what is there in a bass is so much
/// louder: 48 dB an octave, and 24 above.
pub fn between(x: &[Vec<f32>; 2], from: f64, to: f64) -> f64 {
    let mut x: Vec<f64> = mono(x).into_iter().map(f64::from).collect();
    for (hz, high) in [(from, true); 4].into_iter().chain([(to, false); 2]) {
        let (w, q) = (std::f64::consts::TAU * hz / SR, std::f64::consts::FRAC_1_SQRT_2);
        let (alpha, cos) = (w.sin() / (2.0 * q), w.cos());
        let (b1, a0) = (if high { -(1.0 + cos) } else { 1.0 - cos }, 1.0 + alpha);
        let (b0, a1, a2) = (b1.abs() * 0.5, -2.0 * cos, 1.0 - alpha);
        let (mut z1, mut z2) = (0.0, 0.0);
        for x in &mut x {
            let y = (b0 * *x + z1) / a0;
            z1 = b1 * *x - a1 * y + z2;
            z2 = b0 * *x - a2 * y;
            *x = y;
        }
    }
    db((x.iter().map(|x| x * x).sum::<f64>() / x.len() as f64).sqrt())
}

pub fn hz(key: f64) -> f64 {
    440.0 * 2f64.powf((key - 69.0) / 12.0)
}

/// Keys struck at half a second, held for a second, after a style key.
pub fn styled(kind: Kind, style: &str, keys: &[u8], velocity: f32) -> Vec<RenderNote> {
    let index = kind.style_named(style).unwrap() as u8;
    let mut all = vec![RenderNote::new(0.9, 2.2, kind.style_key() + index, 1.0)];
    all.extend(notes(keys, 1.0, 2.0, velocity));
    all
}

/// A small deterministic random source.
pub struct Rng(pub u64);
impl Rng {
    pub fn below(&mut self, n: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 20) % n
    }
    pub fn unit(&mut self) -> f32 {
        self.below(10_001) as f32 / 10_000.0
    }
}
