//! Things that sweep: a twelve-stage phaser, a flanger, and a barber pole that rises for ever.

use crate::filter::AllpassChain;
use crate::line::Line;
use crate::tools::{clamp, guard, out, peak_of, pieces, soft2, unit, warp, Geo, Lin, Pair, Tail};
use crate::{PhaserKind, PhaserSettings};
use std::array::from_fn;
use std::f64::consts::{PI, TAU};

/// Frames between new positions of the sweep, counted by the unit itself.
const GRID: usize = 16;
/// Octaves the phaser and flanger swing to each side at full depth.
const SWING: f64 = 2.2;
/// How far the right side runs ahead, in cycles: wide without falling apart.
const APART: f64 = 0.17;
/// How the four groups of stages sit around the centre: -1.05, -0.35, 0.35 and 1.05 octaves.
const STAGGER: [f64; 4] = [0.483, 0.785, 1.275, 2.071];
/// Longest flanger delay in seconds.
const LONGEST: f64 = 0.026;
/// The barber pole: notches with resonant peaks between them, evenly spaced over up to
/// `POLE_OCTAVES`.
const STRIPES: usize = 8;
const POLE_OCTAVES: f64 = 8.0;

/// One stripe of the barber pole: a two-pole band-pass, taken away or added.
#[derive(Clone, Copy)]
struct Stripe {
    s: [Pair; 2],
    g: [Geo; 2],
    amount: [Lin; 2],
    /// Position (0..1 from bottom to top), tuning and amount where the last grid step ended.
    last: [(f64, f64, f64); 2],
}

const STILL: Stripe =
    Stripe { s: [Pair::ZERO; 2], g: [Geo::STILL; 2], amount: [Lin::STILL; 2], last: [(f64::NAN, 1.0, 0.0); 2] };

/// How long a kind takes to fade out, and the next one to fade in, in seconds.
const KIND_FADE: f64 = 0.004;

/// Phaser, flanger, barber pole.
pub struct Phaser {
    sr: f64,
    target: PhaserSettings,
    playing: PhaserKind,
    /// 1, except around a change of kind: down to 0 with the old one, up again with the new.
    present: f64,
    /// Mix at the end of the last block.
    now: Option<f64>,
    chain: AllpassChain<12>,
    line: Line,
    stripes: [Stripe; STRIPES],
    /// Of the sweep, in cycles.
    phase: f64,
    /// How far the barber pole has turned; 1 takes a notch from the bottom to the top.
    climbed: f64,
    /// Sweep positions in Hz (left, right) and feedback, gliding along the grid.
    hz: [Geo; 2],
    /// `hz` as filter tunings.
    g: [Geo; 2],
    feedback: Lin,
    last: Option<([f64; 2], f64)>,
    left: usize,
    tail: Tail,
}

impl Phaser {
    pub fn new(sample_rate: f64) -> Self {
        let sr = sample_rate.max(8000.0);
        Self {
            sr,
            target: PhaserSettings::default(),
            playing: PhaserKind::Phaser,
            present: 1.0,
            now: None,
            chain: AllpassChain::new(sr),
            line: Line::new((LONGEST * sr) as usize + 4),
            stripes: [STILL; STRIPES],
            phase: 0.0,
            climbed: 0.0,
            hz: [Geo::STILL; 2],
            g: [Geo::STILL; 2],
            feedback: Lin::STILL,
            last: None,
            left: 0,
            tail: Tail::new(),
        }
    }

    pub fn set(&mut self, settings: &PhaserSettings) {
        self.target = *settings;
    }

    /// Moves everything on by one grid step.
    fn steer(&mut self) {
        let s = &self.target;
        let depth = unit(s.depth);
        let center = clamp(s.center, 40.0, 12_000.0);
        let rate = clamp(s.rate, 0.02, 20.0) * GRID as f64 / self.sr;
        self.phase = (self.phase + rate).fract();
        let to: [f64; 2] = from_fn(|side| {
            let swing = (TAU * (self.phase + APART * side as f64)).sin();
            (center * (SWING * depth * swing).exp2()).clamp(20.0, 0.4 * self.sr)
        });
        let feedback = clamp(s.feedback, -1.0, 1.0);
        let feedback = 0.96 * feedback.signum() * (1.0 - (1.0 - feedback.abs()).powf(1.6));
        let was = self.last.replace((to, feedback)).unwrap_or((to, feedback));
        self.hz = from_fn(|i| Geo::new(was.0[i], to[i], GRID));
        self.g = from_fn(|i| Geo::new(warp(was.0[i], self.sr), warp(to[i], self.sr), GRID));
        self.feedback = Lin::new(was.1, feedback, GRID);
        if self.playing == PhaserKind::BarberPole {
            // One cycle of the rate takes every notch to where the next one was.
            self.climbed = (self.climbed + rate * 2.0 / STRIPES as f64).fract();
            self.climb(center, depth);
        }
    }

