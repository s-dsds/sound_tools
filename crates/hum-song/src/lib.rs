//! The song of Hum, as plain data.
//!
//! A [`Song`] is a value. Its large parts (machines, patterns, lanes, samples) sit behind `Arc`, so a copy of a
//! song is cheap and shares everything that did not change. An edit copies the song, changes the copy (through
//! `Arc::make_mut` on the parts it touches) and keeps the old one for undo. The engine compares two songs part by
//! part with `Arc::ptr_eq` and rebuilds only what changed.
//!
//! * [`Machine`] and [`Cable`]: the modular side. Machines are boxes with ports; cables carry sound, notes or a
//!   control value from one to another, and each kind of cable has its own rule on it (gain, a note rule, a
//!   transfer curve).
//! * [`Pattern`]: rows of cells in tracks. A track holds note columns and parameter columns, and a pattern may hold
//!   tracks for any number of machines.
//! * [`Lane`], [`Clip`] and [`Envelope`]: the arrangement, in beats. The tracker's sequence view and the horizontal
//!   timeline both show these.
//! * [`Sample`]: a sound file of the song's pool.
//!
//! Nothing here plays or draws. Time is in beats (quarter notes) as `f64`, from the start of the song.

mod arrange;
mod cable;
mod ids;
mod machine;
mod pattern;
mod sample;
mod song;

pub use arrange::{AudioClip, Clip, ClipContent, EnvTarget, Envelope, Lane, Marker, Point, Shape};
pub use cable::{Cable, CableKind, NoteRule, Transfer};
pub use ids::{CableId, ClipId, EnvelopeId, LaneId, MachineId, PatternId, SampleId};
pub use machine::{Blob, Machine, MachineKind, MidiSource, Param, PluginRef, Ports, MASTER_TEMPO, MASTER_VOLUME};
pub use pattern::{Column, Curve, Fx, Note, NoteCell, NoteColumn, ParamCell, ParamColumn, ParamTarget, Pattern, Shown, Track};
pub use sample::{Loop, LoopMode, Sample};
pub use song::{Instrument, Song, FORMAT};
