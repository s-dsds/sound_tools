//! DSP building blocks shared by the instruments and effects. No plugin or UI code, no
//! dependencies.
//!
//! * [`interp`]: band-limited variable-speed reading (works at any speed, including reverse).
//! * [`tape`]: a stereo ring recorder addressed by absolute frame position.
//! * [`scope`]: a lock-free min/max history of what was recorded, for drawing.
//! * [`rates`]: note lengths in beats, with their names.
//! * [`smooth`]: one-pole smoothing.
//! * [`delay`]: a delay line with fractional reads and a free clear.
//! * [`filter`]: state-variable filter, one-pole, DC blocker.
//! * [`clip`]: the clean clipper: curves that hardly fold back.
//! * [`fine_clip`]: the same for chains of drives.
//! * [`oversample`]: up to a multiple of the rate and down again.
//! * [`spec`]: parameter descriptions (range, default, display) for generic editors.

pub mod clip;
pub mod delay;
pub mod filter;
pub mod fine_clip;
pub mod interp;
pub mod oversample;
pub mod rates;
pub mod scope;
pub mod smooth;
pub mod spec;
pub mod tape;