    /// The barber pole's part of [`Phaser::steer`]. Stripes fade in at the bottom and out at the top.
    fn climb(&mut self, center: f64, depth: f64) {
        let peaks = unit(self.target.feedback.abs());
        for (i, stripe) in self.stripes.iter_mut().enumerate() {
            for side in 0..2 {
                let at = (self.climbed + (i as f64 + APART * side as f64) / STRIPES as f64).fract();
                let g = warp(center * ((at - 0.5) * POLE_OCTAVES * depth).exp2(), self.sr);
                let window = (PI * at).sin();
                let window = 1.0 - (1.0 - window * window) * (1.0 - window * window);
                let amount = window * if i % 2 == 0 { -1.0 } else { 3.0 * peaks };
                let (was_at, was_g, was_amount) = stripe.last[side];
                let jumped = was_at.is_nan() || (at - was_at).abs() > 0.5;
                stripe.g[side] = Geo::new(if jumped { g } else { was_g }, g, GRID);
                stripe.amount[side] = Lin::new(if was_at.is_nan() { amount } else { was_amount }, amount, GRID);
                stripe.last[side] = (at, g, amount);
            }
        }
    }

    pub fn process(&mut self, l: &mut [f32], r: &mut [f32]) {
        pieces(l, r, |l, r| self.block(l, r));
    }

    fn block(&mut self, l: &mut [f32], r: &mut [f32]) {
        let n = l.len();
        let input = peak_of(l, r);
        if self.now.is_none() {
            self.playing = self.target.kind;
            self.present = 1.0;
        }
        let kind = self.playing;
        let to = unit(self.target.mix);
        // Another kind: this one fades out first, then the new one in.
        let step = n as f64 / (KIND_FADE * self.sr);
        let goal = if kind == self.target.kind { (self.present + step).min(1.0) } else { (self.present - step).max(0.0) };
        let mut present = Lin::new(self.present, goal, n);
        self.present = goal;
        let mut mix = Lin::new(self.now.replace(to).unwrap_or(to), to, n);
        for (l, r) in l.iter_mut().zip(r.iter_mut()) {
            if self.left == 0 {
                self.left = GRID;
                self.steer();
            }
            self.left -= 1;
            let x = Pair::new(guard(*l), guard(*r));
            let x_present = present.next();
            let share = x_present * x_present * (3.0 - 2.0 * x_present);
            let feedback = self.feedback.next();
            if kind != PhaserKind::Flanger {
                // Keeps the flanger's past filled, so that switching to it does not start one
                // delay late with a jump.
                self.line.push(x);
            }
            let mix = mix.next() * share;
            let y = match kind {
                PhaserKind::Phaser => {
                    let g = Pair([self.g[0].next(), self.g[1].next()]);
                    let (_, wet) = self.chain.tick(x, &STAGGER.map(|s| g * s), feedback);
                    x + (wet - x) * mix
                }
                PhaserKind::Flanger => {
                    let d = self.hz.each_mut().map(|hz| (self.sr / hz.next()).min(LONGEST * self.sr));
                    let wet = self.line.read_apart(d[0], d[1]);
                    self.line.push(soft2(x + wet * (feedback * share), 2.0, 0.5));
                    x + (wet - x) * mix
                }
                PhaserKind::BarberPole => {
                    let k = 0.8 - 0.55 * feedback.abs();
                    let mut y = x;
                    for s in &mut self.stripes {
                        let g = Pair([s.g[0].next(), s.g[1].next()]);
                        let amount = Pair([s.amount[0].next(), s.amount[1].next()]);
                        let band = (s.s[0] + (y - s.s[1]) * g) / (g * (g + k) + 1.0);
                        let low = s.s[1] + band * g;
                        s.s[0] = band * 2.0 - s.s[0];
                        s.s[1] = low * 2.0 - s.s[1];
                        y += band * k * amount;
                    }
                    // Half way the notches are already deep: with one sweep there is no second
                    // copy for them to appear between.
                    let share = 1.0 - (1.0 - mix) * (1.0 - mix) * (1.0 - mix);
                    x + (y - x) * share
                }
            };
            *l = out(y.0[0]);
            *r = out(y.0[1]);
        }
        self.chain.flush();
        self.stripes.iter_mut().flat_map(|s| &mut s.s).for_each(Pair::flush);
        self.tail.feed(input.max(peak_of(l, r)), n);
        if kind != self.target.kind && goal == 0.0 {
            self.silence();
            self.playing = self.target.kind;
        }
    }

    fn silence(&mut self) {
        self.chain.reset();
        self.stripes = [STILL; STRIPES];
        self.left = 0;
    }

    pub fn reset(&mut self) {
        self.silence();
        self.line.clear();
        self.now = None;
        self.last = None;
        self.phase = 0.0;
        self.climbed = 0.0;
        self.tail = Tail::new();
    }

    pub fn idle(&self) -> bool {
        self.tail.over((0.05 * self.sr) as usize)
    }
}
