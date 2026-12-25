//! Hyper: six wandering copies around the sound, and a short wide space. The low end is left
//! alone, or the copies would beat against it and hollow it out.

use crate::line::Line;
use crate::tools::{clamp, guard, out, peak_of, pieces, unit, warp, Lin, Pair, Tail};
use crate::HyperSettings;
use std::array::from_fn;
use std::f64::consts::TAU;

/// Copies per side.
const COPIES: usize = 3;
/// Middle delay and largest swing of the copies, in ms.
const BASE_MS: [f64; COPIES] = [7.3, 10.9, 14.7];
const SWING_MS: f64 = 5.0;
/// The space: delays in ms at full size and gains. Each side hears both.
const SPACE_MS: [[f64; 2]; 2] = [[17.3, 31.1], [23.9, 38.7]];
/// Everything under this stays dry.
const KEEP_HZ: f64 = 160.0;
/// Frames between new positions of the copies, counted by the unit itself.
const GRID: usize = 16;

/// Chorus and a short wide space.
pub struct Hyper {
    sr: f64,
    target: HyperSettings,
    /// Mix at the end of the last block.
    now: Option<f64>,
    line: Line,
    space: Line,
    low: Pair,
    low_c: f64,
    phase: f64,
    /// Delays of the copies (left, right), of the space, and the level of the space.
    copies: [[Lin; 2]; COPIES],
    taps: [[Lin; 2]; 2],
    level: Lin,
    last: Option<([[f64; 2]; COPIES], f64)>,
    left: usize,
    tail: Tail,
}

impl Hyper {
    pub fn new(sample_rate: f64) -> Self {
        let sr = sample_rate.max(8000.0);
        let g = warp(KEEP_HZ, sr);
        Self {
            sr,
            target: HyperSettings::default(),
            now: None,
            line: Line::new((0.03 * sr) as usize),
            space: Line::new((0.06 * sr) as usize),
            low: Pair::ZERO,
            low_c: g / (1.0 + g),
            phase: 0.0,
            copies: [[Lin::STILL; 2]; COPIES],
            taps: [[Lin::STILL; 2]; 2],
            level: Lin::STILL,
            last: None,
            left: 0,
            tail: Tail::new(),
        }
    }

    pub fn set(&mut self, settings: &HyperSettings) {
        self.target = *settings;
    }

    /// Where the copies and the space go in the next `GRID` frames.
    fn steer(&mut self) {
        let s = &self.target;
        let rate = clamp(s.rate, 0.05, 10.0);
        self.phase = (self.phase + rate * GRID as f64 / self.sr).fract();
        // Fast movement swings less far, or it would stop being a chorus and turn seasick.
        let swing = SWING_MS * unit(s.detune) / (1.0 + rate);
        let ms = 1e-3 * self.sr;
        let to: [[f64; 2]; COPIES] = from_fn(|c| {
            from_fn(|side| {
                let phase = self.phase + (2 * c + side) as f64 / (2 * COPIES) as f64;
                (BASE_MS[c] + swing * (TAU * phase).sin()) * ms
            })
        });
        // The size glides slowly enough to bend pitches only a little.
        let size = unit(s.size);
        let was = self.last.map_or((to, size), |(copies, was)| (copies, was));
        let size = was.1 + (size - was.1) * (1.0 - (-(GRID as f64) / (0.05 * self.sr)).exp());
        self.copies = from_fn(|c| from_fn(|side| Lin::new(was.0[c][side], to[c][side], GRID)));
        let scale = |size: f64| (0.25 + 0.75 * size) * ms;
        self.taps = from_fn(|t| from_fn(|side| Lin::new(SPACE_MS[side][t] * scale(was.1), SPACE_MS[side][t] * scale(size), GRID)));
        self.level = Lin::new(0.9 * was.1.sqrt(), 0.9 * size.sqrt(), GRID);
        self.last = Some((to, size));
    }

    pub fn process(&mut self, l: &mut [f32], r: &mut [f32]) {
        pieces(l, r, |l, r| self.block(l, r));
    }

    fn block(&mut self, l: &mut [f32], r: &mut [f32]) {
        let n = l.len();
        let input = peak_of(l, r);
        let to = unit(self.target.mix);
        let mut mix = Lin::new(self.now.replace(to).unwrap_or(to), to, n);
        for (l, r) in l.iter_mut().zip(r.iter_mut()) {
            if self.left == 0 {
                self.left = GRID;
                self.steer();
            }
            self.left -= 1;
            let x = Pair::new(guard(*l), guard(*r));
            // First-order halves that add up to exactly the input.
            let v = (x - self.low) * self.low_c;
            let low = self.low + v;
            self.low = low + v;
            let high = x - low;
            self.line.push(high);
            let mut wet = Pair::ZERO;
            for c in &mut self.copies {
                wet += self.line.read_apart(c[0].next(), c[1].next());
            }
            wet = wet * 0.62;
            self.space.push(wet + high * 0.5);
            let [a, b] = &mut self.taps;
            let near = self.space.read_apart(a[0].next(), a[1].next());
            let far = self.space.read_apart(b[0].next(), b[1].next());
            // Sides swapped and turned over: wide, and gone in mono.
            wet += (near - far.swapped() + (far - near.swapped()) * 0.5) * (0.5 * self.level.next());
            let y = x + (wet - high) * mix.next();
            *l = out(y.0[0]);
            *r = out(y.0[1]);
        }
        self.low.flush();
        self.tail.feed(input.max(peak_of(l, r)), n);
    }

    pub fn reset(&mut self) {
        self.now = None;
        self.line.clear();
        self.space.clear();
        self.low = Pair::ZERO;
        self.phase = 0.0;
        self.last = None;
        self.left = 0;
        self.tail = Tail::new();
    }

    pub fn idle(&self) -> bool {
        self.tail.over((0.08 * self.sr) as usize)
    }
}
