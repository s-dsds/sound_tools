//! A shaker: a closed tube, a hand that moves it, and grains that fly from one end to the other.
//!
//! A note is not a sound but a motion. The hand turns round at the moment of the note, the grains hit the end wall,
//! and what is heard is each of them: hundreds of small collisions whose number and force follow the energy the hand
//! gave them, and which stop when the grains lie still. Later the hand catches the tube before it turns again: a second,
//! smaller rattle at the other end, sooner when the strokes come faster.

use crate::bank::{Group, Lanes, Sound, FRAMES, LANES};
use crate::rng::Rng;
use crate::skin::Blow;
use std::f32::consts::PI;

/// Seconds in which the grains lose their energy, and what lying on each other takes of it per second.
const FALL: f32 = 0.028;
const REST: f32 = 0.8;
/// Collisions per second at full energy.
const RATE: f32 = 9000.0;
/// Seconds of the push at the turn (hard, soft) and of the catch, and its force against the turn.
const TURN: (f32, f32) = (0.016, 0.026);
const CATCH: f32 = 0.022;
const CAUGHT: f32 = 0.42;
/// Force of the way between the two, on which the grains only slide.
const GLIDE: f32 = 0.30;
/// How much softer the way back is, and how much lower the other end sounds.
const BACK: f32 = 0.86;
const LOWER: f64 = 0.91;
/// Notes of the tube and of the air in it: Hz, how narrow, how loud.
const TUBE: [(f64, f64, f32); 3] = [(3200.0, 2.5, 0.17), (5600.0, 3.0, 0.50), (8500.0, 2.2, 1.0)];
const LOUD: f32 = 0.085;

/// The hand pushes or pulls: seconds until it does, since, how long, and how hard.
#[derive(Clone, Copy, Debug, Default)]
struct Push {
    wait: f32,
    at: f32,
    long: f32,
    force: f32,
    /// Towards which end the grains fly.
    back: bool,
}

/// What a shaker is set to: semitones, and 0 (few heavy grains) to 1 (many fine ones).
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Setting {
    pub tune: f32,
    pub fill: f32,
}

pub struct Shaker {
    rate: f64,
    setting: Option<Setting>,
    tube: Group,
    pushes: [Option<Push>; 8],
    energy: f32,
    /// Collisions that have come due, and at how many the next one happens.
    due: f32,
    next: f32,
    rng: Rng,
    /// The blow of the grains on either end, fading.
    knock: [f32; 2],
    fade: f32,
    back: bool,
    /// Seconds since the last turn.
    since: f32,
    /// Collisions so far.
    count: u32,
}

impl Shaker {
    pub fn new(rate: f64) -> Self {
        Self {
            rate,
            setting: None,
            tube: Group::SILENT,
            pushes: [None; 8],
            energy: 0.0,
            due: 0.0,
            next: 0.5,
            rng: Rng::new(0),
            knock: [0.0; 2],
            fade: 0.0,
            back: false,
            since: 1.0,
            count: 0,
        }
    }

    pub fn rest(&mut self) {
        *self = Self::new(self.rate);
    }

