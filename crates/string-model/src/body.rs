//! The wooden box: what a microphone in front of a double bass hears of the pull on its bridge,
//! what a pickup under the bridge hears, and hands on the wood.
//!
//! A bank of resonances. The low ones are where they were measured: the corpus near 45 Hz, the
//! air in the box near 62, the first top modes around 100 and 113, evenly spaced plate modes up
//! to 400, and the two humps of the bridge near 700 and 1150-1500 Hz (Askenfelt 1982). Above that
//! modes are so dense that only their number, decay and slope matter; those are laid out with
//! seeded irregularity.

use dsp_kit::smooth::coef;
use std::f64::consts::TAU;

const MODES: usize = 48;
/// Frames between two looks at whether it still rings.
const CHUNK: usize = 256;
/// Named modes; the rest is filled in.
const NAMED: usize = 20;
/// Seconds in which most of a change of the settings has come about.
const GLIDE: f64 = 0.03;

/// (Hz, Q, level). The first is no resonance but the whole top moving with the bridge: it fills the
/// gaps between the others, as the rest of the wood and the room do.
type Row = (f64, f64, f64);

/// A microphone about 40 cm in front of the bridge and f-hole. More of the lowest two than in an
/// anechoic room at some metres, where a bass radiates its lowest fundamentals 20 dB under the
/// second partial (Askenfelt again): near the box they are there, and on records too.
const UPRIGHT: [Row; NAMED] = [
    (135.0, 0.45, 0.40),
    (44.0, 5.0, 0.85),
    (62.0, 8.5, 1.05),
    (98.0, 12.0, 0.95),
    (113.0, 14.0, 0.75),
    (161.0, 16.0, 0.80),
    (212.0, 18.0, 0.70),
    (273.0, 19.0, 0.62),
    (348.0, 20.0, 0.60),
    (402.0, 20.0, 0.46),
    (461.0, 20.0, 0.42),
    (528.0, 19.0, 0.42),
    (604.0, 15.0, 0.44),
    (688.0, 10.0, 0.60),
    (790.0, 11.0, 0.42),
    (905.0, 13.0, 0.30),
    (1040.0, 11.0, 0.34),
    (1170.0, 9.0, 0.42),
    (1330.0, 10.0, 0.34),
    (1510.0, 10.0, 0.34),
];

/// A thin hollow body with f-holes, under a bass or an archtop.
const HOLLOW: [Row; NAMED] = [
    (210.0, 0.45, 0.40),
    (72.0, 6.0, 0.55),
    (104.0, 10.0, 1.00),
    (171.0, 13.0, 0.95),
    (198.0, 14.0, 0.70),
    (232.0, 15.0, 0.80),
    (291.0, 16.0, 0.62),
    (355.0, 17.0, 0.66),
    (438.0, 17.0, 0.55),
    (520.0, 16.0, 0.56),
    (610.0, 16.0, 0.50),
    (720.0, 15.0, 0.50),
    (860.0, 13.0, 0.48),
    (1010.0, 13.0, 0.44),
    (1190.0, 12.0, 0.42),
    (1400.0, 11.0, 0.42),
    (1640.0, 11.0, 0.40),
    (1900.0, 10.0, 0.38),
    (2210.0, 10.0, 0.36),
    (2580.0, 10.0, 0.34),
];

/// All 0..=1; 0.5 is the instrument as it is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BodySettings {
    /// From a small, tight box to a huge one.
    pub size: f64,
    /// How long it rings: dry plywood to old spruce.
    pub wood: f64,
    /// The breath out of the f-holes.
    pub air: f64,
    /// Of the microphone. At 0 it is right on the f-hole.
    pub distance: f64,
    /// How much a microphone that listens in one direction makes of the lows that close to the wood: none to
    /// as much as there is a hand away from it.
    pub near: f64,
}

impl Default for BodySettings {
    fn default() -> Self {
        Self { size: 0.5, wood: 0.5, air: 0.5, distance: 0.25, near: 0.0 }
    }
}

