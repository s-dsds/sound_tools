//! The struck-string keyboard: a rubber tip under each key hits the string, presses it on an anvil and
//! holds it there. The sounding length runs from the anvil to the bridge; the rest of the string is
//! wrapped in yarn. When the key comes up the tip lets go, the whole string sounds for a moment, longer
//! and so lower than before, and the yarn puts it out: the sound this instrument is played for.
//!
//! The string is two digital waveguides (one per side of the tip, each folded into one delay line)
//! joined where the tip is: Gabrielli, Välimäki, Penttinen, Squartini and Bilbao, EURASIP
//! JASP 2013:103, take the same view of the string with a formula for the excitation. Here it follows from the motion. The tip carries the end
//! of the string a distance h in a time that shortens with the blow, so a pulse of velocity with the
//! area h runs up and down the string. A harder key makes it shorter, not larger: more highs, hardly
//! more lows. That is why this keyboard answers with tone and not with loudness.
//!
//! On release the string is a triangle bent by h that is let go at its corner: each side then moves at a
//! constant speed until the corner's news come back, which is what both lines are filled with.
//!
//! Lengths, places of the pickups and ringing times are estimates of ours from pictures and
//! recordings' descriptions; the literature agrees on their order.

use crate::keybed::{along, Noise};
use std::f64::consts::{PI, TAU};

/// How far the tip pushes the string at a firm blow, mm.
const THROW: f64 = 1.0;
/// Seconds the rubber clings to the string of a key that comes up.
const CLING: f64 = 0.0016;
/// Allpasses that make the string stiff.
const STIFF: usize = 4;

/// Sounding length, mm.
pub fn length(hz: f64) -> f64 {
    800.0 * (hz / 43.65).powf(-0.42).clamp(0.12, 1.4)
}

/// Where the pickups are, from the bridge, as parts of the length: lower, upper. The bars run straight
/// under and over strings of very different length.
pub fn pickups(hz: f64) -> [f64; 2] {
    let l = length(hz);
    [(40.0 + 0.125 * l) / l, (12.0 + 0.028 * l) / l]
}

/// Length wrapped in yarn, against the sounding one.
fn wrapped(hz: f64) -> f64 {
    (0.16 * (hz / 43.65).powf(0.4)).clamp(0.12, 0.8)
}

/// A line that waves run along. Reads up to its length back, fractions included.
struct Line {
    buf: Vec<f32>,
    mask: usize,
    at: usize,
}

impl Line {
    fn new(len: usize) -> Self {
        let len = len.next_power_of_two();
        Self { buf: vec![0.0; len], mask: len - 1, at: 0 }
    }
    #[inline(always)]
    fn push(&mut self, x: f32) {
        self.at = (self.at + 1) & self.mask;
        self.buf[self.at] = x;
    }
    /// What was pushed `n` pushes ago; 1 is the latest.
    #[inline(always)]
    fn back(&self, n: usize) -> f32 {
        self.buf[(self.at + 1).wrapping_sub(n) & self.mask]
    }
    #[inline(always)]
    fn linear(&self, d: f32) -> f32 {
        let n = d as usize;
        let f = d - n as f32;
        let a = self.back(n);
        a + (self.back(n + 1) - a) * f
    }
    /// Third-order Lagrange, `d` at least 2.
    #[inline(always)]
    fn cubic(&self, d: f32) -> f32 {
        let n = d as usize;
        let f = d - n as f32;
        let (a, b, c, e) = (self.back(n - 1), self.back(n), self.back(n + 1), self.back(n + 2));
        let (p, m, q) = (f + 1.0, f - 1.0, f - 2.0);
        -a * f * m * q / 6.0 + b * p * m * q * 0.5 - c * p * f * q * 0.5 + e * p * f * m / 6.0
    }
}

/// What the string is set to: worked out only when something moves.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Setting {
    hz: f64,
    ring: f64,
    release: f64,
    mute: f64,
}

