//! What an editor draws: the space as the settings make it, without any sound.

use crate::kind::{KINDS, STRETCHES};
use crate::lines::total;
use crate::params::*;
use crate::{gain, Settings};

/// One reflection: seconds after the sound, its level (0 to 1, the tail's start is 1), the side it is heard on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Reflection {
    pub at: f64,
    pub level: f64,
    pub side: usize,
}

/// The cloud of first reflections on both sides, after the pre-delay.
pub fn reflections(s: &Settings) -> Vec<Reflection> {
    let k = &KINDS[s.choice(TYPE)];
    let level = gain(k.early) * s.level(EARLY);
    let decay = s.decay();
    (0..2)
        .flat_map(|side| {
            k.taps(side, s.get(SIZE)).map(move |t| Reflection {
                at: t.at,
                level: level * t.shape.abs() * if s.on(GATE_ON) { 1.0 } else { decay.gains(t.at).mid },
                side,
            })
        })
        .collect()
}

/// Seconds of silence before the first of them.
pub fn wait(s: &Settings, bpm: f64) -> f64 {
    s.pre_delay(bpm) + KINDS[s.choice(TYPE)].wait * 1e-3
}

/// Seconds for a sound of this height to fall by 60 dB, as the losses in the lines make it.
pub fn seconds(s: &Settings, hz: f64) -> f64 {
    let round = total(s.choice(TYPE), s.get(SIZE), 48_000.0) / 16.0;
    s.decay().seconds(hz, round, 48_000.0)
}

/// How long the cloud lasts, seconds.
pub fn spread(s: &Settings) -> f64 {
    KINDS[s.choice(TYPE)].stretch(s.get(SIZE)) * STRETCHES as f64
}
