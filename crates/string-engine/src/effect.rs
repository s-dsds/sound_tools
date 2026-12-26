//! What an effect has where an instrument has strings: the sound of the host, collected in steps for the rig,
//! and the last fader after it. In between there is nothing: with a cable for a rig it is a wire.

use crate::params::{self, desk, master, Block, Values, DESK, MASTER};
use crate::rig::{near, quiet, Stereo, HANDS, SILENCE, STEP};
use bass_fx::parts::db;

/// Nothing goes in louder than this (+30 dB); what is no number goes in as silence.
const MOST: f32 = 32.0;
/// Up to here (+12 dB) nothing is bent on the way out, and nothing gets out at twice of it. Only a desk that
/// howls comes that far, and somebody may be wearing headphones.
const BENT: f32 = 4.0;
/// Seconds a fader takes from closed to open.
const FADER: f64 = 0.02;
/// Hz under which a sound does not get wider than it was.
const MIDDLE: f64 = 140.0;

/// What the parameters say about it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Settings {
    /// Gain on the way in and out.
    pub input: f32,
    pub volume: f32,
    /// Gain of what the sides have of their own.
    pub side: f32,
    pub drop: bool,
    pub hold: bool,
    pub kick: bool,
    pub throw: bool,
    pub hands: [f32; HANDS],
}

impl Settings {
    pub fn new(kind: crate::Kind, values: &Values) -> Self {
        let table = params::table(kind);
        let get = |block: &Block, offset: usize| {
            let i = block.at(offset);
            table[i].spec.sanitize(values[i])
        };
        let on = |block: &Block, offset: usize| get(block, offset) >= 0.5;
        let volume = get(&MASTER, master::VOLUME);
        Self {
            input: db(f64::from(get(&DESK, desk::INPUT))) as f32,
            volume: if volume <= -60.0 { 0.0 } else { db(f64::from(volume)) as f32 },
            side: 2.0 * get(&MASTER, master::WIDTH),
            drop: on(&DESK, desk::DROP),
            hold: on(&DESK, desk::HOLD),
            kick: on(&DESK, desk::KICK),
            throw: on(&params::RIG, params::rig::THROW),
            hands: [desk::HAND1, desk::HAND2].map(|hand| get(&DESK, hand)),
        }
    }
}

/// A gain on its way.
#[derive(Clone, Copy)]
struct Fader {
    /// Where it is; None: it jumps.
    now: Option<f32>,
    most: f32,
}

impl Fader {
    fn new(sample_rate: f64) -> Self {
        Self { now: None, most: (STEP as f64 / (FADER * sample_rate)).min(1.0) as f32 }
    }

    /// Where it stands at the start and at the end of a step.
    fn step(&mut self, to: f32) -> (f32, f32) {
        let from = self.now.unwrap_or(to);
        // Loud gains move in larger steps, or 24 dB up would take four times as long as they should.
        let now = near(from, to, self.most * from.max(to).max(1.0));
        self.now = Some(now);
        (from, now)
    }
}

/// One step of the host's sound at a time.
pub struct Line {
    pub settings: Settings,
    step: Stereo,
    input: Fader,
    volume: Fader,
    side: Fader,
    /// The lows of the difference between the sides.
    low: f32,
    low_coef: f32,
    /// Loudest value of the last 10 ms or so that went into the rig.
    pub peak: [f32; 2],
    fall: f32,
}

impl Line {
    pub fn new(kind: crate::Kind, values: &Values, sample_rate: f64) -> Self {
        let fader = Fader::new(sample_rate);
        Self {
            settings: Settings::new(kind, values),
            step: [SILENCE; 2],
            input: fader,
            volume: fader,
            side: fader,
            low: 0.0,
            low_coef: (1.0 - (-std::f64::consts::TAU * MIDDLE / sample_rate).exp()) as f32,
            peak: [0.0; 2],
            fall: (-(STEP as f64) / sample_rate / 0.01).exp() as f32,
        }
    }

    /// Some frames of the next step, `at` of which are there.
    pub fn take(&mut self, at: usize, left: &[f32], right: &[f32]) {
        for (step, x) in self.step.iter_mut().zip([left, right]) {
            for (y, x) in step[at..].iter_mut().zip(x) {
                *y = if x.is_finite() { x.clamp(-MOST, MOST) } else { 0.0 };
            }
        }
    }

    /// Whether there is anything in the step.
    pub fn is_loud(&self) -> bool {
        !self.step.iter().all(quiet)
    }

