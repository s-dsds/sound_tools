//! Everything that moves by itself: envelopes, the pitch path, glides and LFOs, as plain curves
//! over time. The voices play them and an editor draws them from the same functions.

use crate::params::{self, env, lfo, Values};
use dsp_kit::rates::RATE_BEATS;
use std::f32::consts::TAU;

/// From 0 to 1 over x in 0..=1: straight for `k` = 0, ever faster at the start above it.
pub fn bow(x: f32, k: f32) -> f32 {
    if k < 1e-3 || x == 0.0 || x == 1.0 {
        // The ends are where they are however it is bowed, and most of a note is spent there.
        x
    } else {
        (1.0 - (-k * x).exp()) / (1.0 - (-k).exp())
    }
}

/// 2 to the power of `x`, to a few parts in a thousand million: a voice asks for it all the time.
#[inline]
pub(crate) fn exp2(x: f64) -> f64 {
    let x = x.clamp(-1000.0, 1000.0);
    let whole = x.round();
    let y = (x - whole) * std::f64::consts::LN_2;
    let part = 1.0 + y * (1.0 + y * (1.0 / 2.0 + y * (1.0 / 6.0 + y * (1.0 / 24.0 + y * (1.0 / 120.0 + y * (1.0 / 720.0 + y / 5040.0))))));
    f64::from_bits(((whole as i64 + 1023) as u64) << 52) * part
}

/// How bowed an attack is, and a decay or release: those of a capacitor charging and draining.
const ATTACK_BOW: f32 = 1.5;
const FALL_BOW: f32 = 5.0;

/// The settings of an envelope. Times in milliseconds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EnvShape {
    pub attack: f32,
    pub hold: f32,
    pub decay: f32,
    pub sustain: f32,
    pub release: f32,
}

impl EnvShape {
    pub fn of(v: &Values, n: usize) -> Self {
        let at = params::env(n);
        Self {
            attack: v[at + env::ATTACK],
            hold: v[at + env::HOLD],
            decay: v[at + env::DECAY],
            sustain: v[at + env::SUSTAIN],
            release: v[at + env::RELEASE],
        }
    }

    /// Level `ms` after the key went down.
    pub fn down(&self, ms: f32) -> f32 {
        let after = ms - self.attack;
        if after < 0.0 {
            return bow(ms.max(0.0) / self.attack, ATTACK_BOW);
        }
        let fallen = ((after - self.hold).max(0.0) / self.decay).min(1.0);
        1.0 - (1.0 - self.sustain) * bow(fallen, FALL_BOW)
    }

    /// What is left of the level `ms` after the key came up.
    pub fn up(&self, ms: f32) -> f32 {
        1.0 - bow((ms / self.release).clamp(0.0, 1.0), FALL_BOW)
    }
}

/// An envelope of a sounding note.
#[derive(Clone, Copy, Debug, Default)]
pub struct Env {
    /// Milliseconds since the key went down, or up.
    ms: f32,
    /// The level when the key came up.
    from: Option<f32>,
    pub level: f32,
}

impl Env {
    pub fn advance(&mut self, ms: f32, shape: &EnvShape) {
        self.ms += ms;
        self.level = match self.from {
            None => shape.down(self.ms),
            Some(from) => from * shape.up(self.ms),
        };
    }

    pub fn release(&mut self) {
        if self.from.is_none() {
            self.from = Some(self.level);
            self.ms = 0.0;
        }
    }

    /// Nothing more will come: released and gone, or fallen to a sustain of nothing.
    pub fn is_over(&self, shape: &EnvShape) -> bool {
        match self.from {
            None => shape.sustain <= 0.0 && self.ms >= shape.attack + shape.hold + shape.decay,
            Some(from) => from <= 0.0 || self.ms >= shape.release,
        }
    }

    /// Where it is, for drawing: milliseconds in, and whether the key is up.
    pub fn position(&self) -> (f32, bool) {
        (self.ms, self.from.is_some())
    }
}

/// The way of the pitch: from the start over a turning point to the key, and away once the key is
/// up. Semitones and milliseconds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Path {
    pub start: f32,
    pub time: f32,
    pub turn: f32,
    pub back: f32,
    pub curve: f32,
    pub fall: f32,
    pub fall_time: f32,
}

impl Path {
    pub fn of(v: &Values) -> Self {
        Self {
            start: v[params::PATH_START],
            time: v[params::PATH_TIME],
            turn: v[params::PATH_TURN],
            back: v[params::PATH_BACK],
            curve: v[params::PATH_CURVE],
            fall: v[params::PATH_FALL],
            fall_time: v[params::PATH_FALL_TIME],
        }
    }

