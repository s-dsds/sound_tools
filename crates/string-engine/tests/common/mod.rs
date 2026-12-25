//! What the tests of the engine share.
#![allow(dead_code)]

#[path = "../../examples/common/mod.rs"]
pub mod measures;

#[allow(unused_imports)]
pub use measures::{db, keys, loudness, mono, notes, part, peak, rms, style_keys, SR};
use string_engine::{Engine, Kind, Patch, RenderNote};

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

/// Without chance, hum and room: what is measured is the note.
pub fn dry(kind: Kind) -> Patch {
    let p = Patch::init(kind).with("play_human", 0.0).with("room_mix", 0.0);
    match kind {
        Kind::Upright => p,
        Kind::Offbeat => p.with("pickup_hum", 0.0).with("spring_on", 0.0),
        Kind::Wacka | Kind::Roots => p.with("pickup_hum", 0.0),
    }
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
