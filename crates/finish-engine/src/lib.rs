//! The end of a chain, for a bus or the whole mix, as one stereo effect: loud without grit.
//!
//! In this order: a gain; three bands, each held down where it is loud, lifted up where it is quiet, with
//! its own level and width; a bass that is the same on both sides; a clipper that cuts only the tips and
//! folds nothing back; a limiter that never lets the wave over its ceiling, not even between the samples; a
//! last gain. And the meters that say whether it is loud enough.
//!
//! * [`params`]: the table of parameters and [`Settings`], their values.
//! * [`Finish`]: the effect. Never allocates once made; what comes out does not depend on how the audio is
//!   cut into blocks.
//! * [`presets`]: the factory's settings.
//! * [`watch`]: what an editor may look at while it runs.
//! * [`bands`], [`clip`]: also hold the curves an editor draws.
//! * [`loudness`]: loudness of the last seconds, the loudest of them, and of all since the start.
//!
//! What a stage does not have to touch passes it bit by bit, only later: see [`Finish::latency`].

pub mod bands;
pub mod clip;
mod finish;
mod gaps;
mod glide;
mod limiter;
pub mod loudness;
mod middle;
mod mono;
pub mod params;
pub mod presets;
mod split;
pub mod watch;

pub use finish::Finish;
pub use params::Settings;
pub use presets::{presets, Preset};
pub use strip_engine::{db, gain};
pub use watch::{Telemetry, Watch};

/// Frames between two looks at the settings, counted by the effect itself so that blocks do not matter.
pub const GRID: usize = 16;

/// Left and right.
pub(crate) type Frame = [f64; 2];

/// Takes away what is too small to matter, or no number at all.
#[inline]
pub(crate) fn flush(v: &mut f64) {
    if !(v.is_finite() && v.abs() >= 1e-30) {
        *v = 0.0;
    }
}

/// A plain delay.
pub(crate) struct Late<T> {
    ring: Box<[T]>,
    at: usize,
}

impl<T: Copy + Default> Late<T> {
    pub fn new(frames: usize) -> Self {
        Self { ring: vec![T::default(); frames.max(1)].into(), at: 0 }
    }

    pub fn len(&self) -> usize {
        self.ring.len()
    }

    /// Takes the newest, gives the oldest.
    #[inline]
    pub fn next(&mut self, x: T) -> T {
        let old = std::mem::replace(&mut self.ring[self.at], x);
        self.at = if self.at + 1 == self.ring.len() { 0 } else { self.at + 1 };
        old
    }

    pub fn clear(&mut self) {
        self.ring.fill(T::default());
    }
}