/// One number for each mode.
type Bank = [f32; MODES];

/// What the settings come to.
#[derive(Clone)]
struct Shape {
    // A mode is a damped rotation of (re, im). Any mixture of two of them only rings shorter.
    cos: Bank,
    sin: Bank,
    gain: Bank,
    left: Bank,
    right: Bank,
    /// Echoes from floor and wall: frames they are late, and how much of them is heard.
    taps: [f32; 3],
    bounce: f32,
    /// What a frame adds of the slow part.
    near: f32,
}

/// So near the box the front of a wave is round, and there the difference between two places grows as it gets
/// slower: 6 dB an octave from about here (Hz) down, until the microphone itself gives up.
const NEAR: f64 = 220.0;
const NEAR_ENDS: f64 = 75.0;

impl Shape {
    /// `longest`: frames an echo can be late.
    fn new(rows: &[Row; NAMED], s: &BodySettings, rate: f64, longest: usize) -> Self {
        let none = [0.0; MODES];
        let mut new = Self { cos: none, sin: none, gain: none, left: none, right: none, taps: [1.0; 3], bounce: 0.0, near: 0.0 };
        let mut seed = 0x51ed_2701u32;
        let mut random = || {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            f64::from(seed as i32) / 2_147_483_648.0
        };
        let scale = 2f64.powf((0.5 - s.size) * 0.55);
        let ring = 2f64.powf((s.wood - 0.5) * 1.8);
        let last = rows[NAMED - 1].0;
        let mut hz = last;
        for i in 0..MODES {
            let (r1, r2, r3) = (random(), random(), random());
            let (f, q, level) = if i < NAMED {
                rows[i]
            } else {
                hz *= 1.046 + 0.022 * r1;
                // Falls away above the bridge.
                (hz, 17.0 + 6.0 * r2, (0.30 + 0.10 * r3) * (last / hz).powf(1.5) * if i % 2 == 0 { -1.0 } else { 1.0 })
            };
            // The bridge is as big as it is; the box is not.
            let f = f * if f < 420.0 { scale } else { scale.sqrt() };
            let q = q * if i == 0 { 1.0 } else if i < 3 { ring.powf(0.4) } else { ring };
            let lowest = i == 1 || i == 2;
            let air = if lowest { 0.25 + 1.5 * s.air } else { 1.0 };
            // Farther away less of what only the nearness gives, and less of the top.
            let far = if lowest { 1.25 - 0.6 * s.distance } else { 1.0 - 0.35 * s.distance * (f / 2500.0).min(1.0) };
            let w = (TAU * f / rate).min(2.8);
            let fall = (-w / (2.0 * q)).exp();
            new.cos[i] = (fall * w.cos()) as f32;
            new.sin[i] = (fall * w.sin()) as f32;
            // Unity at the resonance; a longer ring is not to be a louder one, or only half.
            new.gain[i] = ((1.0 - fall) * 2.0 * if i == 0 { 1.0 } else { ring.sqrt() }) as f32;
            let level = level * air * far * if w > 2.7 { 0.0 } else { 1.0 };
            // The lows come from the whole box, the rest from here and there.
            let side = 0.55 * r2 * (f / 700.0).min(1.0) * (0.6 + 0.4 * s.distance);
            new.left[i] = (level * (1.0 + side)) as f32;
            new.right[i] = (level * (1.0 - side)) as f32;
        }
        // Whole frames: only on the way from one place to another it is between two.
        let ms = |t: f64| (t * 1e-3 * rate).floor().clamp(1.0, longest as f64) as f32;
        // Up from the floor, and from either side.
        new.taps = [ms(1.6 + 3.2 * s.distance), ms(4.3 + 7.1 * s.distance), ms(5.6 + 8.9 * s.distance)];
        new.bounce = (0.55 * s.distance) as f32;
        new.near = (s.near * TAU * NEAR / rate) as f32;
        new
    }

