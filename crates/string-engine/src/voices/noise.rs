//! The small noises of hands, and the hum of the wires: what the strings do not do themselves.

use dsp_kit::filter::{Svf, SvfCoefs};

/// A small deterministic noise, -1..1.
#[derive(Clone, Copy, Debug)]
struct Noise(u32);

impl Noise {
    fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0 as i32 as f32 / 2_147_483_648.0
    }
}

/// Bursts that can sound at once.
const BURSTS: usize = 8;

#[derive(Clone, Copy)]
struct Burst {
    level: f32,
    fall: f32,
    /// It does not start from one frame to the next: skin is soft.
    rise: f32,
    up: f32,
    band: Svf,
    coefs: SvfCoefs,
}

/// Skin on wood, wire and frets: short bands of noise.
pub struct Bursts {
    sr: f64,
    noise: Noise,
    list: [Burst; BURSTS],
    next: usize,
}

impl Bursts {
    pub fn new(sample_rate: f64) -> Self {
        let quiet = Burst { level: 0.0, fall: 0.0, rise: 1.0, up: 1.0, band: Svf::default(), coefs: SvfCoefs::new(1000.0, 1.0, sample_rate) };
        Self { sr: sample_rate, noise: Noise(0x6C07_8965), list: [quiet; BURSTS], next: 0 }
    }

    /// A band around `hz` (as wide as 1 / `q`) that is gone, by 60 dB, after `seconds`.
    pub fn start(&mut self, hz: f64, q: f64, seconds: f64, level: f32) {
        if !(level > 1e-5) {
            return;
        }
        self.list[self.next] = Burst {
            level,
            fall: (-6.9 / (seconds * self.sr)).exp() as f32,
            rise: 0.0,
            up: (1.0 / (0.0008 * self.sr)) as f32,
            band: Svf::default(),
            coefs: SvfCoefs::new(hz.min(0.45 * self.sr), q, self.sr),
        };
        self.next = (self.next + 1) % BURSTS;
    }

    pub fn idle(&self) -> bool {
        self.list.iter().all(|b| b.level == 0.0)
    }

    /// Adds them to `x`.
    pub fn add(&mut self, x: &mut [f32]) {
        for b in self.list.iter_mut().filter(|b| b.level > 0.0) {
            for x in x.iter_mut() {
                b.rise = (b.rise + b.up).min(1.0);
                *x += b.level * b.rise * b.band.tick(&b.coefs, self.noise.next()).band;
                b.level *= b.fall;
            }
            if b.level < 1e-6 {
                b.level = 0.0;
            }
        }
    }

    pub fn reset(&mut self) {
        *self = Self::new(self.sr);
    }
}

/// Mains (Hz) and how much of each of its partials a single coil picks up.
const MAINS: f64 = 50.0;
const PARTIALS: [(f64, f32); 5] = [(1.0, 0.5), (2.0, 0.35), (3.0, 0.5), (5.0, 0.3), (9.0, 0.18)];
/// It is there while somebody plays, and gone so many seconds later: nobody wants a project that hums.
const LINGERS: f64 = 0.5;

/// Hum and hiss of coils, cable and amp.
pub struct Hum {
    sr: f64,
    noise: Noise,
    /// Turning pointers, and by how much they turn.
    at: [(f32, f32); PARTIALS.len()],
    turn: [(f32, f32); PARTIALS.len()],
    level: f32,
    step: f32,
    fall: f32,
}

impl Hum {
    pub fn new(sample_rate: f64) -> Self {
        Self {
            sr: sample_rate,
            noise: Noise(0x1234_567B),
            at: [(1.0, 0.0); PARTIALS.len()],
            turn: PARTIALS.map(|(n, _)| {
                let (s, c) = (std::f64::consts::TAU * n * MAINS / sample_rate).sin_cos();
                (c as f32, s as f32)
            }),
            level: 0.0,
            step: (1.0 / (0.02 * sample_rate)) as f32,
            fall: (-6.9 / (LINGERS * sample_rate)).exp() as f32,
        }
    }

    pub fn idle(&self) -> bool {
        self.level == 0.0
    }

    /// Adds it to `x`; `amount` 0..=1.
    pub fn add(&mut self, x: &mut [f32], amount: f32, plays: bool) {
        let goal = if plays { amount * amount } else { 0.0 };
        if goal == 0.0 && self.level == 0.0 {
            return;
        }
        for x in x.iter_mut() {
            self.level = if self.level > goal { (self.level * self.fall).max(goal) } else { (self.level + self.step).min(goal) };
            let mut hum = 0.25 * self.noise.next();
            for ((at, turn), (_, gain)) in self.at.iter_mut().zip(&self.turn).zip(PARTIALS) {
                *at = (at.0 * turn.0 - at.1 * turn.1, at.0 * turn.1 + at.1 * turn.0);
                hum += gain * at.1;
            }
            *x += 0.05 * self.level * hum;
        }
        for at in &mut self.at {
            // Rounding makes the pointers grow or shrink over hours.
            let fix = 1.5 - 0.5 * (at.0 * at.0 + at.1 * at.1);
            *at = (at.0 * fix, at.1 * fix);
        }
        if goal == 0.0 && self.level < 1e-4 {
            self.level = 0.0;
        }
    }

