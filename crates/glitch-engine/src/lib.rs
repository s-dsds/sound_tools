//! Glitch: a stereo effect for IDM, drill'n'bass and electro style mangling, played like an
//! instrument. 24 pads each hold one trick; a pad acts while it is held, and pads stack.
//!
//! * Tape tricks re-read the recent input from a tape: rolls, rushes, bouncing balls, half time,
//!   reverse, tape stop, stretch, shuffle, buzz. They are the Repeater engine with different
//!   settings.
//! * Rack tricks process what comes out of the tape, in a fixed chain: Pitch, Crush, Ring,
//!   Comb, Filter, Drive, Gate, Pan, Delay.
//! * Chaos fires pads on a beat grid from a seeded random function of the song position, so the
//!   same seed gives the same glitches at the same places on every playback.
//!
//! Everything here is host- and UI-independent so it can be rendered offline and unit tested.
//!
//! * [`pads`]: the tricks, their parameters and the factory bank.
//! * [`engine`]: which pads act, the tape, the rack and the mix.

mod chaos;
pub mod engine;
pub mod pads;
mod rack;

pub use engine::{Controls, Engine, Telemetry, Transport, MAX_BPM, MAX_LEVEL, MAX_SEED};
pub use pads::{
    factory, factory_bank, note_name, Bank, Kind, Pad, Shape, Spec, DIVISION_LABELS, FILTER_MODES, PADS, PAD_PARAMS,
    REFRESH_LABELS,
};
pub use rack::MAX_DELAY_SECONDS;
pub use repeater_engine::{Scope, DIVISIONS};