    fn bow(&self) -> f32 {
        8.0 * self.curve
    }

    /// Semitones from the key, `ms` after it went down.
    pub fn down(&self, ms: f32) -> f32 {
        if ms < self.time {
            self.start + (self.turn - self.start) * bow(ms.max(0.0) / self.time, self.bow())
        } else {
            self.turn * (1.0 - bow(((ms - self.time) / self.back).min(1.0), self.bow()))
        }
    }

    /// The same after the key came up, from `from` semitones.
    pub fn up(&self, from: f32, ms: f32) -> f32 {
        if self.fall == 0.0 {
            return from;
        }
        from + (self.fall - from) * bow((ms / self.fall_time).min(1.0), self.bow())
    }

    pub fn is_flat(&self) -> bool {
        self.start == 0.0 && self.turn == 0.0
    }
}

/// The settings of an LFO.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LfoShape {
    /// Index in [`LFO_SHAPES`](crate::params::LFO_SHAPES).
    pub shape: usize,
    hz: f32,
    /// Beats of a turn, if it follows the tempo.
    pub beats: Option<f64>,
    /// Index in [`LFO_MODES`](crate::params::LFO_MODES).
    pub mode: usize,
    pub fade: f32,
}

impl LfoShape {
    pub fn of(v: &Values, n: usize) -> Self {
        let at = params::lfo(n);
        let beats = RATE_BEATS[params::index(v, at + lfo::RATE).min(RATE_BEATS.len() - 1)];
        Self {
            shape: params::index(v, at + lfo::SHAPE),
            hz: v[at + lfo::HZ],
            beats: params::on(v, at + lfo::SYNC).then_some(beats),
            mode: params::index(v, at + lfo::MODE),
            fade: v[at + lfo::FADE],
        }
    }

    pub fn hz(&self, bpm: f64) -> f64 {
        self.beats.map_or(f64::from(self.hz), |beats| bpm / 60.0 / beats)
    }

    /// How far it has come in, `ms` after the key went down.
    pub fn fade(&self, ms: f32) -> f32 {
        if ms < self.fade {
            ms / self.fade
        } else {
            1.0
        }
    }
}

/// Where an LFO is, in turns. The whole part picks the random steps.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Turns(pub f64);

impl Turns {
    /// -1..=1. `seed` makes the random shapes different from note to note.
    pub fn value(self, shape: usize, seed: u32) -> f32 {
        let whole = self.0.floor();
        let (x, n) = ((self.0 - whole) as f32, whole as i64 as u32);
        match shape {
            0 => (TAU * x).sin(),
            1 => 1.0 - 4.0 * ((x + 0.25).fract() - 0.5).abs(),
            2 => 2.0 * x - 1.0,
            3 => 1.0 - 2.0 * x,
            4 => {
                if x < 0.5 {
                    1.0
                } else {
                    -1.0
                }
            }
            5 => chance(seed, n),
            _ => wander(seed, n, x),
        }
    }
}

/// A random number from -1 to 1 that belongs to step `n` of `seed`.
pub fn chance(seed: u32, n: u32) -> f32 {
    let mut h = seed.wrapping_mul(0x9e37_79b1) ^ n.wrapping_mul(0x85eb_ca77).wrapping_add(0x165_667b1);
    h = (h ^ h >> 15).wrapping_mul(0x2c1b_3c6d);
    h = (h ^ h >> 12).wrapping_mul(0x297a_2d39);
    h ^= h >> 15;
    h as f32 / u32::MAX as f32 * 2.0 - 1.0
}

/// A smooth way from random number `n` to the next.
pub fn wander(seed: u32, n: u32, x: f32) -> f32 {
    let (a, b) = (chance(seed, n), chance(seed, n.wrapping_add(1)));
    a + (b - a) * x * x * (3.0 - 2.0 * x)
}

/// A pitch on its way to the next note, in a straight line of a given time.
#[derive(Clone, Copy, Debug, Default)]
pub struct Glide {
    from: f32,
    to: f32,
    ms: f32,
    time: f32,
}

impl Glide {
    pub fn at(pitch: f32) -> Self {
        Self { from: pitch, to: pitch, ms: 0.0, time: 0.0 }
    }

    pub fn between(from: f32, to: f32, time: f32) -> Self {
        Self { from, to, ms: 0.0, time }
    }

    pub fn now(&self) -> f32 {
        if self.ms < self.time {
            self.from + (self.to - self.from) * self.ms / self.time
        } else {
            self.to
        }
    }

    pub fn advance(&mut self, ms: f32) {
        self.ms += ms;
    }

