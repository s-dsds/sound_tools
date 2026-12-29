//! How things move from the start of a note, as plain functions of time in seconds: for the voices
//! and for drawing.

use std::f64::consts::PI;

/// The two falls to the note: semitones over it at the start, seconds. Both truly end, so that what
/// follows is in tune; an exponential never quite gets there.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Drops {
    pub fast: (f64, f64),
    pub slow: (f64, f64),
}

impl Drops {
    /// Seconds until both are over.
    pub fn end(&self) -> f64 {
        let time = |(semitones, time): (f64, f64)| if semitones > 0.0 { time } else { 0.0 };
        time(self.fast).max(time(self.slow))
    }

    /// Semitones over the note after `t` seconds.
    pub fn at(&self, t: f64) -> f64 {
        let fall = |(semitones, time): (f64, f64), power: f64| {
            if t < time { semitones * (1.0 - t / time).powf(power) } else { 0.0 }
        };
        fall(self.fast, 3.0) + fall(self.slow, 2.3)
    }
}

/// From 0 to 1 while `u` goes from 0 to 1, level at both ends.
pub fn smooth(u: f64) -> f64 {
    let u = u.clamp(0.0, 1.0);
    u * u * (3.0 - 2.0 * u)
}

/// The same as half a turn of a cosine.
pub fn round(u: f64) -> f64 {
    0.5 - 0.5 * (PI * u.clamp(0.0, 1.0)).cos()
}

/// Seconds the punch takes to hand over to the tail.
pub const HAND_OVER: f64 = 0.03;
/// What of the sine reaches the tail while the punch lasts, so that its stages are in motion.
pub const FEED: f64 = 0.4;

/// 1 while the punch lasts, then down to 0.
pub fn punch(t: f64, length: f64) -> f64 {
    1.0 - round((t - length) / HAND_OVER)
}

/// How far a punch takes the place of the tail: one turned right down leaves no hole before it.
pub fn share(level: f64) -> f64 {
    (level / 0.3).min(1.0)
}

/// The rise of a reverse bass.
pub fn swell(t: f64, time: f64) -> f64 {
    if t >= time { 1.0 } else { (t / time) * (t / time) }
}

/// Where the scream is after `t` seconds, in Hz.
pub fn scream(t: f64, from: f64, to: f64, time: f64) -> f64 {
    from * (to / from).powf(smooth(t / time))
}

/// Seconds an edge of the chopped tail takes.
pub const EDGE: f64 = 0.0015;

/// The gate `t` seconds into a piece of `length`: open for the first half, shut for the second.
pub fn gate(t: f64, length: f64) -> f64 {
    let shut = round((t - 0.5 * length) / EDGE);
    1.0 - shut * (1.0 - round((t - length + EDGE) / EDGE))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_falls_end_on_the_note() {
        let drops = Drops { fast: (36.0, 0.022), slow: (14.0, 0.07) };
        assert_eq!(drops.at(0.0), 50.0);
        assert!((0..70).all(|ms| drops.at(f64::from(ms) / 1000.0) > drops.at(f64::from(ms + 1) / 1000.0)));
        assert_eq!(drops.at(0.07), 0.0);
        assert_eq!(drops.at(9.0), 0.0);
    }

    #[test]
    fn punch_and_gate_go_from_all_to_nothing() {
        assert_eq!((punch(0.0, 0.075), punch(0.075, 0.075), punch(0.2, 0.075)), (1.0, 1.0, 0.0));
        assert!((punch(0.09, 0.075) - 0.5).abs() < 1e-9);
        assert_eq!((gate(0.0, 0.1), gate(0.049, 0.1), gate(0.06, 0.1), gate(0.098, 0.1)), (1.0, 1.0, 0.0, 0.0));
        assert!(gate(0.0999, 0.1) > 0.95, "open again when the next piece begins");
    }
}
