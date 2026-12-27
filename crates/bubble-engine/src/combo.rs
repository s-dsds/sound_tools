//! The transistor organ: twelve oscillators and their dividers, and the filters behind the tabs.
//!
//! One oscillator for each note of the top octave, and behind it a chain of flip-flops that halve
//! the frequency again and again. So octaves are locked to each other while the twelve notes drift
//! apart, and a vibrato that pulls the oscillators moves everything. A key switches the squares to
//! one busbar for each footage, and plain networks of resistors and capacitors make a round "flute"
//! or a thin bright "reed" of them. (The general plan is described at combo-organ.com, "How They
//! Work"; the curves of the two filters here are our own.)

use crate::params::TABS;
use std::f64::consts::TAU;

/// Tones there are, and the MIDI key of the lowest.
pub const TONES: usize = 96;
pub const LOWEST: i32 = 24;
/// The octave of the oscillators themselves; those under it are divided.
pub(crate) const TOP: usize = TONES - 12;

/// The ranks: the tab each belongs to, its semitones over the key, and its level.
pub(crate) const RANKS: [(usize, i32, f32); 7] =
    [(0, -12, 1.0), (1, 0, 1.0), (2, 12, 0.9), (3, 19, 0.6), (3, 24, 0.55), (3, 28, 0.35), (3, 36, 0.4)];
const _: () = assert!(RANKS[6].0 == TABS - 1);

/// The tone a key reaches `semitones` over it: past the ends of the dividers an octave back.
pub fn tone_of(key: u8, semitones: i32) -> usize {
    let mut tone = i32::from(key) - LOWEST + semitones;
    while tone < 0 {
        tone += 12;
    }
    while tone >= TONES as i32 {
        tone -= 12;
    }
    tone as usize
}

/// Pitch of a tone in Hz, in tune.
pub fn frequency(tone: usize) -> f64 {
    440.0 * ((tone as f64 + f64::from(LOWEST) - 69.0) / 12.0).exp2()
}

/// How far each oscillator is off after years, in cents at full drift.
pub(crate) const OFF: [f64; 12] = [3.1, -5.2, 6.4, -1.7, 4.6, -6.8, 1.2, -3.9, 7.0, -0.6, 5.3, -4.4];

/// Frames in one period of a table, and the shift that makes a phase of 32 bits a place in it.
pub(crate) const TABLE: usize = 2048;
const SHIFT: u32 = 32 - TABLE.trailing_zeros();

/// One period, and its first value again at the end.
pub(crate) type Table = [f32; TABLE + 1];

/// The value of a table at a phase: one turn is 2^32.
#[inline(always)]
pub(crate) fn read(table: &Table, phase: u32) -> f32 {
    let at = (phase >> SHIFT) as usize;
    let part = (phase & ((1 << SHIFT) - 1)) as f32 * (1.0 / (1u32 << SHIFT) as f32);
    let a = table[at];
    a + (table[at + 1] - a) * part
}

/// A period made of harmonics (number, level), not scaled.
pub(crate) fn table(harmonics: impl Iterator<Item = (usize, f64)>) -> Box<Table> {
    let sine: Vec<f64> = (0..TABLE).map(|i| (TAU * i as f64 / TABLE as f64).sin()).collect();
    let mut sum = vec![0.0f64; TABLE + 1];
    for (n, level) in harmonics {
        for (i, s) in sum.iter_mut().enumerate() {
            *s += level * sine[(n * i) % TABLE];
        }
    }
    let mut out = Box::new([0.0f32; TABLE + 1]);
    for (o, s) in out.iter_mut().zip(sum) {
        *o = s as f32;
    }
    out
}

/// There are two tables for every octave, from this pitch up.
const FIRST_HZ: f64 = 24.0;
const GROUPS: usize = 20;

/// The two voicings at every pitch, without a harmonic that would fold back.
pub(crate) struct Voicing {
    pub flute: Vec<Box<Table>>,
    pub reed: Vec<Box<Table>>,
}

/// Which tables a tone of this pitch plays.
pub(crate) fn group_of(hz: f64) -> usize {
    (2.0 * (hz / FIRST_HZ).max(1.0).log2()).floor().min(GROUPS as f64 - 1.0) as usize
}

impl Voicing {
    pub fn new(sr: f64) -> Self {
        let group = |g: usize| {
            let highest = FIRST_HZ * (0.5 * (g + 1) as f64).exp2();
            let middle = FIRST_HZ * (0.5 * (g as f64 + 0.5)).exp2();
            let count = ((18_000f64.min(0.46 * sr) / highest) as usize).clamp(1, 300);
            (middle, count)
        };
        let scaled = |g: usize, level: &dyn Fn(usize, f64) -> f64, rms: f64| {
            let (hz, count) = group(g);
            let all: Vec<(usize, f64)> = (1..=count).map(|n| (n, level(n, hz * n as f64))).collect();
            let power: f64 = all.iter().map(|(_, l)| 0.5 * l * l).sum();
            table(all.into_iter().map(|(n, l)| (n, l * rms / power.sqrt())))
        };
        // A square through a filter that is set for every octave: little but the first harmonic.
        let flute = |n: usize, _: f64| if n % 2 == 1 { 1.0 / n as f64 / (1.0 + (n as f64 / 1.7).powi(2)) } else { 0.0 };
        // Squares an octave apart make a staircase; its lows are taken out, and it is peaked.
        let reed = |n: usize, hz: f64| {
            let steps = if n % 2 == 1 { 1.0 } else { 0.75 } / n as f64;
            let thin = hz / hz.hypot(260.0);
            let peak = 1.0 + 1.7 * (-(hz / 2100.0).log2().powi(2) / 0.7).exp();
            steps * thin * peak / (1.0 + (hz / 7500.0).powi(2))
        };
        Self {
            flute: (0..GROUPS).map(|g| scaled(g, &flute, 0.60)).collect(),
            reed: (0..GROUPS).map(|g| scaled(g, &reed, 0.50)).collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn past_the_ends_of_the_dividers_a_key_plays_an_octave_back() {
        assert_eq!(tone_of(36, -12), 0);
        assert_eq!(tone_of(35, -12), 11, "there is no 16' under the lowest C");
        assert_eq!(tone_of(96, 36), tone_of(96, 12), "two octaves back at the top");
        assert!((frequency(tone_of(69, 0)) - 440.0).abs() < 1e-9);
        for key in 0..128 {
            assert!(RANKS.iter().all(|r| tone_of(key, r.1) < TONES));
        }
    }

    #[test]
    fn a_table_reads_as_the_wave_it_was_made_from() {
        let t = table([(1, 1.0), (3, 0.5)].into_iter());
        for i in 0..1000u32 {
            let phase = i.wrapping_mul(0x1234_567);
            let turn = f64::from(phase) / 4_294_967_296.0;
            let wave = (TAU * turn).sin() + 0.5 * (3.0 * TAU * turn).sin();
            assert!((f64::from(read(&t, phase)) - wave).abs() < 2e-5);
        }
    }
}
