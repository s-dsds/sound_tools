//! Magnetic pickups: coils that hear how fast the string moves over them, and the electrics that
//! follow.

use crate::fade::Fade;
use crate::half::Down;
use crate::pair::Pair;
use crate::waves::{Waves, WATCHED};

/// From metres per sample, corrected for the string, to a firm note at about a third of full scale.
const LEVEL: f64 = 1.1;
/// Samples after which a jump of the string is forgotten: many times as long as it takes to fade.
const ASIDE: u32 = 2000;

/// A coil: where it is, how much of the string it covers.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Coil {
    /// Metres from the bridge to its middle.
    pub place: f64,
    /// Metres of string it hears, magnet's reach included.
    pub width: f64,
    /// 1, or less for the quieter of two; negative when wired the wrong way round. 0: no coil.
    pub gain: f64,
}

impl Coil {
    pub const NONE: Coil = Coil { place: 0.1, width: 0.02, gain: 0.0 };
    pub const fn at(place: f64) -> Self {
        Self { place, width: 0.022, gain: 1.0 }
    }
}

/// A pickup, or two, with its cable and tone knob.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PickupSettings {
    pub coils: [Coil; 2],
    /// 0 far from the strings, 1 as close as it goes: louder, and it bites.
    pub height: f64,
    /// Resonance of coil and cable (Hz) and how sharp it is.
    pub resonance: f64,
    pub peak: f64,
    /// The tone knob: 1 open, 0 closed.
    pub tone: f64,
}

impl Default for PickupSettings {
    fn default() -> Self {
        Self { coils: [Coil::at(0.13), Coil::NONE], height: 0.4, resonance: 4200.0, peak: 1.8, tone: 1.0 }
    }
}

impl PickupSettings {
    pub(crate) fn clean(&self) -> Self {
        let c = crate::clean;
        let coil = |k: &Coil| Coil {
            place: c(k.place, 0.005, 2.0, 0.1),
            width: c(k.width, 0.002, 0.2, 0.02),
            gain: c(k.gain, -2.0, 2.0, 0.0),
        };
        Self {
            coils: [coil(&self.coils[0]), coil(&self.coils[1])],
            height: c(self.height, 0.0, 1.0, 0.4),
            resonance: c(self.resonance, 500.0, 15_000.0, 4000.0),
            peak: c(self.peak, 0.3, 6.0, 1.5),
            tone: c(self.tone, 0.0, 1.0, 1.0),
        }
    }
    /// Metres from the pole piece to the string at rest.
    fn gap(&self) -> f64 {
        0.0075 * (0.0022f64 / 0.0075).powf(self.height)
    }
}

/// A string as one pickup sees it. The speed of a stretch of string is what enters the stretch
/// less what leaves it, so any width costs the same.
#[derive(Clone, Copy, Debug)]
struct Window {
    middle: usize,
    /// Two stretches, one within the other: softer edges than one.
    half: [usize; 2],
    gain: [f64; 2],
}

#[derive(Clone, Debug)]
pub(crate) struct Sense {
    settings: PickupSettings,
    windows: [Window; 2],
    count: usize,
    /// One over the distance that counts, and how much sideways motion is heard.
    near: f64,
    lean: Pair,
    /// How much iron moves in the field, and that a firm pluck is as loud on every string.
    iron: f64,
    /// The most that is heard of a string, and half of one over it.
    most: f64,
    half_most: f64,
    /// Where the string is, smoothed.
    at: [Pair; 2],
    /// What was heard last, and what is still to be heard of a note that was cut.
    last: f64,
    gone: Fade<1>,
    /// Samples for which it still counts that it was moved, and how far from there it seems to be, in two
    /// stages.
    moved: u32,
    aside: [[Pair; 2]; 2],
    ebb: f64,
}

impl Sense {
    pub fn off(rate: f64) -> Self {
        let w = Window { middle: 1, half: [1, 1], gain: [0.0; 2] };
        Self {
            settings: PickupSettings { coils: [Coil::NONE; 2], ..Default::default() },
            windows: [w; 2],
            count: 0,
            near: 200.0,
            lean: Pair::ZERO,
            iron: 1.0,
            most: 2.0 / (LEVEL * rate),
            half_most: 0.25 * LEVEL * rate,
            at: [Pair::ZERO; 2],
            last: 0.0,
            gone: Fade::new(rate),
            moved: 0,
            aside: [[Pair::ZERO; 2]; 2],
            ebb: (-1.0 / (0.001 * rate)).exp(),
        }
    }

    pub fn set(&mut self, s: &PickupSettings) {
        self.settings = *s;
        // The field reaches into the coil: it does not end at the pole piece.
        self.near = 1.0 / (s.gap() + 0.005);
        // Pole pieces hear up and down; a real string never swings exactly across them.
        self.lean = Pair([0.93, 0.36]);
    }

    /// `resistance` of the string (kg/s) and the pull of its strongest pluck (N): together the
    /// speed it can reach.
    pub fn set_iron(&mut self, resistance: f64, pull: f64) {
        self.iron = 2.0 * resistance / pull.max(0.1);
    }

    /// Finds the cells. A coil beyond the stop hears nothing of the string.
    pub fn place(&mut self, waves: &mut Waves, cells: f64, free: usize) {
        self.count = 0;
        let mut watched = [(1, 0); WATCHED];
        for c in self.settings.coils {
            let middle = (c.place * cells).round() as usize;
            if c.gain == 0.0 || middle + 2 > free {
                continue;
            }
            let half = |k: f64| ((c.width * k * cells).round() as usize).clamp(1, (middle.max(2) - 1).min(free - middle).max(1));
            let half = [half(0.5), half(0.31)];
            let gain = [0.55 * c.gain / (2 * half[0]) as f64, 0.45 * c.gain / (2 * half[1]) as f64];
            let middle = middle.max(2);
            self.windows[self.count] = Window { middle, half, gain };
            for i in 0..2 {
                watched[2 * self.count + i] = (middle - half[i], middle + half[i]);
            }
            self.count += 1;
        }
        waves.watch(watched);
    }