pub struct Strung {
    rate: f64,
    /// Hz of the key.
    hz: f64,
    set: Setting,
    long: Line,
    yarn: Line,
    /// Delays of the two lines and of the pickups on the sounding one, there and back.
    delay: f32,
    /// The first, gliding.
    delay_now: f32,
    yarn_delay: f32,
    taps: [[f32; 2]; 2],
    /// Loss per round trip and its low-pass.
    keep: f32,
    dull: f32,
    dulled: f32,
    /// Stiffness: one coefficient, one state per allpass.
    stiff: f32,
    stiffened: [f32; STIFF],
    /// Yarn: loss and low-pass.
    yarn_keep: f32,
    yarn_dull: f32,
    yarned: f32,
    /// How firmly the tip holds the string: 1 on the anvil, 0 gone.
    grip: f32,
    held: bool,
    /// The blow: seconds since it began, how long it lasts, how far it pushes (mm).
    since: f64,
    pulse: f64,
    push: f64,
    /// Seconds since the key came up, and since the last blow.
    off: f64,
    /// How far the rubber pulls the string back before it lets go, mm.
    tug: f64,
    age: f64,
    /// Rubber on metal.
    click: f32,
    click_fall: f32,
    noise: Noise,
    /// Window of the pickups, and where the string is over them.
    window: f32,
    windowed: [f32; 2],
    place: [f32; 2],
    sink: f32,
    /// Which pickups are heard, gliding.
    mix: [f32; 2],
}

impl Strung {
    pub fn new(rate: f64) -> Self {
        // Down to 18 Hz, bends included.
        let longest = (rate / 18.0) as usize + 8;
        Self {
            rate,
            hz: 100.0,
            set: Setting { hz: 0.0, ring: 0.0, release: 0.0, mute: 0.0 },
            long: Line::new(longest),
            yarn: Line::new(longest),
            delay: 100.0,
            delay_now: 100.0,
            yarn_delay: 50.0,
            taps: [[10.0; 2]; 2],
            keep: 0.0,
            dull: 0.0,
            dulled: 0.0,
            stiff: 0.0,
            stiffened: [0.0; STIFF],
            yarn_keep: 0.0,
            yarn_dull: 0.0,
            yarned: 0.0,
            grip: 0.0,
            held: false,
            since: 0.0,
            pulse: 0.001,
            push: 0.0,
            off: 1.0,
            tug: 0.0,
            age: 0.0,
            click: 0.0,
            click_fall: (-1.0 / (0.0025 * rate)).exp() as f32,
            noise: Noise::new(1),
            window: 1.0,
            windowed: [0.0; 2],
            place: [0.0; 2],
            sink: (TAU * 6.0 / rate) as f32,
            mix: [0.0; 2],
        }
    }

    /// Hits the string of a key: `force` 0..=1, `hard` 0..=1 the rubber, `noise` the click of it.
    pub fn strike(&mut self, hz: f64, force: f64, hard: f64, noise: f64, mix: [f32; 2], fresh: bool, seed: u32) {
        if fresh {
            self.long.buf.fill(0.0);
            self.yarn.buf.fill(0.0);
            (self.dulled, self.yarned) = (0.0, 0.0);
            self.stiffened = [0.0; STIFF];
            (self.windowed, self.place) = ([0.0; 2], [0.0; 2]);
            self.set.hz = 0.0;
            self.noise = Noise::new(seed.wrapping_mul(0x9e37_79b9));
            self.mix = mix;
        }
        self.hz = hz;
        // Tips fly at 0.45 to 6 m/s over about a millimetre; hard rubber gives less. In the treble the string
        // is so light that it is off with the tip at once.
        let speed = 450.0 * 14f64.powf(force);
        self.push = THROW * (0.34 + 0.66 * force);
        self.pulse = (1.2 * self.push / speed * 2.6f64.powf(0.5 - hard) + 0.00012).min(0.55 / hz);
        self.since = 0.0;
        self.age = 0.0;
        self.grip = 1.0;
        self.held = true;
        self.click = (noise * 260.0 * force.powf(1.5)) as f32;
    }

