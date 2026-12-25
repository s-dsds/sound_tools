//! Wavetables and the oscillator that plays them. Contract: docs/design/growl.md, "wavetable".
//!
//! * [`Wavetable`]: up to 256 frames, each kept as a ladder of band-limited copies.
//! * [`factory`]: built-in tables, all made from formulas.
//! * [`import`]: turns recordings and wavetable files into frames.
//! * [`Osc`]: plays a table with unison, warps and FM. Never allocates.

pub mod import;

mod factory;
mod fft;
mod osc;
mod quick;
mod table;
mod warp;

pub use factory::{factory, factory_tables, FactoryTable};
pub use osc::{FmMode, Osc, OscTarget, MAX_BLOCK, MAX_UNISON};
pub use table::{Wavetable, FRAME, MAX_FRAMES};
pub use warp::Warp;

#[cfg(test)]
mod osc_tests;
