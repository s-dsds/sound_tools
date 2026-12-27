//! Layers: a sampler instrument in the tracker tradition, with layers. No plugin or window code.
//!
//! * [`instrument`]: what an instrument is: layers of samples with key and velocity ranges, loops,
//!   slices, gain into a clipper; plain types with serde.
//! * [`envelope`], [`filter`], [`raw`], [`generate`]: its parts, and the sounds that need no file.
//! * [`params`]: the automatable parameters on top of it.
//! * [`state`]: all of that as the JSON the plugin saves and loads.
//! * [`load`] (feature `decode`): from an instrument to a [`Program`], which has the sounds too.
//! * [`engine`]: plays a program: notes in, eight stereo outputs out.
//! * [`presets`]: instruments made of the built-in sounds.
//!
//! ```
//! use layers_engine::{Engine, Instrument, Layer, Note, Program, Wave};
//! use std::sync::Arc;
//!
//! let instrument = Instrument::of(Layer { gain: 24.0, ..Layer::wave(Wave::Kick) });
//! let samples = vec![Some(Arc::new(Wave::Kick.make()))];
//! let mut engine = Engine::new(48_000.0, 256);
//! drop(engine.set_program(Arc::new(Program::new(instrument, samples))));
//! engine.note_on(Note { key: 36, channel: 0, id: 1 }, 1.0);
//! engine.process(256);
//! let (left, _right) = engine.output(0);
//! assert!(left[..256].iter().any(|v| v.abs() > 0.5));
//! ```

pub mod engine;
pub mod envelope;
pub mod filter;
pub mod generate;
pub mod instrument;
#[cfg(feature = "decode")]
pub mod load;
pub mod params;
pub mod playhead;
pub mod presets;
pub mod raw;
pub mod reader;
pub mod shaper;
pub mod state;
mod voice;

pub use engine::{Engine, Target, Telemetry, HEADS, VOICES};
pub use envelope::{Adsr, Envelope, Envelopes, Point, Unit};
pub use filter::{Filter, FilterKind};
pub use generate::Wave;
pub use instrument::{Clip, Instrument, Layer, Loop, LoopMode, Pick, Quality, Slices, Source, Stretch, Trigger, LAYERS, OUTPUTS};
pub use params::{Controls, Mono, NewNote, Param, Scope, PARAMS};
pub use raw::RawFormat;
pub use state::State;
pub use voice::{Expression, Note, Program, CUT_TIME};
