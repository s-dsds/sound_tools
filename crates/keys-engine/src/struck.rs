//! A struck bar and what hears it: the tine piano and the reed piano are the same machine with other
//! parts.

use crate::hammer::{Hammer, Tip};
use crate::keybed::Noise;
use crate::modes::Mode;
use crate::{reed, tine};

pub const MODES: usize = 4;

/// What a key of either piano is made of.
#[derive(Clone, Copy, Debug)]
pub struct Body {
    /// Hz of each mode; 0: none.
    pub hz: [f64; MODES],
    /// Seconds each takes to lose 60 dB.
    pub ring: [f64; MODES],
    /// How far each moves where the hammer strikes, against the tip.
    pub struck: [f64; MODES],
    /// kg that each mode moves, seen from the tip.
    pub mass: f64,
    pub tip: Tip,
    /// How fast the hammer of this key goes, against the others.
    pub speed: f64,
    /// Seconds under the damper.
    pub damped: f64,
    /// How far the damper bends it, mm.
    pub lean: f64,
}

/// Which pickup listens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ear {
    Magnet,
    Plate,
}

/// Where the pickup is, mm.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    pub gap: f64,
    pub rest: f64,
}

pub struct Struck {
    body: Body,
    ear: Ear,
    size: f32,
    modes: [Mode; MODES],
    hammer: Hammer,
    /// How far the damper bends it now and how fast that changes (mm, mm/s): a slow, dead spring.
    lean: (f64, f64),
    place: Place,
    /// Damping in use, 0..=1, and the pitch and ring the modes are set to.
    damper: f64,
    set: (f64, f64, f64),
    noise: Noise,
    rate: f64,
    /// Seconds of the scrape of the felt still to come.
    scrape: f64,
    /// The voltage a plate has settled to, and how fast it does.
    settled: f64,
    settle: f64,
    /// How much further than it goes the plate sees the reed swing, and what evens that out.
    bark: [f64; 2],
}

impl Struck {
    pub fn new(rate: f64) -> Self {
        let nothing = tine::body(261.63, 0.5, 0.5, 0.5);
        Self {
            body: nothing,
            ear: Ear::Magnet,
            size: 1.0,
            modes: [Mode::default(); MODES],
            hammer: Hammer::default(),
            lean: (0.0, 0.0),
            place: Place { gap: 2.0, rest: 1.0 },
            damper: 0.0,
            set: (0.0, 0.0, 0.0),
            noise: Noise::new(1),
            rate,
            scrape: 0.0,
            settled: 0.0,
            settle: 1.0 - (-std::f64::consts::TAU * reed::CORNER / rate).exp(),
            bark: [1.0; 2],
        }
    }

    /// Strikes with `speed` mm/s. `fresh`: another key than before, at rest under its damper; otherwise
    /// the bar goes on moving as it does, and the hammer meets it there.
    pub fn strike(&mut self, ear: Ear, body: Body, place: Place, size: f32, speed: f64, fresh: bool, seed: u32) {
        if fresh {
            self.modes = [Mode::default(); MODES];
            self.lean = (-body.lean, 0.0);
            self.place = place;
            self.noise = Noise::new(seed.wrapping_mul(0x9e37_79b9));
            self.damper = 0.0;
            self.set = (0.0, 0.0, 0.0);
            self.scrape = 0.0;
            // Settled by the first step.
            self.bark = [0.0; 2];
            self.settled = f64::from(reed::facing((place.rest - body.lean) as f32, place.gap as f32, size));
        }
        self.body = body;
        self.ear = ear;
        self.size = size;
        self.set.0 = 0.0;
        self.hammer = Hammer::throw(&body.tip, self.under(), speed * body.speed);
    }

    /// Where the bar is above the hammer.
    fn under(&self) -> f64 {
        self.modes.iter().zip(&self.body.struck).map(|(m, s)| m.y * s).sum()
    }

