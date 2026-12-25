//! Multiband squash: three bands, each pushed down from above and pulled up from below toward the
//! same level, until everything is in your face.

use crate::split::{Corner, Crossover};
use crate::tools::{clamp, db, guard, out, peak_of, pieces, unit, warp, Lin, Pair, Tail};
use crate::SquashSettings;
use std::array::from_fn;

const CROSS_HZ: [f64; 2] = [88.3, 2500.0];

struct Band {
    /// Above this level (dB, RMS) it is pushed down, by `over`.
    top: f64,
    over: f64,
    /// Below this one it is pulled up.
    bottom: f64,
    /// Seconds.
    attack: f64,
    release: f64,
    /// dB that bring the squashed band back up.
    makeup: f64,
}

const BANDS: [Band; 3] = [
    Band { top: -33.8, over: 1.0 - 1.0 / 66.7, bottom: -40.8, attack: 0.048, release: 0.28, makeup: 18.0 },
    Band { top: -30.2, over: 1.0 - 1.0 / 66.7, bottom: -41.8, attack: 0.022, release: 0.28, makeup: 14.0 },
    Band { top: -35.5, over: 1.0, bottom: -40.8, attack: 0.0135, release: 0.13, makeup: 15.0 },
];
/// How far quiet sound is pulled toward `bottom`.
const UNDER: f64 = 1.0 - 1.0 / 4.17;
/// Between these levels the squash lets go, so that hiss and silence are left alone.
const GATE: [f64; 2] = [-86.0, -66.0];
/// Frames between new gains, counted by the unit itself so that blocks do not matter.
const GRID: usize = 16;

/// Three-band up-and-down compressor.
pub struct Squash {
    sr: f64,
    target: SquashSettings,
    /// Band levels (gains) and depth at the end of the last block.
    now: Option<[f64; 3]>,
    first: Crossover,
    second: Crossover,
    turn: Crossover,
    corners: [Corner; 2],
    /// Smoothed power per band.
    power: [f64; 3],
    db: [f64; 3],
    gain: [Lin; 3],
    last_gain: [f64; 3],
    left: usize,
    tail: Tail,
}

impl Squash {
    pub fn new(sample_rate: f64) -> Self {
        let sr = sample_rate.max(8000.0);
        Self {
            sr,
            target: SquashSettings::default(),
            now: None,
            first: Crossover::default(),
            second: Crossover::default(),
            turn: Crossover::default(),
            corners: CROSS_HZ.map(|hz| Corner::of(warp(hz, sr))),
            power: [0.0; 3],
            db: [0.0; 3],
            gain: [Lin::new(1.0, 1.0, 1); 3],
            last_gain: [1.0; 3],
            left: 0,
            tail: Tail::new(),
        }
    }

    pub fn set(&mut self, settings: &SquashSettings) {
        self.target = *settings;
    }

    /// What each band is being turned up or down by, in dB (low, mid, high), for meters.
    pub fn gains(&self) -> [f32; 3] {
        self.db.map(|v| v as f32)
    }

    /// New gains for the next `GRID` frames.
    fn follow(&mut self) {
        let s = &self.target;
        let (depth, up, down) = (unit(s.depth), unit(s.up), unit(s.down));
        for (b, band) in BANDS.iter().enumerate() {
            let level = 10.0 * self.power[b].max(1e-12).log10();
            let gate = ((level - GATE[0]) / (GATE[1] - GATE[0])).clamp(0.0, 1.0);
            let gate = gate * gate * (3.0 - 2.0 * gate);
            let push = (level - band.top).max(0.0) * band.over * down;
            let pull = (band.bottom - level).max(0.0) * UNDER * up;
            self.db[b] = depth * gate * (pull - push + band.makeup * down);
            let to = db(self.db[b]);
            self.gain[b] = Lin::new(self.last_gain[b], to, GRID);
            self.last_gain[b] = to;
        }
    }

    pub fn process(&mut self, l: &mut [f32], r: &mut [f32]) {
        pieces(l, r, |l, r| self.block(l, r));
    }

    fn block(&mut self, l: &mut [f32], r: &mut [f32]) {
        let n = l.len();
        let input = peak_of(l, r);
        let s = self.target;
        let to = [s.low, s.mid, s.high].map(|v| db(clamp(v, -24.0, 24.0)));
        let from = self.now.replace(to).unwrap_or(to);
        let mut level: [Lin; 3] = from_fn(|b| Lin::new(from[b], to[b], n));
        let time = clamp(s.time, 0.1, 10.0) * self.sr;
        let rates: [[f64; 2]; 3] = from_fn(|b| [BANDS[b].attack, BANDS[b].release].map(|t| 1.0 - (-1.0 / (t * time)).exp()));
        for (l, r) in l.iter_mut().zip(r.iter_mut()) {
            if self.left == 0 {
                self.left = GRID;
                self.follow();
            }
            self.left -= 1;
            let x = Pair::new(guard(*l), guard(*r));
            let (low, rest) = self.first.tick(x, self.corners[0]);
            let (mid, high) = self.second.tick(rest, self.corners[1]);
            // The low band must turn its phases as the other two did, or the sum would dip.
            let bands = [self.turn.turn(low, self.corners[1]), mid, high];
            let mut y = Pair::ZERO;
            for b in 0..3 {
                let v = bands[b].0;
                // Both sides together, so the picture stays put.
                let p = 0.5 * (v[0] * v[0] + v[1] * v[1]);
                let rate = if p > self.power[b] { rates[b][0] } else { rates[b][1] };
                self.power[b] += (p - self.power[b]) * rate;
                y += bands[b] * (self.gain[b].next() * level[b].next());
            }
            *l = out(y.0[0]);
            *r = out(y.0[1]);
        }
        for c in [&mut self.first, &mut self.second, &mut self.turn] {
            c.flush();
        }
        self.tail.feed(input.max(peak_of(l, r)), n);
        if self.tail.over((0.1 * self.sr) as usize) {
            self.power.iter_mut().for_each(|p| *p = if *p < 1e-30 { 0.0 } else { *p });
        }
    }

    pub fn reset(&mut self) {
        let target = self.target;
        *self = Self::new(self.sr);
        self.target = target;
    }

    pub fn idle(&self) -> bool {
        self.tail.over((0.1 * self.sr) as usize)
    }
}