    fn tune(&mut self, set: Setting) {
        self.set = set;
        let rate = self.rate;
        let hz = set.hz.clamp(20.0, 0.2 * rate);
        let period = rate / hz;
        let w = TAU / period;
        // Stiffness: partial k is sharp by sqrt(1 + B k²). N allpasses of delay D at the bottom lose
        // N D (D² - 1) w² / 12 of it further up, which has to be period B k² / 2.
        let b = 2.5e-5 * along(hz, 0.75).clamp(0.4, 8.0);
        let c = 12.0 * b * period.powi(3) / (8.0 * PI * PI * STIFF as f64);
        // Newton for D³ - D = c, from above.
        let mut d = 1.0 + c.cbrt();
        for _ in 0..6 {
            d -= (d * d * d - d - c) / (3.0 * d * d - 1.0);
        }
        d = d.min(0.06 * period).max(1.0);
        self.stiff = ((1.0 - d) / (1.0 + d)) as f32;
        let stiff_delay = STIFF as f64 * 2.0 * (d * (0.5 * w).tan()).atan() / w;

        // Ringing: the note itself, and what is around 3 kHz.
        let open = 6.0 * (hz / 87.3).powf(-0.5).clamp(0.2, 1.5) * set.ring;
        let foam = set.mute * set.mute * (3.0 - 2.0 * set.mute);
        let ring = 1.0 / (1.0 / open + foam / (0.13 + 0.1 * along(hz, -0.5)));
        let highs = 1.0 / (1.0 / (0.3 * open) + foam / 0.045);
        let high = 3000.0f64.max(3.0 * hz).min(0.3 * rate);
        let per = |t: f64| (-6.907_755 * period / (rate * t)).exp();
        let r2 = (per(highs) / per(ring)).powi(2);
        let (x, y) = (1.0 - r2, 1.0 - r2 * (TAU * high / rate).cos());
        let p = if x > 1e-9 { ((y - (y * y - x * x).max(0.0).sqrt()) / x).clamp(0.0, 0.98) } else { 0.0 };
        let at = |w: f64| (1.0 - p) / (1.0 - 2.0 * p * w.cos() + p * p).sqrt();
        self.keep = (per(ring) / at(w)).min(0.999_99) as f32;
        self.dull = p as f32;
        let dull_delay = (p * w.sin()).atan2(1.0 - p * w.cos()) / w;
        self.delay = (period - stiff_delay - dull_delay).max(2.5) as f32;

        let part = wrapped(self.hz);
        let around = period * (1.0 + part);
        self.yarn_delay = (period * part).max(1.0) as f32;
        let out = 0.14 * along(hz, -0.35).clamp(0.4, 1.8) * set.release;
        self.yarn_keep = (-6.907_755 * around / (rate * out)).exp() as f32;
        self.yarn_dull = (-TAU * (1400.0 * set.release.max(0.5).sqrt()).min(0.3 * rate) / rate).exp() as f32;

        let spots = pickups(self.hz);
        for (tap, spot) in self.taps.iter_mut().zip(spots) {
            // A wave passes twice, on its way out and turned around on its way back. The line is read
            // after the push, so its latest value is 1 back. The delays of the filters sit at its end:
            // it is shorter than the round trip, and the way to the bridge with it.
            let way = 0.5 * f64::from(self.delay);
            *tap = [(1.0 + way * (1.0 - spot)) as f32, (1.0 + way * (1.0 + spot)) as f32];
        }
        // The magnets cover about a centimetre of string.
        let cross = 10.0 / (2.0 * length(self.hz) * hz);
        self.window = (1.0 - (-2.6 / (cross * rate)).exp()) as f32;
    }

    /// The rubber has come off: from now on it is one string.
    fn spring(&mut self) {
        // What it was bent by all the time, less what the line still holds of it. (The tug is in there.)
        let hz = self.set.hz.max(20.0);
        let kept = f64::from(self.keep).powf(self.age * hz);
        let fill = (self.push * hz * (1.0 - kept)) as f32;
        let n = (self.rate / hz) as usize;
        for i in 0..n {
            let at = self.long.at.wrapping_sub(i) & self.long.mask;
            self.long.buf[at] += fill;
        }
        let other = ((self.push - self.tug) * hz / wrapped(self.hz)) as f32;
        for i in 0..self.yarn_delay as usize + 2 {
            let at = self.yarn.at.wrapping_sub(i) & self.yarn.mask;
            self.yarn.buf[at] = other;
        }
        self.yarned = other;
    }