    /// Adds `out.len()` samples. `pitch` multiplies its frequency, `ring` and `release` its times; `lift`
    /// is how far the damper is up, 0..=1; `felt` how loud the felt is, `bark` how many
    /// times as far the plate sees the reed swing.
    #[allow(clippy::too_many_arguments)]
    pub fn render(&mut self, out: &mut [f32], place: Place, pitch: f64, ring: f64, release: f64, lift: f64, felt: f64, bark: f64) {
        let n = out.len() as f64;
        let dt = 1.0 / self.rate;
        let down = (1.0 - lift).clamp(0.0, 1.0);
        if down > 0.5 && self.damper < 0.02 {
            self.scrape = 0.05;
        }
        // The felt sinks in within a few ms.
        self.damper += (down - self.damper) * (1.0 - (-n * dt / 0.006).exp());
        if (self.damper - down).abs() < 1e-3 {
            self.damper = down;
        }
        let want = (pitch, ring, self.damper / release);
        if want != self.set {
            self.set = want;
            for (i, m) in self.modes.iter_mut().enumerate() {
                if self.body.hz[i] > 0.0 {
                    let free = 1.0 / (self.body.ring[i] * ring);
                    // Felt takes the overtones first.
                    let felt = [1.0, 2.5, 4.0, 1.0][i] * want.2 / self.body.damped;
                    m.set(self.body.hz[i] * pitch, 1.0 / (free + felt), self.rate);
                }
            }
        }
        let (gap, rest) = ((self.place.gap, place.gap), (self.place.rest, place.rest));
        self.place = place;
        let (gap_step, rest_step) = ((gap.1 - gap.0) / n, (rest.1 - rest.0) / n);
        let (mut gap, mut rest) = (gap.0, rest.0);
        // Critically damped: 25 Hz, a thump and not a click.
        let spring = 160.0;
        let to = -self.body.lean * down;
        // The threads of the felt pluck at a bar that moves under them.
        let scraping = if self.scrape > 0.0 { felt * self.damper * self.modes[0].swing() * 700.0 } else { 0.0 };
        self.scrape -= n * dt;
        let still = 1.0 / self.body.mass * dt;
        let level = match self.ear {
            Ear::Magnet => tine::even(place.gap, self.body.hz[0]),
            Ear::Plate => reed::even(place.gap, self.body.hz[0]),
        };
        let asked = if bark == 1.0 { [1.0; 2] } else { [bark, reed::tamed(self.swing(), bark, place.rest, place.gap, self.size)] };
        if self.bark[0] == 0.0 {
            self.bark = asked;
        }
        let from = self.bark;
        // A key struck again glides to its new swing within a few ms.
        let near = 1.0 - (-n * dt / 0.002).exp();
        for (b, to) in self.bark.iter_mut().zip(asked) {
            *b = if (*b - to).abs() < 1e-6 { to } else { *b + (to - *b) * near };
        }
        let step = [0, 1].map(|i| (self.bark[i] - from[i]) / n);
        let [mut wide, mut even] = from;
        for x in out {
            if self.hammer.flying {
                let (mut y, mut v) = (0.0, 0.0);
                for (m, s) in self.modes.iter().zip(&self.body.struck) {
                    y += m.y * s;
                    v += m.u * m.w * s;
                }
                let blow = self.hammer.push(y, v, dt) * still;
                for (m, s) in self.modes.iter_mut().zip(&self.body.struck) {
                    m.kick(blow * s);
                }
            }
            if scraping > 0.0 {
                let kick = f64::from(self.noise.next()) * scraping * dt.sqrt();
                self.modes[1].kick(kick);
                self.modes[2].kick(kick);
            }
            let (mut y, mut v) = (0.0, 0.0);
            for m in &mut self.modes {
                m.turn();
                y += m.y;
                v += m.u * m.w;
            }
            self.lean.1 += ((to - self.lean.0) * spring - 2.0 * self.lean.1) * spring * dt;
            self.lean.0 += self.lean.1 * dt;
            gap += gap_step;
            rest += rest_step;
            wide += step[0];
            even += step[1];
            let at = (y * wide + rest + self.lean.0) as f32;
            *x += level
                * match self.ear {
                    Ear::Magnet => 1e-3 * tine::heard(at, (v + self.lean.1) as f32, gap as f32),
                    Ear::Plate => {
                        let now = f64::from(reed::facing(at, gap as f32, self.size));
                        self.settled += self.settle * (now - self.settled);
                        ((now - self.settled) * even) as f32
                    }
                };
        }
    }

    /// How far the tip swings, mm.
    fn swing(&self) -> f64 {
        self.modes[0].swing() + self.modes[3].swing()
    }

    /// How far the pickup sees it swing, mm.
    pub fn seen(&self) -> f64 {
        self.swing() * self.bark[0]
    }
}
