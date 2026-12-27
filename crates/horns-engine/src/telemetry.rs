//! What the editor sees of the engine.

use crate::params::PLAYERS;

/// One player at one moment.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Glance {
    /// The key being played, as the instrument sounds it.
    pub key: Option<u8>,
    /// Semitones off that key: bends, vibrato.
    pub bend: f32,
    /// How hard the player blows, 0 to a little over 1.
    pub breath: f32,
    /// What comes out of the bell, falling back slowly.
    pub level: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Telemetry {
    pub players: [Glance; PLAYERS],
    pub peak: [f32; 2],
}