    /// Becomes `a` and `share` of `b`.
    #[inline(always)]
    fn mix(&mut self, a: &Shape, b: &Shape, share: f32) {
        let banks = [
            (&mut self.cos, &a.cos, &b.cos),
            (&mut self.sin, &a.sin, &b.sin),
            (&mut self.gain, &a.gain, &b.gain),
            (&mut self.left, &a.left, &b.left),
            (&mut self.right, &a.right, &b.right),
        ];
        for (now, a, b) in banks {
            for i in 0..MODES {
                now[i] = a[i] + b[i] * share;
            }
        }
        for i in 0..3 {
            self.taps[i] = a.taps[i] + b.taps[i] * share;
        }
        self.bounce = a.bounce + b.bounce * share;
        self.near = a.near + b.near * share;
    }
}

pub struct Body {
    rate: f64,
    rows: [Row; NAMED],
    settings: BodySettings,
    now: Shape,
    goal: Shape,
    /// How far it was from there when they changed, how much of that is left, and what a frame leaves
    /// of it.
    off: Shape,
    left: f32,
    keep: f32,
    re: Bank,
    im: Bank,
    knock: Bank,
    /// The blow of a hand: where it is in its half sine, its step, its force.
    blow: (f64, f64, f64),
    hand: f32,
    // Floor and wall, for a microphone that is not right on it.
    past: Box<[f32]>,
    at: usize,
    dull: [f32; 3],
    block: [f32; 2],
    block_follow: f32,
    slow: [f32; 2],
    slow_leak: f32,
    // Under the bridge.
    piezo: Piezo,
    quiet: usize,
}

/// The pickup under the bridge foot: the force itself, thin and quick, with the honk of the bridge.
struct Piezo {
    low: f64,
    low_follow: f64,
    honk: [[f64; 2]; 2],
    tune: [(f64, f64); 2],
    top: f64,
    top_follow: f64,
}

impl Body {
    /// The body of a double bass.
    pub fn upright(sample_rate: f64) -> Self {
        Self::new(UPRIGHT, sample_rate)
    }
    /// A light hollow body, for a hollow bass or guitar.
    pub fn hollow(sample_rate: f64) -> Self {
        Self::new(HOLLOW, sample_rate)
    }

    fn new(rows: [Row; NAMED], sample_rate: f64) -> Self {
        let rate = crate::clean(sample_rate, 8_000.0, 768_000.0, 48_000.0);
        let honk = |hz: f64, q: f64| ((std::f64::consts::PI * hz / rate).tan(), 1.0 / q);
        let settings = BodySettings::default();
        let past = ((0.02 * rate) as usize).next_power_of_two();
        let shape = Shape::new(&rows, &settings, rate, past - 2);
        Self {
            rate,
            rows,
            settings,
            now: shape.clone(),
            off: shape.clone(),
            goal: shape,
            left: 0.0,
            keep: 1.0 - coef(GLIDE, rate) as f32,
            re: [0.0; MODES],
            im: [0.0; MODES],
            knock: [0.0; MODES],
            blow: (1.0, 0.0, 0.0),
            hand: 0.0,
            past: vec![0.0; past].into_boxed_slice(),
            at: 0,
            dull: [0.0; 3],
            block: [0.0; 2],
            block_follow: coef(1.0 / (TAU * 18.0), rate) as f32,
            slow: [0.0; 2],
            slow_leak: 1.0 - coef(1.0 / (TAU * NEAR_ENDS), rate) as f32,
            piezo: Piezo {
                low: 0.0,
                low_follow: coef(1.0 / (TAU * 32.0), rate),
                honk: [[0.0; 2]; 2],
                tune: [honk(880.0, 1.6), honk(2150.0, 2.2)],
                top: 0.0,
                top_follow: coef(1.0 / (TAU * 6500.0), rate),
            },
            quiet: usize::MAX,
        }
    }