    /// The hand turns round, with the grains flying to the front or `back`.
    pub fn turn(&mut self, to: Setting, back: bool, blow: &Blow) {
        if self.setting != Some(to) {
            self.setting = Some(to);
            let pitch = (f64::from(to.tune) / 12.0).exp2();
            for l in 0..6 {
                let (hz, q, _) = TUBE[l % 3];
                let hz = hz * pitch * if l < 3 { 1.0 } else { LOWER };
                self.tube.tune(l, hz, 6.91 * q / (std::f64::consts::PI * hz), self.rate);
            }
        }
        self.rng = Rng::new(blow.seed);
        let v = blow.velocity.clamp(0.02, 1.0);
        let vary = blow.vary;
        let force = (0.42 + 0.58 * v) * if back { BACK } else { 1.0 } * (1.0 + 0.06 * vary * self.rng.both());
        let long = (TURN.1 + (TURN.0 - TURN.1) * v) * if back { 1.15 } else { 1.0 };
        // Whoever turns sooner catches sooner. What the last stroke had still to do is overtaken by this one.
        let away = (0.56 * self.since).clamp(0.045, 0.085) * (1.0 + 0.12 * vary * self.rng.both());
        for push in &mut self.pushes {
            if push.is_some_and(|p| p.wait > 0.0) {
                *push = None;
            }
        }
        let caught = CAUGHT * force * (1.0 + 0.25 * vary * self.rng.both());
        self.put(Push { wait: 0.0, at: 0.0, long, force, back });
        self.put(Push { wait: 0.5 * long, at: 0.0, long: away, force: GLIDE * force, back });
        self.put(Push { wait: away, at: 0.0, long: CATCH, force: caught, back: !back });
        // The harder grains meet a wall the shorter they touch it.
        self.fade = (-1.0 / ((0.055e-3 - 0.043e-3 * v) * self.rate as f32)).exp();
        self.since = 0.0;
        self.tube.wake();
    }

    fn put(&mut self, push: Push) {
        if let Some(free) = self.pushes.iter_mut().find(|p| p.is_none()) {
            *free = Some(push);
        }
    }

    /// Once every [`FRAMES`] frames.
    pub fn control(&mut self) {
        self.since = (self.since + FRAMES as f32 / self.rate as f32).min(10.0);
        let coming = self.pushes.iter().any(Option::is_some) || self.energy > 0.0;
        for k in self.knock.iter_mut().filter(|k| k.abs() < 1e-12) {
            *k = 0.0;
        }
        self.tube.look(coming);
    }

    pub fn awake(&self) -> usize {
        usize::from(self.tube.awake())
    }

    /// Collisions since the start.
    pub fn collisions(&self) -> u32 {
        self.count
    }

    pub fn run(&mut self, n: usize, out: &mut Sound) {
        if !self.tube.awake() {
            return;
        }
        let dt = 1.0 / self.rate as f32;
        let fill = self.setting.map_or(0.5, |s| s.fill);
        // Fine grains: more of them, each softer.
        let many = 0.4 * 6.0f32.powf(fill);
        let each = LOUD / many.sqrt();
        let mut drive = [[0.0; LANES]; FRAMES];
        for drive in &mut drive[..n] {
            let mut pull = 0.0;
            for slot in &mut self.pushes {
                let Some(push) = slot else { continue };
                if push.wait > 0.0 {
                    push.wait -= dt;
                    continue;
                }
                push.at += dt;
                if push.at >= push.long {
                    *slot = None;
                    continue;
                }
                let now = push.force * (PI * push.at / push.long).sin();
                pull += now * now / push.long;
                self.back = push.back;
            }
            self.energy = (self.energy + dt * (2.6 * pull - self.energy / FALL - REST)).max(0.0);
            self.due += dt * RATE * many * self.energy;
            while self.due >= self.next {
                self.next += -(1.0 - self.rng.unit()).max(1e-6).ln();
                self.count = self.count.wrapping_add(1);
                let size = 0.35 + 1.3 * self.rng.unit() * self.rng.unit();
                let force = self.energy.sqrt() * each * size * if self.rng.draw() & 1 == 0 { 1.0 } else { -1.0 };
                // Most fly on to the end, some fall back.
                let end = usize::from(self.back != (self.rng.unit() < 0.10));
                self.knock[end] += force;
            }
            if self.due > 1000.0 {
                (self.due, self.next) = (self.due - 1000.0, self.next - 1000.0);
            }
            *drive = Self::shares(self.knock.map(|k| k * (1.0 - self.fade)));
            self.knock.iter_mut().for_each(|k| *k *= self.fade);
        }
        self.tube.run(n, Some(&drive), out);
    }

    fn shares(knock: [f32; 2]) -> Lanes {
        let mut out = [0.0; LANES];
        for l in 0..6 {
            out[l] = TUBE[l % 3].2 * knock[l / 3] * if l % 3 == 1 { -1.0 } else { 1.0 };
        }
        out
    }
}