    /// The step as it goes into the rig.
    pub fn give(&mut self) -> Stereo {
        let gain = self.input.step(self.settings.input);
        let mut out = self.step;
        scale(&mut out, gain);
        for (peak, side) in self.peak.iter_mut().zip(&out) {
            *peak = side.iter().fold(*peak * self.fall, |p, x| p.max(x.abs()));
        }
        out
    }

    /// Volume and width of what comes out of the rig.
    pub fn finish(&mut self, out: &mut Stereo) {
        let side = self.side.step(self.settings.side);
        if side != (1.0, 1.0) {
            let step = (side.1 - side.0) / STEP as f32;
            let [l, r] = out;
            for (i, (l, r)) in l.iter_mut().zip(r).enumerate() {
                let half = 0.5 * (*l - *r);
                self.low += (half - self.low) * self.low_coef;
                let gain = side.0 + step * (i + 1) as f32 - 1.0;
                let more = gain * if gain > 0.0 { half - self.low } else { half };
                (*l, *r) = (*l + more, *r - more);
            }
        }
        scale(out, self.volume.step(self.settings.volume));
        for x in out.iter_mut().flatten().filter(|x| x.abs() > BENT) {
            let over = x.abs() / BENT - 1.0;
            *x = (BENT * (1.0 + over / (1.0 + over))).copysign(*x);
        }
    }

    pub fn reset(&mut self) {
        (self.input.now, self.volume.now, self.side.now) = (None, None, None);
        (self.low, self.peak) = (0.0, [0.0; 2]);
    }

    /// Forgets what it has collected too.
    pub fn clear(&mut self) {
        self.reset();
        self.step = [SILENCE; 2];
    }
}

fn scale(x: &mut Stereo, gain: (f32, f32)) {
    if gain != (1.0, 1.0) {
        for side in x {
            side.iter_mut().zip(crate::rig::line(gain)).for_each(|(x, gain)| *x *= gain);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Kind;

    fn line(changes: &[(usize, f32)]) -> Line {
        let mut values = params::defaults(Kind::Dubwise);
        changes.iter().for_each(|(i, v)| values[*i] = *v);
        Line::new(Kind::Dubwise, &values, 48_000.0)
    }

    #[test]
    fn as_it_starts_it_changes_no_bit() {
        let mut line = line(&[]);
        for step in 0..50 {
            let x: Stereo = std::array::from_fn(|c| std::array::from_fn(|i| ((step * 40 + i * (c + 3)) as f32 * 0.37).sin()));
            line.take(0, &x[0][..11], &x[1][..11]);
            line.take(11, &x[0][11..], &x[1][11..]);
            let mut y = line.give();
            line.finish(&mut y);
            assert_eq!(y, x);
        }
        assert!(line.peak.iter().all(|p| *p > 0.8));
    }

    #[test]
    fn what_is_no_sound_does_not_get_in() {
        let mut line = line(&[]);
        line.take(0, &[f32::NAN, f32::INFINITY, 1e30, -0.5], &[f32::NEG_INFINITY, 0.1, -1e30, f32::NAN]);
        let x = line.give();
        assert_eq!((&x[0][..4], &x[1][..4]), (&[0.0, 0.0, MOST, -0.5][..], &[0.0, 0.1, -MOST, 0.0][..]));
        let mut out = [[1e9; STEP], [-1e9; STEP]];
        line.finish(&mut out);
        assert!(out.iter().flatten().all(|x| x.abs() <= 2.0 * BENT));
    }

    #[test]
    fn width_moves_the_sides_and_leaves_the_lows_in_the_middle() {
        let (sr, wide) = (48_000.0f32, MASTER.at(master::WIDTH));
        let side = |width: f32, hz: f32| {
            let mut line = line(&[(wide, width)]);
            let mut most = 0.0f32;
            for step in 0..600 {
                let x: crate::rig::Mono = std::array::from_fn(|i| 0.5 * ((step * STEP + i) as f32 * hz / sr * std::f32::consts::TAU).sin());
                line.take(0, &x, &x.map(|x| -x));
                let mut y = line.give();
                line.finish(&mut y);
                if step > 300 {
                    most = (0..STEP).fold(most, |m, i| m.max(0.5 * (y[0][i] - y[1][i]).abs()));
                }
            }
            most
        };
        assert!(side(0.0, 1000.0) < 1e-3 && (side(0.5, 1000.0) - 0.5).abs() < 1e-3);
        assert!((side(1.0, 2000.0) - 1.0).abs() < 0.02 && side(1.0, 40.0) < 0.57, "{} {}", side(1.0, 2000.0), side(1.0, 40.0));
    }
}
