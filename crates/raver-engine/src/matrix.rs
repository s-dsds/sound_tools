//! Modulation: what can move, what it can move, and how far.

use crate::params::{self, slot, Values, SLOTS};

pub const SOURCES: [&str; 12] = [
    "None", "Filter env", "Free env", "LFO 1", "LFO 2", "Velocity", "Key", "Wheel", "Pressure", "Random", "Amp env", "Brightness",
];
pub const TARGETS: [&str; 22] = [
    "None", "Pitch", "Osc 1 pitch", "Osc 2 pitch", "Osc 3 pitch", "Osc 1 width", "Osc 2 width", "Osc 3 width", "Osc 1 level",
    "Osc 2 level", "Osc 3 level", "Sub level", "Bend 1 by 2", "Ring", "Detune", "Cutoff", "Resonance", "Filter drive", "Distortion",
    "Volume", "Pan", "LFO 1 speed",
];

/// Indices into [`SOURCES`].
pub mod source {
    pub const NONE: usize = 0;
    pub const FILTER_ENV: usize = 1;
    pub const FREE_ENV: usize = 2;
    pub const LFO1: usize = 3;
    pub const LFO2: usize = 4;
    pub const VELOCITY: usize = 5;
    pub const KEY: usize = 6;
    pub const WHEEL: usize = 7;
    pub const PRESSURE: usize = 8;
    pub const RANDOM: usize = 9;
    pub const AMP_ENV: usize = 10;
    pub const BRIGHTNESS: usize = 11;
}

/// Indices into [`TARGETS`].
pub mod target {
    pub const NONE: usize = 0;
    pub const PITCH: usize = 1;
    /// The first of three oscillators, for the pitch, the width and the level.
    pub const OSC_PITCH: usize = 2;
    pub const OSC_WIDTH: usize = 5;
    pub const OSC_LEVEL: usize = 8;
    pub const SUB_LEVEL: usize = 11;
    pub const FM: usize = 12;
    pub const RING: usize = 13;
    pub const DETUNE: usize = 14;
    pub const CUTOFF: usize = 15;
    pub const RESO: usize = 16;
    pub const FILTER_DRIVE: usize = 17;
    pub const DIST: usize = 18;
    pub const VOLUME: usize = 19;
    pub const PAN: usize = 20;
    pub const LFO1_SPEED: usize = 21;
}

/// How far the whole amount moves a target, in the target's own unit, and that unit.
pub fn range(target: usize) -> (f32, &'static str) {
    match target {
        1..=4 => (48.0, "st"),
        target::DETUNE => (100.0, "ct"),
        target::CUTOFF => (8.0, "oct"),
        target::DIST => (48.0, "dB"),
        target::LFO1_SPEED => (5.0, "oct"),
        _ => (100.0, "%"),
    }
}

/// How far `amount` moves `target`, in the target's own unit (1 is 100 %). Pitch moves by the
/// square of the amount, so that a vibrato can be set as easily as a siren.
pub fn depth(target: usize, amount: f32) -> f32 {
    match (target, range(target)) {
        (1..=4, (most, _)) => most * amount * amount.abs(),
        (_, (_, "%")) => amount,
        (_, (most, _)) => most * amount,
    }
}

/// The amount that moves a pitch by `semitones`: the other way round.
pub fn pitch_amount(semitones: f32) -> f32 {
    (semitones.abs() / 48.0).sqrt().copysign(semitones)
}

pub type Sums = [f32; TARGETS.len()];

/// Adds up what every connection does to every target.
pub fn sum(values: &Values, sources: &[f32; SOURCES.len()]) -> Sums {
    let mut sums = [0.0; TARGETS.len()];
    for n in 0..SLOTS {
        let at = params::slot(n);
        let (source, target) = (params::index(values, at + slot::SOURCE), params::index(values, at + slot::TARGET));
        if source == source::NONE || target == target::NONE {
            continue;
        }
        let via = params::index(values, at + slot::VIA);
        let scale = if via == source::NONE { 1.0 } else { sources.get(via).copied().unwrap_or(0.0) };
        if let (Some(sum), Some(moved)) = (sums.get_mut(target), sources.get(source)) {
            *sum += moved * scale * depth(target, values[at + slot::AMOUNT]);
        }
    }
    sums
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_indices_point_at_their_names() {
        assert_eq!((SOURCES[source::LFO2], SOURCES[source::BRIGHTNESS], SOURCES[source::AMP_ENV]), ("LFO 2", "Brightness", "Amp env"));
        assert_eq!((TARGETS[target::OSC_WIDTH], TARGETS[target::OSC_LEVEL + 2], TARGETS[target::FM]), ("Osc 1 width", "Osc 3 level", "Bend 1 by 2"));
        assert_eq!((TARGETS[target::CUTOFF], TARGETS[target::DIST], TARGETS[target::LFO1_SPEED]), ("Cutoff", "Distortion", "LFO 1 speed"));
    }

    #[test]
    fn connections_add_up_and_the_second_source_scales() {
        let mut v = params::defaults();
        let mut connect = |n: usize, source: usize, target: usize, amount: f32, via: usize| {
            let at = params::slot(n);
            v[at..at + 4].copy_from_slice(&[source as f32, target as f32, amount, via as f32]);
        };
        connect(0, source::LFO1, target::CUTOFF, 0.5, 0);
        connect(1, source::VELOCITY, target::CUTOFF, 0.25, source::WHEEL);
        connect(7, source::LFO1, target::PITCH, pitch_amount(-2.0), 0);
        connect(3, source::LFO1, target::NONE, 1.0, 0);
        let mut s = [0.0; SOURCES.len()];
        s[source::LFO1] = -1.0;
        s[source::VELOCITY] = 1.0;
        s[source::WHEEL] = 0.5;
        let sums = sum(&v, &s);
        assert_eq!(sums[target::CUTOFF], -4.0 + 0.5 * 2.0);
        assert!((sums[target::PITCH] - 2.0).abs() < 1e-5);
        assert_eq!(sums[target::NONE], 0.0);
    }
}
