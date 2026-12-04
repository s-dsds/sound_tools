//! Repeater: a stereo effect that keeps recording its input on a tape and, while a key is held,
//! repeats a slice of that tape at a rate the key chooses.
//!
//! Everything here is host- and UI-independent so it can be rendered offline and unit tested.
//!
//! * [`keys`]: repeat lengths, refresh and snap choices, and which key does what.
//! * [`engine`]: the tape, the reader and the per-repeat progressions.

pub mod engine;
pub mod keys;

pub use dsp_kit::scope::Scope;
pub use engine::{
    Controls, Engine, Source, Telemetry, Transport, MAX_LEVEL, MAX_PERIOD_SECONDS, MAX_SHUFFLE, MAX_SPEED, MAX_WINDOW_SECONDS,
    MIN_PERIOD_FRAMES, SCOPE_BUCKET_SECONDS, TAPE_SECONDS,
};
pub use keys::{key_hz, Layout, Role, DIVISIONS, MODIFIERS, RATE_KEYS, REFRESH, SNAPS};
