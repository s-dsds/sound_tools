//! The tape machine: plays audio clips that lie on the timeline of a song.
//!
//! * [`tape`] makes the two sides: a [`TapeHandle`] for the main thread, which sets the list of [`Clip`]s, and the
//!   [`Tape`] itself, a [`plugin_host::Device`] for the audio thread.
//! * A clip plays a [`Sound`]. [`MemorySound`] holds all of it; a [`Streamer`] reads long files from disk ahead of
//!   time. [`open`] and [`open_raw`] choose by length.
//! * With [`Reading::Waiting`] a tape waits for the disk, so that a render is exact. [`Reading::Live`] never waits.
//!
//! **Time.** A clip begins at the frame nearest to its beat and ends at the frame nearest to its end, so that clips
//! that touch in beats touch in frames. Within a clip the sound runs at its own speed. The place in the sound is
//! worked out from whole frames since the clip's start, never added up, and counts what the rounding to frames took
//! away: a clip that is split in two still sounds as one.

mod clip;
mod clock;
mod handover;
mod kernel;
mod open;
mod pcm;
mod pool;
mod queue;
mod sound;
mod stream;
mod tape;
mod voice;

pub use clip::{turned_offset, Clip, MAX_SPEED};
pub use open::{open, open_raw, streams, STREAM_FROM_SECONDS};
pub use pcm::{Encoding, PcmLayout};
pub use sound::{silent, MemorySound, Reading, Sound};
pub use stream::{StreamedSound, Streamer};
pub use tape::{tape, Tape, TapeHandle, CLIPS_AT_ONCE};
