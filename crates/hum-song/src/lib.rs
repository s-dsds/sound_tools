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
//! Songs are changed through the functions on [`Song`] and [`Pattern`], which refuse with an [`EditError`] what would
//! break the song. [`Song::validate`] and [`Song::repair`] deal with songs from elsewhere. Cells and patterns have a
//! notation as text ([`Pattern::to_text`], [`Pattern::set_text`]), which is also how the song file holds them
//! ([`save`], [`load`]). [`describe`] puts a whole song on a page, and [`Builder`] makes one in a few lines.
//!
//! Nothing here plays or draws. Time is in beats (quarter notes) as `f64`, from the start of the song.

mod arrange;
mod aside;
mod base64;
mod build;
mod cable;
mod check;
mod check_ids;
mod curve;
mod describe;
mod edit_cables;
mod edit_lanes;
mod edit_machines;
mod edit_parts;
mod error;
mod file;
mod ids;
mod layout;
mod machine;
mod notation;
mod pattern;
mod pattern_edit;
mod pattern_text;
mod room;
mod sample;
mod serial;
mod solo;
mod song;
mod tidy;
mod tidy_rows;
mod unknown;

pub use arrange::{AudioClip, Clip, ClipContent, EnvTarget, Envelope, Lane, Marker, Point, Shape};
pub use aside::{set_aside, was_aside};
pub use build::Builder;
pub use cable::{Cable, CableKind, NoteRule, Transfer};
pub use check::{Problem, ProblemKind};
pub use curve::{add_point, move_point, remove_point, simplify, value_at};
pub use describe::{describe, describe_machine};
pub use edit_cables::Plug;
pub use edit_machines::MACRO_KNOBS;
pub use error::{Edit, EditError, PortSide};
pub use file::{from_text, load, missing_samples, sample_path, save, to_text, unfinished, FileError, Loaded, FILE_NAME};
pub use ids::{CableId, ClipId, EnvelopeId, LaneId, MachineId, PatternId, SampleId};
pub use machine::{Blob, Machine, MachineKind, MidiSource, Param, PluginRef, Ports, MASTER_TEMPO, MASTER_VOLUME};
pub use notation::{NotationError, TOP_KEY};
pub use pattern::{Column, Curve, Fx, Note, NoteCell, NoteColumn, ParamCell, ParamColumn, ParamTarget, Pattern, Shown, Track};
pub use pattern_edit::{Block, CellColumn, Cells, ColumnSpec, Place, Scope, TrackSpec};
pub use pattern_text::{TextForm, MAX_ROWS};
pub use sample::{Loop, LoopMode, Sample};
pub use song::{Instrument, Song, FORMAT};
pub use tidy::{places, BOX};
pub use unknown::Unknown;
