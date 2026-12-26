//! The machine everything used to be printed on.
//!
//! ```text
//! in ─ level ─ highs up ─ tape is full ─ highs down ─ reel turns unevenly ─ head bump ─ gap of the head ─ out
//! ```
//!
//! Highs are written louder than they are and played back softer, against the hiss. That is why a tape
//! that gets full takes the edge off the highs first and leaves the rest alone, which is most of what is
//! called warm. The playing head adds a hump where the wavelength on the tape gets as long as the head
//! itself, lower the slower it runs, and drops what lies below. Wow and flutter are kept to what a machine
//! in fair order has.

use crate::grid::{Glide, Ramp, Steps, GRID};
use crate::mono::{flush, rate};
use crate::section::{in_row, Coefs, Section};
use crate::TapeSettings;
use bass_fx::parts::{clamp, db, guard, out, peak_of, soft2, unit, warp, Half, Line, Pair, Tail};
use std::f64::consts::TAU;

/// What a speed does: Hz of the bump, Hz where the head goes deaf, dB the highs are raised by, share of
/// wow and flutter, loudness of the hiss.
const SPEEDS: [[f64; 5]; 3] = [[52.0, 14_500.0, 9.0, 1.35, 1.6], [66.0, 19_500.0, 6.5, 1.0, 1.0], [88.0, 26_000.0, 4.5, 0.6, 0.7]];
/// Hz above which they are raised.
const EMPHASIS: f64 = 2800.0;
/// Level (peak) for which Drive keeps the loudness: a note played with a usual touch.
const USUAL: f64 = 0.28;
/// Wow, drift and flutter: Hz, and share of the pitch at full Wow.
const TURNS: [(f64, f64); 3] = [(0.57, 0.0022), (6.9, 0.0006), (17.3, 0.0002)];
const DRIFT: f64 = 0.0010;
/// Seconds the follower takes to forget: a second or so after the music the hiss has gone.
const HUSH: f64 = 0.15;

const LEVEL: usize = 0;
const LIFT: usize = 1;
const BACK: usize = 2;
const HISS: usize = 3;
const WAIT: usize = 4;

/// Tape machine, stereo, in place.
pub struct Tape {
    sr: f64,
    target: TapeSettings,
    clock: usize,
    fresh: bool,
    /// Gain after the tape, once everything has settled.
    back: f64,
    /// Bump (Hz, dB), end (Hz), highs up (dB), unrest, drive, age, hiss, level (dB).
    make: Glide<9>,
    /// What moves with every frame.
    knobs: Glide<5>,
    up: Half<4>,
    down: Half<4>,
    /// The filter that raises the highs and the one that lowers them again.
    raise: [Pair; 2],
    line: Line,
    turns: [[f64; 2]; 3],
    drift: f64,
    /// Frames the tape is late, before and after this step.
    late: [f64; 2],
    filters: [Section; 4],
    c: [Coefs; 4],
    noise: u32,
    under: Pair,
    /// Loudness of what plays, for the hiss.
    heard: f64,
    tail: Tail,
}

/// Gain that brings a sine of the usual level back to its loudness after a full tape.
fn makeup(gain: f64) -> f64 {
    const STEPS: usize = 12;
    let (mut before, mut after) = (0.0, 0.0);
    for i in 0..STEPS {
        let x = USUAL * (TAU * (i as f64 + 0.5) / (4 * STEPS) as f64).sin();
        before += x * x;
        after += soft2(Pair::of(gain * x), 1.0, 1.0).0[0].powi(2);
    }
    (before / after).sqrt()
}

impl Tape {
    pub fn new(sample_rate: f64) -> Self {
        let sr = sample_rate.max(8000.0);
        let half = Half::new(0.075);
        let mut tape = Self {
            sr,
            target: TapeSettings::default(),
            clock: 0,
            fresh: true,
            back: 1.0,
            make: Glide::new(0.02, sr),
            knobs: Glide::new(0.006, sr),
            up: half.clone(),
            down: half,
            raise: [Pair::ZERO; 2],
            line: Line::new((0.004 * sr) as usize + 8),
            turns: [[1.0, 0.0]; 3],
            drift: 0.0,
            late: [2.0; 2],
            filters: [Section::default(); 4],
            c: [Coefs::FLAT; 4],
            noise: 0,
            under: Pair::ZERO,
            heard: 0.0,
            tail: Tail::new(),
        };
        tape.reset();
        tape
    }

    pub fn set(&mut self, settings: &TapeSettings) {
        self.target = *settings;
    }

    pub fn process(&mut self, l: &mut [f32], r: &mut [f32]) {
        self.steps(l, r);
    }

    pub fn reset(&mut self) {
        self.make.reset();
        self.knobs.reset();
        self.up.reset();
        self.down.reset();
        self.line.clear();
        self.raise = [Pair::ZERO; 2];
        self.filters = [Section::default(); 4];
        (self.turns, self.drift, self.under, self.heard) = ([[1.0, 0.0]; 3], 0.0, Pair::ZERO, 0.0);
        (self.noise, self.clock, self.fresh) = (0x6C07_8965, 0, true);
        self.tail = Tail::new();
    }

    pub fn idle(&self) -> bool {
        self.tail.over((0.06 * self.sr) as usize) && self.heard < 1e-4
    }

    #[inline(always)]
    fn random(&mut self) -> f64 {
        self.noise ^= self.noise << 13;
        self.noise ^= self.noise >> 17;
        self.noise ^= self.noise << 5;
        f64::from(self.noise as i32) * (1.0 / 2_147_483_648.0)
    }
}

impl Steps for Tape {
    fn clock(&mut self) -> &mut usize {
        &mut self.clock
    }