    /// Glides there within a tenth of a second while it rings. Cheap when nothing changed.
    pub fn set(&mut self, s: &BodySettings) {
        let c = |v: f64| crate::clean(v, 0.0, 1.0, 0.5);
        let s = BodySettings { size: c(s.size), wood: c(s.wood), air: c(s.air), distance: c(s.distance), near: c(s.near) };
        if s != self.settings {
            self.settings = s;
            self.goal = Shape::new(&self.rows, &s, self.rate, self.past.len() - 2);
            self.off.mix(&self.now, &self.goal, -1.0);
            self.left = 1.0;
            if self.is_idle() {
                self.arrive();
            }
        }
    }

    /// Ends a change of the settings at once.
    fn arrive(&mut self) {
        self.now.clone_from(&self.goal);
        self.left = 0.0;
    }

    /// A hand on the wood. `place` 0 is the middle of the top, a deep thump; 0.5 the shoulder; 1 the
    /// edge and the ribs, small and knocky. `hard`: 0 the palm, 1 knuckles.
    pub fn knock(&mut self, place: f64, strength: f64, hard: f64) {
        let c = |v: f64, otherwise: f64| crate::clean(v, 0.0, 1.0, otherwise);
        let (place, strength, hard) = (c(place, 0.0), c(strength, 0.5), c(hard, 0.3));
        for i in 0..MODES {
            // A mode is struck as much as it moves there: the lowest have one belly in the middle,
            // higher ones wander.
            let x = (i as f64 * 0.9).min(9.0);
            let belly = (place * (1.2 + x * 0.55) + 0.13 * x).cos();
            let edge = 1.0 / (1.0 + 3.0 * place * (1.0 - (i as f64 / 7.0).min(1.0)));
            self.knock[i] = (belly * edge * if i < 2 { 0.7 } else { 1.0 }) as f32;
        }
        let seconds = 0.0042 * 0.16f64.powf(hard);
        // Both of these grow with the speed of the hand: how hard, and how short.
        self.blow = (0.0, 1.0 / (seconds * (1.15 - 0.3 * strength) * self.rate), 60.0 * strength * (1.0 + 0.9 * hard));
        self.quiet = 0;
    }

    /// `bridge` is what [`crate::Rig::process`] gives. Replaces the microphones and the pickup: a
    /// firm note is at about a third of full scale in each. All as long as the shortest.
    pub fn process(&mut self, bridge: &[f32], left: &mut [f32], right: &mut [f32], piezo: &mut [f32]) {
        let n = bridge.len().min(left.len()).min(right.len()).min(piezo.len());
        for from in (0..n).step_by(CHUNK) {
            let part = from..(from + CHUNK).min(n);
            self.part(&bridge[part.clone()], &mut left[part.clone()], &mut right[part.clone()], &mut piezo[part]);
        }
    }

