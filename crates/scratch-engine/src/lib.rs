//! Vinyl scratch engine.
//!
//! Everything here is host- and UI-independent so it can be rendered offline and unit tested.
//!
//! * [`sample`]: decoded audio held in memory, plus a peak pyramid for drawing.
//! * [`interp`]: band-limited variable-speed reading (works at any speed, including reverse);
//!   lives in `dsp-kit`, re-exported here.
//! * [`curve`] / [`moves`]: the editable description of a scratch move and its compiled form.
//! * [`preview`]: what a move does under the current knobs, for drawing.
//! * [`engine`]: the record itself: motor, hand, moves, cues, fader.

pub mod curve;
pub mod engine;
#[cfg(feature = "decode")]
pub mod loader;
pub mod moves;
pub mod preview;
pub mod sample;

pub use dsp_kit::interp;

pub use curve::{Curve, Point, Shape};
pub use engine::{Controls, Engine, Program, Telemetry, MAX_CUES};
pub use moves::{factory_moves, CompiledMove, KeyMode, MoveDef};
pub use preview::{pass_seconds, preview, Preview};
pub use sample::{Peaks, SampleData};