    fn steer(&mut self) {
        let s = self.target;
        let fresh = std::mem::take(&mut self.fresh);
        let [bump, end, lift, unrest, hiss] = SPEEDS[s.speed as usize];
        let hiss = if unit(s.hiss) > 0.0 { hiss * db(-76.0 + 34.0 * unit(s.hiss)) } else { 0.0 };
        let to = [
            bump.ln(),
            5.0 * unit(s.bump),
            end.ln(),
            lift,
            unrest * 2.0 * unit(s.wow).powf(1.5),
            unit(s.drive),
            unit(s.age),
            hiss,
            clamp(s.level, -24.0, 24.0),
        ];
        let moved = self.make.step(&to);
        let [bump, hump, end, lift, unrest, drive, age, hiss, level] = self.make.now;
        if moved {
            let (bump, end) = (bump.exp(), end.exp() * (-0.95 * age).exp());
            self.c = [
                Coefs::high(0.42 * bump, 0.8, self.sr),
                Coefs::bell([bump; 2], 0.8, [hump; 2], self.sr),
                // Tired heads stand away from the tape: a slope from the middle on, and an earlier end.
                Coefs::high_shelf(5200.0, [-3.5 * age; 2], self.sr),
                Coefs::low([end; 2], 0.62, self.sr),
            ];
        }
        // Old tape is full sooner.
        let gain = 0.5 * 12.0f64.powf(drive) * (1.0 + 0.4 * age);
        if moved {
            self.back = makeup(gain) * db(level);
        }

        // The reel goes round, the tape is pulled a little faster and slower.
        let step = GRID as f64 / self.sr;
        let mut late = 0.0;
        for (turn, (hz, much)) in self.turns.iter_mut().zip(TURNS) {
            let w = TAU * hz * step;
            turn[0] -= w * turn[1];
            turn[1] += w * turn[0];
            // Pitch is how fast the delay changes, so the slower the turn, the further it goes.
            late += turn[1] * much / (TAU * hz);
        }
        let r = self.random();
        self.drift += (r * (0.4 / step).sqrt() - self.drift) * (TAU * 0.4 * step);
        late += self.drift.clamp(-2.5, 2.5) * DRIFT / (TAU * 0.6);
        let most: f64 = TURNS.iter().map(|(hz, much)| much / (TAU * hz)).sum::<f64>() + 2.5 * DRIFT / (TAU * 0.6);
        // Oxide wears off in places.
        let worn = 1.0 - 0.08 * age * (self.drift * 7.3).sin().max(0.0);
        self.knobs.step(&[gain, db(lift) - 1.0, self.back, hiss * worn, 2.0 + most * unrest * self.sr]);
        self.late = [if fresh { self.knobs.now[WAIT] } else { self.late[1] }, self.knobs.now[WAIT] + late * unrest * self.sr];

        self.up.flush();
        self.down.flush();
        self.raise.iter_mut().for_each(Pair::flush);
        self.filters.iter_mut().for_each(Section::flush);
        self.under.flush();
        flush(&mut self.heard);
    }

    fn piece(&mut self, at: usize, l: &mut [f32], r: &mut [f32]) {
        let input = peak_of(l, r);
        let fast = 2.0 * self.sr;
        let g = warp(EMPHASIS, fast);
        let pole = g / (1.0 + g);
        let line = |i| self.knobs.line(i, at);
        let (level, lift, back, hiss) = (line(LEVEL), line(LIFT), line(BACK), line(HISS));
        let late = Ramp::new(self.late[0], self.late[1], at);
        let (rise, fall) = (rate(0.01, self.sr), rate(HUSH, self.sr));
        let dull = rate(1.0 / (TAU * 900.0), self.sr);
        let mut frames = [Pair::ZERO; GRID];
        let frames = &mut frames[..l.len()];
        for (i, (to, (l, r))) in frames.iter_mut().zip(l.iter().zip(r.iter())).enumerate() {
            let x = Pair::new(guard(*l), guard(*r));
            let lift = lift.at(i);
            // One pole each: up by `lift` above the corner, and the exact opposite.
            let [a, b] = self.raise;
            let mut raise = a;
            let two = self.up.up(x * level.at(i)).map(|x| {
                let v = (x - raise) * pole;
                let low = raise + v;
                raise = low + v;
                soft2(x + (x - low) * lift, 1.0, 1.0)
            });
            let mut lower = b;
            let whole = 1.0 / (1.0 + lift * (1.0 - pole));
            let two = two.map(|y| {
                let x = (y + lower * (lift * (1.0 - pole))) * whole;
                let v = (x - lower) * pole;
                lower = lower + v * 2.0;
                x
            });
            self.raise = [raise, lower];
            self.line.push(self.down.down(two) * back.at(i));
            let mut y = self.line.read(late.at(i));

            let loud = x.0[0].abs().max(x.0[1].abs());
            self.heard += (loud - self.heard) * if loud > self.heard { rise } else { fall };
            let hiss = hiss.at(i);
            if hiss > 0.0 && self.heard > 1e-4 {
                // Between -60 and -80 dB the machine is stopped.
                let open = (self.heard * 1e3).min(1.0) * hiss;
                let v = Pair([self.random(), self.random()]) * open;
                self.under += (v - self.under) * dull;
                y += v - self.under;
            }
            *to = y;
        }
        in_row(&mut self.filters, &self.c, frames);
        for (y, (l, r)) in frames.iter().zip(l.iter_mut().zip(r.iter_mut())) {
            (*l, *r) = (out(y.0[0]), out(y.0[1]));
        }
        self.tail.feed(input.max(peak_of(l, r)), l.len());
    }
}
