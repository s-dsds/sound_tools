//! The big steel plate that hung in the cellar of every good studio of the seventies.
//!
//! ```text
//! in ─ pre-delay ─ low cut ─ steel ─ smear ─┬─ 36 ways across it ──┬─ pickups ─ mix with dry
//!                                           └─ 16 bending lines ───┘
//! ```
//!
//! Waves that bend a thin plate run faster the higher they are, as the square root of the frequency
//! (Cremer and Heckl, "Structure-Borne Sound"): over a metre and a half millimetre of steel some 3 ms
//! at 10 kHz and 9 ms at 1 kHz. So a drum hits at once with a bright splash and the body follows, and
//! it is dense from the first moment, as a plate has its tones evenly over all frequencies where a room
//! has few at the bottom (Arcas and Chaigne, "On the quality of plate reverberation", Applied Acoustics
//! 2010, measured both). Here allpasses let the lows wait, once on the way in and again in every round.

use crate::early::{Early, Layout};
use crate::grid::{Glide, Past, Ramp, Steps, GRID};
use crate::late::{Decay, Late};
use crate::mono::rate;
use crate::room::blend;
use crate::section::{Coefs, Section};
use crate::PlateSettings;
use bass_fx::parts::{clamp, guard, out, peak_of, unit, Pair, Tail};
use std::f64::consts::{PI, TAU};

/// Hz above which the allpasses of the steel let go: eight of each. They run side by side, each group on
/// what the one before gave a frame ago, or the processor would wait for every single one.
const STEEL: [f64; GROUPS] = [260.0, 720.0, 2000.0, 5600.0];
const GROUPS: usize = 4;
const LANES: usize = 2 * GROUPS;
const EACH: usize = 8;
/// Milliseconds.
const SMEARS: [f64; 4] = [0.83, 1.49, 2.57, 4.07];
const SPAN: f64 = 62.0;
const LONGEST_WAIT: f64 = 200.0;
/// Size of the long lines against those of a middling room: long, so that there are enough tones.
const SCALE: f64 = 1.7;
/// Seconds the pre-delay takes to fade from one length to another.
const FADE: f64 = 0.03;

/// The way from the driver into the plate.
struct Steel {
    bend: [f32; LANES],
    x: [[f32; LANES]; EACH],
    y: [[f32; LANES]; EACH],
    handed: [f32; LANES],
}

impl Steel {
    fn new(sr: f64) -> Self {
        let bend = std::array::from_fn(|i| {
            let g = (PI * (STEEL[i / 2] / sr).min(0.45)).tan();
            ((g - 1.0) / (g + 1.0)) as f32
        });
        Self { bend, x: [[0.0; LANES]; EACH], y: [[0.0; LANES]; EACH], handed: [0.0; LANES] }
    }

    #[inline(always)]
    fn tick(&mut self, l: f32, r: f32) -> [f32; 2] {
        let mut v = self.handed;
        // The highs of the last group are first in time, so it stands last in line.
        (v[0], v[1]) = (l, r);
        for (x, y) in self.x.iter_mut().zip(&mut self.y) {
            for k in 0..LANES {
                let to = (v[k] - y[k]) * self.bend[k] + x[k];
                x[k] = v[k];
                y[k] = to;
                v[k] = to;
            }
        }
        self.handed = std::array::from_fn(|k| if k < 2 { 0.0 } else { v[k - 2] });
        [v[LANES - 2], v[LANES - 1]]
    }

    fn flush(&mut self) {
        for v in self.x.iter_mut().chain(&mut self.y).flatten().chain(&mut self.handed) {
            if !(v.abs() > 1e-15) {
                *v = 0.0;
            }
        }
    }
}

/// Plate reverb, stereo in and out.
pub struct Plate {
    sr: f64,
    target: PlateSettings,
    clock: usize,
    fresh: bool,
    /// Gains of dry, wet, first ways and tail.
    knobs: Glide<4>,
    /// Decay (its logarithm), damper, low cut (its logarithm).
    steel: Glide<3>,
    wait: [Past; 2],
    /// Frames of pre-delay before and after a change, and how far the second has faded in.
    waits: [usize; 2],
    fade: [f64; 2],
    cut: Section,
    cut_c: Coefs,
    bend: Steel,
    early: Early,
    late: Late<2>,
    wall: f32,
    top: Pair,
    tail: Tail,
    /// Nothing dry comes out.
    alone: bool,
}

impl Plate {
    pub fn new(sample_rate: f64) -> Self {
        let sr = sample_rate.max(8000.0);
        let frames = (LONGEST_WAIT * 1e-3 * sr) as usize + GRID;
        Self {
            sr,
            target: PlateSettings::default(),
            clock: 0,
            fresh: true,
            knobs: Glide::new(0.008, sr),
            steel: Glide::new(0.03, sr),
            wait: std::array::from_fn(|_| Past::new(frames)),
            waits: [0; 2],
            fade: [1.0; 2],
            cut: Section::default(),
            cut_c: Coefs::FLAT,
            bend: Steel::new(sr),
            early: Early::new(0x1F35_7BD1, SMEARS, SPAN, sr),
            late: Late::new(SCALE, 0.1, [420.0, 1600.0], sr),
            wall: 1.0,
            top: Pair::ZERO,
            tail: Tail::new(),
            alone: false,
        }
    }

    pub fn set(&mut self, settings: &PlateSettings) {
        self.target = *settings;
    }

