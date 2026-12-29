//! How things move along the way of a sound. Pure functions, so that a window draws what is heard.

use crate::params::{LENGTH_BEATS, RATE_BEATS};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Direction {
    #[default]
    Up,
    Down,
    /// From full to nothing, in seconds.
    Hit,
    /// The same, mirrored inside the length.
    Backwards,
}

impl Direction {
    pub const ALL: [Direction; 4] = [Direction::Up, Direction::Down, Direction::Hit, Direction::Backwards];

    /// Whether it lasts so many beats.
    pub fn is_timed(self) -> bool {
        self != Direction::Hit
    }

    /// Whether it has the parts of an impact.
    pub fn strikes(self) -> bool {
        matches!(self, Direction::Hit | Direction::Backwards)
    }

    /// Whether what matters is its end.
    pub fn leads_up(self) -> bool {
        matches!(self, Direction::Up | Direction::Backwards)
    }
}

/// From 0 to 1 with no corner at either end.
pub fn smooth(u: f64) -> f64 {
    let u = u.clamp(0.0, 1.0);
    0.5 - 0.5 * (std::f64::consts::PI * u).cos()
}

/// 0 to 1, bent: with `curve` over nothing it is late, under nothing early.
pub fn bend(u: f64, curve: f64) -> f64 {
    let u = u.clamp(0.0, 1.0);
    if curve == 0.0 { u } else { u.powf(4f64.powf(curve)) }
}

/// How full the sound is after `u` of its way.
pub fn fullness(direction: Direction, u: f64, curve: f64) -> f64 {
    bend(if direction.leads_up() { u } else { 1.0 - u }, curve)
}

/// The level of a hit after `u` of its tail: 60 dB down in a straight line, and the last tenth to nothing.
pub fn dying(u: f64) -> f64 {
    if u >= 1.0 { 0.0 } else { 10f64.powf(-3.0 * u.max(0.0)) * smooth((1.0 - u) / 0.1) }
}

/// Between two frequencies, in even steps for the ear.
pub fn between(from: f64, to: f64, p: f64) -> f64 {
    from * (to / from).powf(p)
}

/// The sub of a hit: its frequency after `t` seconds.
pub fn sub_hz(from: f64, to: f64, fall: f64, t: f64) -> f64 {
    between(to, from, (-4.6 * t.max(0.0) / fall).exp())
}

/// How much longer than its fall the sub sounds.
pub const SUB_STAYS: f64 = 1.6;

/// Its level.
pub fn sub_level(fall: f64, t: f64) -> f64 {
    (1.0 - t.max(0.0) / (SUB_STAYS * fall)).max(0.0).powi(2)
}

/// The cut of the burst after `u` of the tail: the highs go first.
pub fn body_hz(dark: f64, bright: f64, u: f64) -> f64 {
    between(dark, bright, (1.0 - u.clamp(0.0, 1.0)).powi(3))
}

/// The length of one pulse in beats, `left` beats before the end of `length`. A rush has four sorts of
/// pulse in the last quarter, each for as long as the others and at least twice.
pub fn pulse_beats(rate: usize, rush: bool, length: f64, left: f64) -> f64 {
    let base = RATE_BEATS[rate.min(RATE_BEATS.len() - 1)];
    let section = length / 16.0;
    if !rush || left > 4.0 * section {
        return base;
    }
    let nth = 3 - ((left / section) as i32).clamp(0, 3);
    let beats = 0.5f64.powi(nth);
    // A short way has no room for the long ones.
    if beats > 0.5 * section { (0.5 * section).clamp(0.125, beats) } else { beats }
}

/// How open a pulse is after `part` of its `seconds`, 0..=1. It opens at once and is shut for the last tenth.
pub fn pulse(part: f64, seconds: f64) -> f64 {
    let open = smooth(part * seconds / 0.003);
    open * (1.0 - smooth((part - 0.45) / 0.45))
}

/// The second pitch, 0 to 1, after `part` of there and back.
pub fn alarm(part: f64, glide: f64) -> f64 {
    let jump = if part < 0.5 { 0.0 } else { 1.0 };
    let wail = 0.5 - 0.5 * (std::f64::consts::TAU * part).cos();
    jump + glide * (wail - jump)
}

/// Where a note that begins at `beat` ends. With `land`, one that begins a hair off a sixteenth ends as if it
/// had begun there; short ones and those off on purpose do not.
pub fn end_beat(beat: f64, length: usize, land: bool) -> f64 {
    let length = LENGTH_BEATS[length.min(LENGTH_BEATS.len() - 1)];
    let grid = (4.0 * beat).round() / 4.0;
    let start = if land && length >= 1.0 && (grid - beat).abs() < 0.06 { grid } else { beat };
    start + length
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_rush_has_quarters_eighths_sixteenths_and_thirty_seconds_in_its_last_quarter() {
        let of = |left: f64| pulse_beats(2, true, 32.0, left);
        assert_eq!([of(20.0), of(7.9), of(5.9), of(3.9), of(1.9), of(0.0)], [1.0, 1.0, 0.5, 0.25, 0.125, 0.125]);
        assert_eq!(pulse_beats(4, false, 32.0, 1.0), 0.5);
        for (length, left) in [(4.0, 0.9), (1.0, 0.2), (0.25, 0.01), (16.0, 3.9)] {
            assert!((0.125..=0.5).contains(&pulse_beats(2, true, length, left)), "{length}, {left}");
        }
    }

    #[test]
    fn a_note_a_hair_off_the_grid_ends_on_it_and_one_off_on_purpose_does_not() {
        assert_eq!(end_beat(16.02, 9, true), 32.0);
        assert_eq!(end_beat(15.97, 9, true), 32.0);
        assert!((end_beat(16.02, 9, false) - 32.02).abs() < 1e-9);
        assert!((end_beat(16.0 + 1.0 / 3.0, 3, true) - 18.0 - 1.0 / 3.0).abs() < 1e-9);
        assert_eq!(end_beat(16.125, 3, true), 18.125);
        assert!((end_beat(16.02, 0, true) - 16.27).abs() < 1e-9);
    }

    #[test]
    fn everything_begins_and_ends_where_it_should() {
        for curve in [-1.0, 0.0, 0.4, 1.0] {
            assert_eq!((fullness(Direction::Up, 0.0, curve), fullness(Direction::Up, 1.0, curve)), (0.0, 1.0));
            assert_eq!((fullness(Direction::Down, 0.0, curve), fullness(Direction::Down, 1.0, curve)), (1.0, 0.0));
        }
        assert!(bend(0.5, 0.5) < 0.5 && bend(0.5, -0.5) > 0.5);
        assert_eq!((dying(0.0), dying(1.0), sub_level(1.0, 1.6)), (1.0, 0.0, 0.0));
        assert!((sub_hz(110.0, 32.0, 0.8, 0.0) - 110.0).abs() < 1e-9 && (sub_hz(110.0, 32.0, 0.8, 0.8) / 32.0 - 1.0).abs() < 0.013);
        assert_eq!((pulse(0.0, 0.4), pulse(0.2, 0.4), pulse(0.95, 0.4)), (0.0, 1.0, 0.0));
    }
}