    pub fn clear(&mut self) {
        self.at = [Pair::ZERO; 2];
        self.last = 0.0;
        self.moved = 0;
        self.aside = [[Pair::ZERO; 2]; 2];
        self.gone.clear();
    }

    /// The string was made to swing less, by this factor: that is heard over a few milliseconds.
    pub fn scale(&mut self, by: f64) {
        self.gone.take([self.last * (1.0 - by)], 1.0 - by);
    }

    /// The string is about to be put somewhere else in one sample, which nobody is to hear: it comes nearer
    /// to the magnet or goes further from it little by little.
    pub fn moves(&mut self) {
        self.moved = ASIDE;
    }

    /// What was heard of it in the last sample.
    pub fn heard(&self) -> f64 {
        self.last + self.gone.now()[0]
    }

    #[inline(always)]
    pub fn tick(&mut self, w: &mut Waves) -> f64 {
        // Both coils over one denominator: a division costs more than all the rest of this.
        let (mut top, mut bottom) = (0.0, 1.0);
        for (n, (c, at)) in self.windows[..self.count].iter().zip(&mut self.at).enumerate() {
            let mut v = Pair::ZERO;
            for i in 0..2 {
                let (a, b) = (c.middle - c.half[i], c.middle + c.half[i]);
                let pushed = std::mem::take(&mut w.pushed[2 * n + i]);
                v += (w.out(a) - w.out(b) + w.inc(b) - w.inc(a) + pushed) * c.gain[i];
            }
            // The field falls off with distance: near the magnet the same motion makes more.
            let mut shape = w.shape(c.middle);
            if self.moved > 0 {
                let a = &mut self.aside[n];
                if self.moved == ASIDE {
                    *a = [*at - shape; 2];
                }
                a[0] = a[0] * self.ebb;
                a[1] = a[0] + (a[1] - a[0]) * self.ebb;
                shape += a[1];
            }
            *at += (shape - *at) * 0.3;
            let y = 1.0 + (at.0[0] * self.near).clamp(-0.4, 3.0);
            let x = at.0[1] * self.near * 0.5;
            let far = y * y + x * x;
            top = top * far + v.dot(self.lean) * bottom;
            bottom *= far;
        }
        // There is only so much field to cut: a string slapped onto the magnet does not get louder
        // without end. x / (1 + (x / 2m)^2), m at most.
        let most = 2.0 * self.most * bottom;
        let top = (top * self.iron).clamp(-most, most);
        let mut sum = top * bottom / (bottom * bottom + (top * self.half_most).powi(2));
        self.moved = self.moved.saturating_sub(1);
        self.last = sum;
        self.gone.hear([sum]);
        if self.gone.on {
            sum += self.gone.next()[0];
        }
        sum
    }
}

/// Coil, cable and tone knob: a resonant low-pass on the sum of all strings.
pub(crate) struct Electrics {
    rate: f64,
    g: f64,
    k: f64,
    want: (f64, f64),
    level: f64,
    s: [f64; 2],
    block: f64,
    thin: f64,
    pub down: Down,
}

impl Electrics {
    pub fn new(rate: f64) -> Self {
        let mut e = Self {
            rate,
            g: 0.1,
            k: 1.0,
            want: (0.1, 1.0),
            level: 1.0,
            s: [0.0; 2],
            block: 0.0,
            thin: 1.0 - (-std::f64::consts::TAU * 12.0 / rate).exp(),
            down: Down::new(),
        };
        e.set(&PickupSettings::default());
        (e.g, e.k) = e.want;
        e
    }

    pub fn set(&mut self, s: &PickupSettings) {
        // Closing the tone knob first takes the peak away, then the highs, and at the very end
        // makes a low bump of its own.
        let t = s.tone;
        let hz = 380.0 * (s.resonance / 380.0).powf(t.powf(0.7));
        let q = if t < 0.12 { 0.75 + 0.5 * (1.0 - t / 0.12) } else { 0.75 + (s.peak - 0.75) * ((t - 0.12) / 0.88).powi(3) };
        self.want = ((std::f64::consts::PI * hz.min(0.4 * self.rate) / self.rate).tan(), 1.0 / q);
        // From metres per sample to a firm note at about a third of full scale; closer is louder,
        // but not by all that the magnet would give.
        self.level = LEVEL * self.rate * (0.0040 / s.gap()).powf(0.7);
    }

    /// Between blocks: glides to what is set.
    pub fn glide(&mut self) {
        self.g += (self.want.0 - self.g) * 0.2;
        self.k += (self.want.1 - self.k) * 0.2;
    }

    #[inline(always)]
    pub fn tick(&mut self, x: f64) -> f64 {
        let x = x * self.level;
        let a = 1.0 / (1.0 + self.g * (self.g + self.k));
        let band = a * (self.s[0] + self.g * (x - self.s[1]));
        let low = self.s[1] + self.g * band;
        self.s = [2.0 * band - self.s[0], 2.0 * low - self.s[1]];
        self.block += (low - self.block) * self.thin;
        low - self.block
    }

    pub fn quiet(&self) -> bool {
        self.s.iter().chain([&self.block]).all(|v| v.abs() < 1e-7)
    }
    /// Is as it is set, at once.
    pub fn jump(&mut self) {
        (self.g, self.k) = self.want;
    }
    pub fn clear(&mut self) {
        self.s = [0.0; 2];
        self.block = 0.0;
        self.jump();
        self.down.clear();
    }
}
