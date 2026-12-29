//! The way of a sound as a window draws it: from the same formulas as the sound itself.

use crate::config::Config;
use crate::params::{self, index, Values, LENGTH_BEATS};
use crate::shape::{self, Direction};

/// At one place of the way.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Point {
    /// How open the noise and the tone are, 0..=1, with the pulses.
    pub level: f32,
    /// The noise lies between these, Hz.
    pub low: f32,
    pub high: f32,
    /// Semitones of the tone over its key, with the alarm.
    pub tone: f32,
    /// The sub of a hit, Hz, and its level; 0 without one.
    pub sub: f32,
    pub sub_level: f32,
    /// The burst: how bright, and how loud.
    pub body: f32,
    pub body_level: f32,
}

/// Seconds of the whole picture.
pub fn seconds(values: &Values, bpm: f64) -> f64 {
    let config = Config::new(values, 48_000.0);
    if direction(values).is_timed() { length(values) * 60.0 / bpm } else { config.lasts().max(0.1) }
}

pub fn direction(values: &Values) -> Direction {
    Direction::ALL[index(values, params::DIRECTION).min(3)]
}

fn length(values: &Values) -> f64 {
    LENGTH_BEATS[index(values, params::LENGTH).min(LENGTH_BEATS.len() - 1)]
}

/// `count` places from the first to the last.
pub fn draw(values: &Values, bpm: f64, count: usize) -> Vec<Point> {
    let config = Config::new(values, 48_000.0);
    let (direction, length, all) = (direction(values), length(values), seconds(values, bpm));
    let last = count.saturating_sub(1).max(1) as f64;
    (0..count)
        .map(|i| {
            let part = i as f64 / last;
            let t = part * all;
            let place = config.place(direction, if direction.is_timed() { part } else { t / config.tail });
            let along = t * bpm / 60.0 - if direction.leads_up() { length } else { 0.0 };
            let left = if direction.is_timed() { length * (1.0 - part) } else { length };
            let beats = shape::pulse_beats(config.pulse_rate, config.rush, length, left);
            let pulse = shape::pulse((along / beats + 1e-9).rem_euclid(1.0), beats * 60.0 / bpm);
            let alarm = shape::alarm((along / config.alarm_beats + 1e-9).rem_euclid(1.0), config.alarm_glide);
            let mut point = Point {
                level: (place.level * (1.0 - config.pulse_depth * (1.0 - pulse))) as f32,
                low: place.noise_low as f32,
                high: place.noise_high as f32,
                tone: (place.rise + config.alarm * alarm) as f32,
                ..Point::default()
            };
            if direction.strikes() {
                let (t, tail) = if direction.leads_up() { (all - t, all) } else { (t, config.tail) };
                if config.sub > 0.0 {
                    point.sub = shape::sub_hz(config.sub_from, config.sub_to, config.fall, t) as f32;
                    point.sub_level = (config.sub * shape::sub_level(config.fall, t)) as f32;
                }
                if config.body > 0.0 {
                    point.body = shape::body_hz(config.body_hz.0, config.body_hz.1, t / tail) as f32;
                    point.body_level = (config.body * shape::dying(t / tail)) as f32;
                }
            }
            point
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::patch::Patch;

    #[test]
    fn a_riser_opens_and_a_hit_dies() {
        let up = draw(&Patch::init().values, 120.0, 100);
        assert!(up[99].level > 0.99 && up[0].level < 0.05 && up[99].high > up[0].high && up[99].tone == 24.0);
        let hit = Patch::init().pick("direction", "Hit").with("body_level", 1.0).with("sub_level", 1.0);
        let hit = draw(&hit.values, 120.0, 100);
        assert!(hit[0].body_level > 0.7 && hit[99].body_level < 1e-3 && hit[0].sub > 100.0 && hit[40].sub < 34.0);
        assert_eq!(seconds(&Patch::init().values, 120.0), 8.0);
    }
}
