//! From any sample rate down to a fixed low one and back, for the spring tank: its sound ends at
//! 4.6 kHz anyway, and at a rate of its own it is the same tank everywhere, for a fraction of the
//! work. Windowed sincs, worked out in advance for every place a sample can fall between two
//! others.

use std::f64::consts::PI;

/// Zero crossings on each side.
const REACH: usize = 16;
/// More places than this are rounded to the nearest: only odd sample rates have more.
const PLACES: u32 = 512;

/// Modified Bessel function of order 0, for the window.
fn bessel(x: f64) -> f64 {
    let (mut sum, mut term) = (1.0, 1.0);
    for k in 1..30 {
        term *= (0.5 * x / f64::from(k)).powi(2);
        sum += term;
    }
    sum
}

/// The kernel, 1 wide per sample of the low rate, `x` within ±REACH: a sinc under a Kaiser window
/// that stops 50 dB down, narrow enough to keep the chirps up to 4.2 kHz whole.
fn kernel(x: f64) -> f64 {
    const BETA: f64 = 4.9;
    let t = x / REACH as f64;
    if t.abs() >= 1.0 {
        return 0.0;
    }
    let window = bessel(BETA * (1.0 - t * t).sqrt()) / bessel(BETA);
    // The band ends a little early: what folds over it is the soft end of the springs.
    const END: f64 = 0.97;
    let sinc = if x.abs() < 1e-9 { 1.0 } else { (PI * END * x).sin() / (PI * END * x) };
    END * sinc * window
}

/// The last values, always in one piece: everything is written twice.
struct Ring {
    buf: Vec<[f32; 2]>,
    at: usize,
}

impl Ring {
    fn new(len: usize) -> Self {
        Self { buf: vec![[0.0; 2]; 2 * len], at: 0 }
    }

    #[inline(always)]
    fn push(&mut self, x: [f32; 2]) {
        let len = self.buf.len() / 2;
        self.at = if self.at + 1 == len { 0 } else { self.at + 1 };
        self.buf[self.at] = x;
        self.buf[self.at + len] = x;
    }

    /// All of it, oldest first, weighted. `weights` holds each weight twice, once per side, so that
    /// both sides are one long row of products.
    #[inline(always)]
    fn dot(&self, weights: &[f32]) -> [f32; 2] {
        let len = self.buf.len() / 2;
        let x = self.buf[self.at + 1..self.at + 1 + len].as_flattened();
        let mut sums = [0.0f32; 8];
        for (x, w) in x.as_chunks::<8>().0.iter().zip(weights.as_chunks::<8>().0) {
            for i in 0..8 {
                sums[i] += x[i] * w[i];
            }
        }
        let [a, b, c, d, e, f, g, h] = sums;
        [(a + c) + (e + g), (b + d) + (f + h)]
    }
}

/// Weights for every place between two samples.
struct Table {
    weights: Vec<f32>,
    taps: usize,
    places: u32,
}

impl Table {
    /// `weight(tap, place)`, tap 0 being the oldest, place 0..1.
    fn new(taps: usize, places: u32, weight: impl Fn(usize, f64) -> f64) -> Self {
        let mut weights = Vec::with_capacity(2 * taps * (places as usize + 1));
        for place in 0..=places {
            weights.extend((0..taps).flat_map(|tap| [weight(tap, f64::from(place) / f64::from(places)) as f32; 2]));
        }
        Self { weights, taps, places }
    }

    #[inline(always)]
    fn at(&self, part: u32, whole: u32) -> &[f32] {
        let place = (u64::from(part) * u64::from(self.places) + u64::from(whole / 2)) / u64::from(whole);
        &self.weights[place as usize * 2 * self.taps..][..2 * self.taps]
    }
}

fn gcd(a: u32, b: u32) -> u32 {
    if b == 0 {
        a
    } else {
        gcd(b, a % b)
    }
}

/// Runs something at a low rate inside a stream at a high one.
pub(crate) struct Inner {
    high: u32,
    low: u32,
    clock: u32,
    down: (Ring, Table),
    up: (Ring, Table),
}

impl Inner {
    /// Rates in whole Hz. Allocates; nothing else does.
    pub fn new(high: u32, low: u32) -> Self {
        let ratio = f64::from(high) / f64::from(low);
        let common = gcd(high, low);
        let taps = |n: f64| (n.ceil() as usize).next_multiple_of(4);
        // Frames are counted back from the newest: the kernel's middle lies half its width behind.
        let down = taps(2.0 * REACH as f64 * ratio + 1.0);
        let middle = 0.5 * (down - 1) as f64;
        let table = Table::new(down, (low / common).min(PLACES), |tap, place| {
            kernel(((down - 1 - tap) as f64 - place - middle) / ratio) / ratio
        });
        let up = taps(2.0 * REACH as f64 + 1.0);
        let center = 0.5 * (up - 1) as f64;
        let back = Table::new(up, (high / common).min(PLACES), |tap, place| kernel((up - 1 - tap) as f64 + place - center));
        Self { high, low, clock: 0, down: (Ring::new(down), table), up: (Ring::new(up), back) }
    }

    /// Seconds the way down and up takes.
    pub fn latency(&self) -> f64 {
        0.5 * (self.down.1.taps - 1) as f64 / f64::from(self.high) + 0.5 * (self.up.1.taps - 1) as f64 / f64::from(self.low)
    }

    /// One frame at the high rate. `f` is called whenever a frame at the low rate is due.
    #[inline(always)]
    pub fn tick(&mut self, x: [f32; 2], f: impl FnOnce([f32; 2]) -> [f32; 2]) -> [f32; 2] {
        self.down.0.push(x);
        self.clock += self.low;
        if self.clock >= self.high {
            self.clock -= self.high;
            // It was due a part of a frame ago.
            let y = f(self.down.0.dot(self.down.1.at(self.clock, self.low)));
            self.up.0.push(y);
        }
        self.up.0.dot(self.up.1.at(self.clock, self.high))
    }

    /// Lets `n` silent frames pass while there is nothing in it. Returns how often `f` would have
    /// been called.
    pub fn skip(&mut self, n: usize) -> usize {
        let clock = u64::from(self.clock) + n as u64 * u64::from(self.low);
        self.clock = (clock % u64::from(self.high)) as u32;
        (clock / u64::from(self.high)) as usize
    }

    /// Silence, at the same moment.
    pub fn clear(&mut self) {
        self.down.0.buf.fill([0.0; 2]);
        self.up.0.buf.fill([0.0; 2]);
    }

    pub fn reset(&mut self) {
        self.clear();
        self.clock = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn down_and_up_again_keeps_tones_at_any_rate() {
        for high in [44_100, 48_000, 96_000, 192_000, 47_999] {
            for hz in [100.0, 1000.0, 3000.0, 3800.0] {
                let mut r = Inner::new(high, 9200);
                let sr = f64::from(high);
                let late = r.latency();
                let mut worst: f64 = 0.0;
                for i in 0..(0.1 * sr) as usize {
                    let t = i as f64 / sr;
                    let s = |t: f64| (2.0 * PI * hz * t).sin();
                    let y = r.tick([s(t) as f32, 0.0], |x| x);
                    if t > 0.01 {
                        worst = worst.max((f64::from(y[0]) - s(t - late)).abs());
                    }
                }
                let allowed = if high == 47_999 { 0.025 } else { 0.015 };
                assert!(worst < allowed, "{hz} Hz at {high}: {worst}");
            }
        }
    }
}