    fn part(&mut self, bridge: &[f32], left: &mut [f32], right: &mut [f32], piezo: &mut [f32]) {
        let n = bridge.len();
        let silent = bridge[..n].iter().all(|v| *v == 0.0);
        if self.is_idle() && silent {
            left[..n].fill(0.0);
            right[..n].fill(0.0);
            piezo[..n].fill(0.0);
            return;
        }
        let mask = self.past.len() - 1;
        let dull = coef(1.0 / (TAU * 2600.0), self.rate) as f32;
        let mut loudest = 0.0f32;
        for i in 0..n {
            if self.left > 0.0 {
                self.left = if self.left > 1e-6 { self.left * self.keep } else { 0.0 };
                self.now.mix(&self.goal, &self.off, self.left);
            }
            let x = if bridge[i].is_finite() { bridge[i].clamp(-1000.0, 1000.0) } else { 0.0 };
            let (mut l, mut r) = self.modes(x);
            // Without the slowest of it, which nothing plays anyway.
            for (v, b) in [&mut l, &mut r].into_iter().zip(&mut self.block) {
                *b += (*v - *b) * self.block_follow;
                *v -= *b;
            }
            self.at = (self.at + 1) & mask;
            self.past[self.at] = 0.5 * (l + r);
            for (v, slow) in [&mut l, &mut r].into_iter().zip(&mut self.slow) {
                *slow = *slow * self.slow_leak + *v;
                *v += *slow * self.now.near;
            }
            for (d, tap) in self.dull.iter_mut().zip(self.now.taps) {
                let whole = tap as usize;
                let back = |frames: usize| self.past[self.at.wrapping_sub(frames) & mask];
                let mut y = back(whole);
                if self.left > 0.0 {
                    y += (back(whole + 1) - y) * (tap - whole as f32);
                }
                *d += (y - *d) * dull;
            }
            left[i] = LEVEL * (l + self.now.bounce * (self.dull[0] + 0.75 * self.dull[1]));
            right[i] = LEVEL * (r + self.now.bounce * (self.dull[0] + 0.75 * self.dull[2]));
            piezo[i] = self.piezo.tick(f64::from(x) + 0.3 * f64::from(self.hand));
            loudest = loudest.max(left[i].abs()).max(right[i].abs()).max(piezo[i].abs());
        }
        // Not a number, or nothing left to hear: start clean.
        if !loudest.is_finite() {
            self.reset();
            [left, right, piezo].into_iter().for_each(|b| b[..n].fill(0.0));
        } else if loudest < 1e-6 && silent {
            self.quiet = self.quiet.saturating_add(n);
            if self.is_idle() {
                self.reset();
            }
        } else {
            self.quiet = 0;
        }
    }

    #[inline(always)]
    fn modes(&mut self, x: f32) -> (f32, f32) {
        self.hand = 0.0;
        if self.blow.0 < 1.0 {
            self.hand = (self.blow.2 * (std::f64::consts::PI * self.blow.0).sin()) as f32;
            self.blow.0 += self.blow.1;
        }
        let (hand, s) = (self.hand, &self.now);
        let (mut l, mut r) = ([0.0f32; 8], [0.0f32; 8]);
        for c in 0..MODES / 8 {
            for j in 0..8 {
                let i = c * 8 + j;
                let (a, b) = (self.re[i], self.im[i]);
                let re = a * s.cos[i] - b * s.sin[i] + s.gain[i] * (x + hand * self.knock[i]);
                self.im[i] = a * s.sin[i] + b * s.cos[i];
                self.re[i] = re;
                l[j] += re * s.left[i];
                r[j] += re * s.right[i];
            }
        }
        (l.iter().sum(), r.iter().sum())
    }

    /// It has rung out.
    pub fn is_idle(&self) -> bool {
        self.quiet as f64 > 0.2 * self.rate
    }

    pub fn reset(&mut self) {
        self.arrive();
        self.re = [0.0; MODES];
        self.im = [0.0; MODES];
        self.blow.0 = 1.0;
        self.hand = 0.0;
        self.past.fill(0.0);
        self.dull = [0.0; 3];
        self.block = [0.0; 2];
        self.slow = [0.0; 2];
        self.piezo.low = 0.0;
        self.piezo.honk = [[0.0; 2]; 2];
        self.piezo.top = 0.0;
        self.quiet = usize::MAX;
    }
}

/// From newtons at the bridge to a firm note at about a third of full scale.
const LEVEL: f32 = 0.036;

impl Piezo {
    #[inline(always)]
    fn tick(&mut self, x: f64) -> f32 {
        self.low += (x - self.low) * self.low_follow;
        let x = x - self.low;
        let mut y = x * 0.75;
        for (s, (g, k)) in self.honk.iter_mut().zip(self.tune) {
            let a = 1.0 / (1.0 + g * (g + k));
            let band = a * (s[0] + g * (x - s[1]));
            let low = s[1] + g * band;
            *s = [2.0 * band - s[0], 2.0 * low - s[1]];
            y += band * k * 0.9;
        }
        self.top += (y - self.top) * self.top_follow;
        (self.top * 0.03) as f32
    }
}