    /// Adds samples to `out`. `pitch` multiplies the frequency; `held`: the key is down.
    #[allow(clippy::too_many_arguments)]
    pub fn render(&mut self, out: &mut [f32], held: bool, pitch: f64, ring: f64, release: f64, mute: f64, mix: [f32; 2], sticky: f64) {
        // A struck string is tighter for a moment.
        let tight = 1.0 + 0.0011 * self.push * (-self.age / 0.05).exp();
        let set = Setting { hz: self.hz * pitch * tight, ring, release, mute };
        if set != self.set {
            let fresh = self.set.hz == 0.0;
            self.tune(set);
            if fresh {
                self.delay_now = self.delay;
            }
        }
        let delay_step = (self.delay - self.delay_now) / out.len() as f32;
        if self.held && !held {
            // Rubber clings to steel, old rubber more: it takes the string along, past where it rests.
            (self.held, self.off) = (false, 0.0);
            self.tug = self.push * (0.3 + 0.9 * sticky);
        }
        let dt = 1.0 / self.rate;
        let peak = 2.0 * self.push / self.pulse;
        let pull = 2.0 * self.tug / CLING;
        let leave = (-dt / 0.0006).exp() as f32;
        let mix_step = [0, 1].map(|i| (mix[i] - self.mix[i]) / out.len() as f32);
        for x in &mut *out {
            let mut tip = 0.0f32;
            if self.since < self.pulse {
                let u = self.since / self.pulse;
                // Quick on, slower off: the string follows at once, the rubber gives in at the end.
                let bend = if u < 0.3 { u / 0.3 } else { (1.0 - u) / 0.7 };
                tip = (peak * (0.5 * PI * bend).sin().powi(2)) as f32;
                self.since += dt;
            }
            if !self.held {
                if self.off < CLING {
                    tip -= (pull * (PI * self.off / CLING).sin().powi(2)) as f32;
                    self.off += dt;
                    if self.off >= CLING {
                        self.spring();
                    }
                } else {
                    self.grip *= leave;
                }
            }
            if self.click > 1e-4 {
                tip += self.click * self.noise.next();
                self.click *= self.click_fall;
            }
            // What comes back from the bridge: stiffness, loss, turned around.
            self.delay_now += delay_step;
            let mut back = self.long.cubic(self.delay_now);
            for s in &mut self.stiffened {
                let y = self.stiff * back + *s;
                *s = back - self.stiff * y;
                back = y;
            }
            // The hair added keeps numbers from getting so small that they get slow.
            self.dulled += (1.0 - self.dull) * (back + 1e-20 - self.dulled);
            let from_bridge = -self.keep * self.dulled;
            self.yarned += (1.0 - self.yarn_dull) * (self.yarn.linear(self.yarn_delay) + 1e-20 - self.yarned);
            let from_yarn = -self.yarn_keep * self.yarned;
            let joint = (1.0 - self.grip) * (from_bridge + from_yarn) + self.grip * tip;
            self.long.push(joint - from_bridge);
            self.yarn.push(joint - from_yarn);
            for i in 0..2 {
                let there = self.long.linear(self.taps[i][0]);
                let back = self.long.linear(self.taps[i][1]);
                self.windowed[i] += self.window * (there - back - self.windowed[i]);
                let v = self.windowed[i];
                // Nearer the magnet the same speed counts for more.
                self.place[i] += v * dt as f32 - self.sink * self.place[i];
                self.mix[i] += mix_step[i];
                *x += 1e-3 * self.mix[i] * v * (1.0 + 0.45 * self.place[i]).clamp(0.4, 1.8);
            }
        }
        self.age += dt * out.len() as f64;
    }
}