    pub fn reset(&mut self) {
        *self = Self::new(self.sr);
    }
}

/// Mends the pull on the bridge where a string falls asleep. A string under a hand is not back in the
/// middle by then, so its last bit of pull is gone from one frame to the next, and the box would thump.
/// The strings run faster than the sound, so that step comes smeared over a dozen frames. For so long
/// the pull just goes on the way it went, and from there the difference fades, too slowly to be heard.
#[derive(Clone, Copy, Debug)]
pub struct Mend {
    /// The last frames, the newest first.
    last: [f32; 4],
    /// Frames still to go on without looking, and where to.
    coast: u32,
    at: f32,
    slope: f32,
    left: f32,
    fall: f32,
}

impl Mend {
    const COAST: u32 = 16;

    pub fn new(sample_rate: f64) -> Self {
        let fall = (-1.0 / (0.12 * sample_rate)).exp() as f32;
        Self { last: [0.0; 4], coast: 0, at: 0.0, slope: 0.0, left: 0.0, fall }
    }

    pub fn idle(&self) -> bool {
        self.coast == 0 && self.left == 0.0
    }

    /// `slept`: a string fell asleep somewhere in `x`.
    pub fn mend(&mut self, x: &mut [f32], slept: bool) {
        let start = if slept { self.step(x) } else { usize::MAX };
        for (i, x) in x.iter_mut().enumerate() {
            if i == start && self.coast == 0 {
                self.coast = Self::COAST;
                self.at = self.last[0];
                self.slope = (self.last[0] - self.last[3]) / 3.0;
            }
            if self.coast > 0 {
                self.coast -= 1;
                self.at += self.slope;
                self.left = self.at - *x;
            }
            *x += self.left;
            self.left *= self.fall;
            self.last = [*x, self.last[0], self.last[1], self.last[2]];
        }
        if self.coast == 0 && self.left.abs() < 1e-3 {
            self.left = 0.0;
        }
    }

    /// Where the step begins, to be sure: a few frames before the one that is the furthest off.
    fn step(&self, x: &[f32]) -> usize {
        let [mut a, mut b, ..] = self.last.map(|x| x - self.left);
        let (mut at, mut most) = (0, 0.0);
        for (i, x) in x.iter().enumerate() {
            let off = (a + a - b - x).abs();
            if off > most {
                (at, most) = (i, off);
            }
            (b, a) = (a, *x);
        }
        at.saturating_sub(4)
    }

    pub fn reset(&mut self) {
        *self = Self { last: [0.0; 4], coast: 0, at: 0.0, slope: 0.0, left: 0.0, fall: self.fall };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bursts_are_short_and_never_click_on() {
        let mut b = Bursts::new(48_000.0);
        b.start(1500.0, 1.0, 0.02, 0.5);
        let mut x = [0.0; 4800];
        b.add(&mut x);
        assert!(x[0].abs() < 0.02 && x[..960].iter().any(|v| v.abs() > 0.03));
        assert!(x[1500..].iter().all(|v| v.abs() < 1e-3) && b.idle());
    }

    #[test]
    fn it_only_hums_while_somebody_plays() {
        let mut h = Hum::new(48_000.0);
        let mut x = [0.0; 4800];
        h.add(&mut x, 1.0, false);
        assert!(h.idle() && x.iter().all(|v| *v == 0.0));
        h.add(&mut x, 1.0, true);
        assert!(x[2400..].iter().any(|v| v.abs() > 0.01));
        (0..20).for_each(|_| h.add(&mut [0.0; 4800], 1.0, false));
        assert!(h.idle());
    }

    #[test]
    fn a_pull_that_is_gone_at_once_fades() {
        // As it comes out of the strings: slowly less, then gone within a few frames that ring.
        let gone = [0.97, 0.66, -0.04, -0.14, 0.14, -0.09, 0.05, -0.02, 0.01];
        for at in [992, 1000, 1022, 1023] {
            let pull = |i: usize| 0.9 - i as f32 * 1e-4;
            let of = |i: usize| if i < at { pull(i) } else { pull(at) * gone.get(i - at).unwrap_or(&0.0) };
            let mut x: Vec<f32> = (0..48_000).map(of).collect();
            let mut m = Mend::new(48_000.0);
            for (n, part) in x.chunks_mut(32).enumerate() {
                m.mend(part, n == at / 32);
            }
            let step = x.windows(2).skip(1).map(|w| (w[1] - w[0]).abs()).fold(0.0, f32::max);
            assert!(step < 2e-3, "at {at} a step of {step} is left");
            assert!(x[47_999] == 0.0 && m.idle());
        }
    }

    #[test]
    fn what_other_strings_do_meanwhile_stays() {
        let ring = |i: usize| (i as f32 * std::f32::consts::TAU * 82.0 / 48_000.0).sin();
        let mut x: Vec<f32> = (0..48_000).map(ring).collect();
        let mut m = Mend::new(48_000.0);
        for (n, part) in x.chunks_mut(32).enumerate() {
            m.mend(part, n == 30);
        }
        let most = x.iter().enumerate().map(|(i, x)| (x - ring(i)).abs()).fold(0.0, f32::max);
        assert!(most < 0.05, "off by {most}");
    }
}
