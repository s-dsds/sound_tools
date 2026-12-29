//! What all kicks go through together: shelf, ceiling, the way down from the high rate, width, level.

use crate::config::{gain, Cut};
use crate::filter::{AllPass, Coefs, Filter, Kind};
use crate::middle::Seen;
use crate::params::{self, Values, TABLE};
use dsp_kit::clip::{Clip, Curve};
use dsp_kit::oversample::Down;
use std::f64::consts::FRAC_1_SQRT_2;

const SHELF_HZ: f64 = 6000.0;
/// Gain into the ceiling: +1.9 dB.
const PUSH: f64 = 1.25;
/// Where the ceiling is. The way down lets the corners of a flat wave stand out by a tenth and more;
/// cutting those off at the low rate would fold them back.
const CEILING: f64 = 0.8;
/// How much everything makes room for the side at full width.
const ROOM: f64 = 0.8;
/// Nothing goes over this at a volume of 0 dB: -0.3 dB.
pub const LIMIT: f64 = 0.966;
/// The side of the stereo field begins here.
const SIDE_HZ: f64 = 300.0;
/// The side against the tail it is made of, at full width.
const SIDE: f64 = 0.45;
const TURNS: [f64; 6] = [420.0, 800.0, 1500.0, 2900.0, 5500.0, 10_500.0];
/// Seconds until nothing rings any more.
const RING: f64 = 0.02;
/// Seconds in which levels arrive.
const EASE: f64 = 0.003;

/// A level on its way.
#[derive(Clone, Copy, Debug, Default)]
struct Level {
    now: f64,
    to: f64,
}

impl Level {
    #[inline]
    fn next(&mut self, ease: f64) -> f64 {
        if self.now != self.to {
            self.now = if (self.to - self.now).abs() < 1e-5 { self.to } else { self.now + ease * (self.to - self.now) };
        }
        self.now
    }
}

pub(crate) struct Bus {
    ease: f64,
    /// Frames for [`RING`], and how many of them are left.
    ring: usize,
    left: usize,
    rate: f64,
    shelf_db: Level,
    shelf_at: f64,
    volume: Level,
    width: Level,
    /// -1 left to 1 right.
    pan: Level,
    shelf: Coefs,
    low: Coefs,
    turns: [f64; 6],
    shelves: [Filter; 2],
    ceiling: Clip,
    seen: Seen,
    lows: [Filter; 3],
    all: [AllPass; 6],
    mid: Down,
    side: Down,
}

impl Bus {
    pub fn new(rate: f64, ratio: usize) -> Self {
        let high = rate * ratio as f64;
        Self {
            ease: 1.0 - (-1.0 / (EASE * rate)).exp(),
            ring: (RING * rate) as usize + 2 * Down::LATENCY,
            left: 0,
            rate: high,
            shelf_db: Level::default(),
            shelf_at: 0.0,
            volume: Level::default(),
            width: Level::default(),
            pan: Level::default(),
            shelf: Coefs::default(),
            low: Coefs::new(Kind::LowCut { q: FRAC_1_SQRT_2 }, SIDE_HZ, high),
            turns: TURNS.map(|hz| AllPass::coef(hz, high)),
            shelves: Default::default(),
            ceiling: Clip::default(),
            seen: Seen::default(),
            lows: Default::default(),
            all: Default::default(),
            mid: Down::new(ratio),
            side: Down::new(ratio),
        }
    }

    pub fn aim(&mut self, v: &Values, cut: Cut) {
        self.shelf_db.to = if cut == Cut::Out { f64::from(v[params::SHELF]) } else { 0.0 };
        self.width.to = f64::from(v[params::WIDTH]);
        let db = v[params::VOLUME];
        self.volume.to = if db <= TABLE[params::VOLUME].spec.min { 0.0 } else { gain(f64::from(db)) };
    }

    pub fn aim_pan(&mut self, pan: f64) {
        self.pan.to = pan;
    }

    /// Everything where it is to be, and nothing that rings.
    pub fn settle(&mut self) {
        for level in [&mut self.shelf_db, &mut self.volume, &mut self.width, &mut self.pan] {
            level.now = level.to;
        }
        self.shelve();
        self.clear();
    }

    fn clear(&mut self) {
        self.left = 0;
        (self.shelves, self.lows, self.all) = Default::default();
        self.ceiling.reset();
        self.mid.reset();
        self.side.reset();
    }

    fn shelve(&mut self) {
        self.shelf_at = self.shelf_db.now;
        self.shelf = Coefs::new(Kind::HighShelf { db: self.shelf_at }, SHELF_HZ, self.rate);
    }

    pub fn is_quiet(&self) -> bool {
        self.left == 0
    }

    /// Something comes in: keep going until it has rung out.
    pub fn wake(&mut self) {
        self.left = self.ring;
    }

    /// What the ceiling made of the last frame.
    pub fn seen(&self) -> Seen {
        self.seen
    }

    /// One frame: all sound and the tail alone at the high rate, both sides of the output back.
    #[inline]
    pub fn frame(&mut self, main: &mut [f64], tail: &mut [f64]) -> [f32; 2] {
        self.shelf_db.next(self.ease);
        if self.shelf_db.now != self.shelf_at {
            self.shelve();
        }
        let (mut sum, mut squares) = (0.0, 0.0);
        for x in main.iter_mut() {
            let y = self.ceiling.tick(Curve::Soft, PUSH * self.shelves[0].tick(&self.shelf, *x));
            (sum, squares) = (sum + y, squares + y * y);
            *x = CEILING * y;
        }
        let part = 1.0 / main.len() as f64;
        self.seen = Seen { mean: CEILING * part * sum, slope: CEILING * PUSH * (1.0 - part * squares) };
        let width = self.width.next(self.ease);
        let less = 1.0 / (1.0 + ROOM * width);
        let mid = (less * self.mid.run(main)).clamp(-LIMIT, LIMIT);
        let side = if width > 0.0 {
            for x in tail.iter_mut() {
                let y = self.lows.iter_mut().fold(*x, |x, f| f.tick(&self.low, x));
                let y = self.all.iter_mut().zip(self.turns).fold(y, |y, (f, c)| f.tick(c, y));
                *x = SIDE * less * width * self.shelves[1].tick(&self.shelf, y);
            }
            // Hardly ever needed: where there is no room beside the middle, the side gives way.
            let room = LIMIT - mid.abs();
            self.side.run(tail).clamp(-room, room)
        } else {
            0.0
        };
        let (volume, pan) = (self.volume.next(self.ease), self.pan.next(self.ease));
        self.left = self.left.saturating_sub(1);
        if self.left == 0 {
            self.clear();
        }
        [(volume * (1.0 - pan).min(1.0) * (mid + side)) as f32, (volume * (1.0 + pan).min(1.0) * (mid - side)) as f32]
    }
}