    pub fn target(&self) -> f32 {
        self.to
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHAPE: EnvShape = EnvShape { attack: 10.0, hold: 5.0, decay: 100.0, sustain: 0.4, release: 50.0 };

    #[test]
    fn the_quick_power_of_two_is_right() {
        for i in -4000..4000 {
            let x = f64::from(i) * 0.0173;
            assert!((exp2(x) / x.exp2() - 1.0).abs() < 1e-8, "{x}");
        }
        assert!(exp2(f64::INFINITY).is_finite() && exp2(f64::NEG_INFINITY) > 0.0);
    }

    #[test]
    fn an_envelope_keeps_its_times() {
        assert_eq!(SHAPE.down(0.0), 0.0);
        assert!(SHAPE.down(9.9) < 1.0 && SHAPE.down(5.0) > 0.5);
        assert_eq!((SHAPE.down(10.0), SHAPE.down(15.0)), (1.0, 1.0));
        assert!(SHAPE.down(114.0) > 0.4001);
        assert!((SHAPE.down(115.0) - 0.4).abs() < 1e-6 && (SHAPE.down(9000.0) - 0.4).abs() < 1e-6);
        assert_eq!((SHAPE.up(0.0), SHAPE.up(50.0)), (1.0, 0.0));
        assert!(SHAPE.up(49.0) > 0.0);
    }

    #[test]
    fn a_release_starts_where_the_level_is() {
        let mut e = Env::default();
        e.advance(5.0, &SHAPE);
        let half = e.level;
        assert!(half > 0.5 && half < 0.9);
        e.release();
        e.advance(1.0, &SHAPE);
        assert!(e.level < half && e.level > 0.8 * half && !e.is_over(&SHAPE));
        e.release();
        e.advance(49.0, &SHAPE);
        assert!(e.is_over(&SHAPE) && e.level == 0.0, "a second release changes nothing");
    }

    #[test]
    fn a_note_without_sustain_ends_by_itself() {
        let shape = EnvShape { sustain: 0.0, ..SHAPE };
        let mut e = Env::default();
        e.advance(114.0, &shape);
        assert!(!e.is_over(&shape));
        e.advance(1.0, &shape);
        assert!(e.is_over(&shape));
    }

    #[test]
    fn the_pitch_path_goes_over_its_turning_point() {
        let path = Path { start: 12.0, time: 40.0, turn: -5.0, back: 100.0, curve: 0.5, fall: -24.0, fall_time: 200.0 };
        assert_eq!((path.down(0.0), path.down(40.0)), (12.0, -5.0));
        assert!((path.down(140.0)).abs() < 1e-5 && path.down(5000.0).abs() < 1e-5);
        assert_eq!((path.up(-5.0, 0.0), path.up(-5.0, 200.0)), (-5.0, -24.0));
        assert_eq!(Path { fall: 0.0, ..path }.up(3.0, 500.0), 3.0, "without a fall it stays");
    }

    #[test]
    fn lfo_shapes_start_in_the_middle_or_at_an_end_and_stay_in_range() {
        for shape in 0..7 {
            let values: Vec<f32> = (0..400).map(|i| Turns(f64::from(i) / 100.0).value(shape, 7)).collect();
            assert!(values.iter().all(|v| v.abs() <= 1.0001), "shape {shape}");
            assert!(values.iter().any(|v| *v > 0.3) && values.iter().any(|v| *v < -0.3), "shape {shape} moves");
        }
        assert!(Turns(3.0).value(0, 1).abs() < 1e-5 && Turns(0.0).value(1, 1).abs() < 1e-5);
        assert!((Turns(0.25).value(1, 1) - 1.0).abs() < 1e-5 && (Turns(0.75).value(1, 1) + 1.0).abs() < 1e-5);
        assert_eq!(Turns(1.2).value(5, 9), Turns(1.9).value(5, 9), "a step lasts a turn");
        assert_ne!(Turns(1.2).value(5, 9), Turns(2.2).value(5, 9));
        assert!((Turns(1.9999).value(6, 9) - Turns(2.0001).value(6, 9)).abs() < 1e-3, "drift has no jumps");
    }

    #[test]
    fn a_glide_takes_its_time_whatever_the_distance() {
        for distance in [1.0, 24.0] {
            let mut g = Glide::between(60.0, 60.0 + distance, 100.0);
            g.advance(50.0);
            assert!((g.now() - 60.0 - distance / 2.0).abs() < 1e-4);
            g.advance(49.0);
            assert!(g.now() < 60.0 + distance);
            g.advance(1.0);
            assert_eq!(g.now(), 60.0 + distance);
        }
    }
}
