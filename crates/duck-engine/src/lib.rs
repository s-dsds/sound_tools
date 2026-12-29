//! Makes room for the kick, the same every time: a stereo effect that turns its input down along a drawn curve
//! whenever a drum begins in a second input (the key), on the beat of the song, or at every note it is played.
//!
//! Notes are the certain way: a distorted kick whose tail runs into the next one hides that from any ear.
//!
//! It answers where a hit *begins*, not how loud or how long it is: as long as a hit is over the threshold,
//! every duck has the same shape. Two bands go down by different amounts and come back in their own time.
//!
//! * [`params`]: the table of parameters and [`Settings`], their values.
//! * [`Duck`]: the effect. Never allocates once made; what comes out does not depend on how the audio is cut
//!   into blocks.
//! * [`curve`]: the shape of a duck, also for an editor to draw.
//! * [`presets`]: the factory's settings.
//! * [`watch`]: what an editor may look at while it runs.
//!
//! While no duck is active the sound is the same bit by bit, only later by [`Duck::latency`].

mod beat;
pub mod curve;
mod duck;
mod glide;
mod onset;
pub mod params;
pub mod presets;
mod split;
pub mod watch;

pub use duck::{Duck, Song};
pub use params::Settings;
pub use presets::{presets, Preset};
pub use watch::{Telemetry, Watch};

/// Frames between two looks at the settings, counted by the effect itself so that blocks do not matter.
/// The filters of `strip-engine` move on the same grid.
pub const GRID: usize = strip_engine::GRID;

/// Left and right.
pub(crate) type Frame = [f64; 2];
