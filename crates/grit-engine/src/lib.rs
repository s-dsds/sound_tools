//! The sound of old samplers and converters, for anything. No plugin or UI code.
//!
//! A sound goes the way it went through the machine: input filter, a clock that takes samples, a
//! converter with few bits, a memory, a clock that plays the memory, steps, output filter. Pitch and
//! stretch happen in the memory, as they did there: by cycles that repeat or drop pieces.
//!
//! * [`Engine`]: the effect, live. Fixed delay of [`LATENCY`] frames, no allocation after `new`.
//! * [`render`]: a whole sample in, a whole sample out, with a stretch that changes the length. For a
//!   sample editor.
//! * [`Settings`]: every control, in the units a musician reads. [`factory_presets`] are such settings.
//! * [`models`]: what is known about each machine, with sources.
//! * [`quant`], [`kernel`], [`filter`], [`converter`], [`cycle`]: the parts.
//! * [`spectrum`]: a small Fourier transform, for drawing and for the tests.

pub mod converter;
pub mod cycle;
pub mod engine;
pub mod filter;
pub mod kernel;
pub mod models;
pub mod offline;
pub mod presets;
pub mod quant;
pub mod settings;
pub mod spectrum;

pub use engine::{Engine, Picture, Telemetry, PICTURE};
pub use kernel::LATENCY;
pub use models::{Model, MODELS};
pub use offline::{output_frames, render, Job};
pub use presets::{factory_presets, Preset};
pub use settings::{Filter, Settings};