    /// In place.
    pub fn process(&mut self, l: &mut [f32], r: &mut [f32]) {
        self.steps(l, r);
    }

    /// Gives only what it adds, whatever Mix says.
    pub fn alone(&mut self, on: bool) {
        self.alone = on;
    }

    pub fn reset(&mut self) {
        self.wait.iter_mut().for_each(Past::clear);
        self.early.clear();
        self.late.clear();
        self.late.rewind();
        self.knobs.reset();
        self.steel.reset();
        self.bend = Steel::new(self.sr);
        (self.cut, self.top) = (Section::default(), Pair::ZERO);
        (self.clock, self.fresh) = (0, true);
        self.tail = Tail::new();
    }

    pub fn idle(&self) -> bool {
        self.tail.over(((0.13 + LONGEST_WAIT * 1e-3) * self.sr) as usize)
    }
}

impl Steps for Plate {
    fn clock(&mut self) -> &mut usize {
        &mut self.clock
    }

    fn steer(&mut self) {
        let s = &self.target;
        let fresh = std::mem::take(&mut self.fresh);
        let wait = (clamp(s.predelay, 0.0, LONGEST_WAIT as f32) * 1e-3 * self.sr).round() as usize;
        self.fade[0] = self.fade[1];
        if fresh {
            (self.waits, self.fade) = ([wait; 2], [1.0; 2]);
        } else if self.fade[1] >= 1.0 && self.waits[1] != wait {
            (self.waits, self.fade) = ([self.waits[1], wait], [0.0; 2]);
        }
        if self.fade[0] < 1.0 {
            self.fade[1] = (self.fade[0] + GRID as f64 / (FADE * self.sr)).min(1.0);
        }

        let to = [clamp(s.decay, 0.8, 4.0).ln(), unit(s.damper), clamp(s.lowcut, 20.0, 1000.0).ln()];
        let moved = self.steel.step(&to);
        let [decay, damper, cut] = self.steel.now;
        let decay = decay.exp();
        let news = moved.then(|| {
            // The damper, a felt that is moved closer, takes the highs first.
            self.cut_c = Coefs::high(cut.exp(), 0.7, self.sr);
            self.wall = rate(1.0 / (TAU * 15_000.0 * (-0.9 * damper).exp()), self.sr) as f32;
            Decay { low: decay * 1.05, high: decay * (0.4 - 0.29 * damper), corner: 3200.0 - 1400.0 * damper }
        });
        if fresh {
            self.early.steer(&Layout { span: SPAN, gap: 0.0, decay: 1.6 }, true);
            self.late.resize(SCALE, true);
        }
        self.late.steer(news.as_ref(), 1.0, fresh);
        let share = (-13.8 * 0.021 * SCALE / decay).exp();
        let [dry, wet] = blend(unit(s.mix));
        let dry = if self.alone { 0.0 } else { dry };
        // As loud as what goes in, between 300 Hz and 3 kHz.
        let wet = 1.42 * wet;
        self.knobs.step(&[dry, wet, (1.0 - share).sqrt(), share.sqrt()]);
        self.cut.flush();
        self.top.flush();
        self.bend.flush();
        self.early.flush();
        self.late.flush();
    }

    fn piece(&mut self, at: usize, l: &mut [f32], r: &mut [f32]) {
        let n = l.len();
        let mut dry = [[0.0f32; GRID]; 2];
        for (dry, x) in dry.iter_mut().zip([&*l, &*r]) {
            dry.iter_mut().zip(x).for_each(|(dry, x)| *dry = guard(*x));
        }
        let fade = Ramp::new(self.fade[0], self.fade[1], at);
        let mut x = [[0.0f32; GRID]; 2];
        for ((past, dry), x) in self.wait.iter_mut().zip(&dry).zip(&mut x) {
            past.push(&dry[..n]);
            x[..n].copy_from_slice(past.row(self.waits[1] + n, n));
            if self.fade[0] < 1.0 {
                let was = past.row(self.waits[0] + n, n);
                for (i, (x, was)) in x.iter_mut().zip(was).enumerate() {
                    *x = was + (*x - was) * fade.at(i) as f32;
                }
            }
        }
        for i in 0..n {
            let v = self.cut.tick(&self.cut_c, Pair::new(x[0][i], x[1][i]));
            let [a, b] = self.bend.tick(v.0[0] as f32, v.0[1] as f32);
            (x[0][i], x[1][i]) = (a, b);
        }
        let (mut near, mut far) = ([[0.0f32; GRID]; 2], [[0.0f32; GRID]; 2]);
        self.early.run(at, n, &mut x, self.wall, &mut near);
        self.late.run(at, n, &x, None, &mut far);
        let [through, wet, early, late] = std::array::from_fn(|i| self.knobs.line(i, at));
        let pickup = rate(1.0 / (TAU * 12_000.0), self.sr);
        for i in 0..n {
            let v = Pair::new(near[0][i], near[1][i]) * early.at(i) + Pair::new(far[0][i], far[1][i]) * late.at(i);
            self.top += (v - self.top) * pickup;
            let y = Pair::new(dry[0][i], dry[1][i]) * through.at(i) + self.top * wet.at(i);
            (l[i], r[i]) = (out(y.0[0]), out(y.0[1]));
        }
        let [a, b] = &dry;
        self.tail.feed(peak_of(&a[..n], &b[..n]).max(self.late.loudest()).max(peak_of(l, r)), n);
    }
}
