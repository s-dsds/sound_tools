//! Sound card output and MIDI input, for a program that plays in real time.
//!
//! * [`Output`]: opens a device and has a callback fill it, block by block, on a thread of its own.
//! * [`BlockTime`]: when a block starts, on a clock from which the jitter has been removed.
//! * [`MidiInput`]: listens to every MIDI device, also to those plugged in later.
//! * [`midi`]: events that carry the time they arrived, a queue to the audio thread that never
//!   waits, and the frame of a block at which each of them is played.
//!
//! Nothing in the public interface belongs to one system. The one backend so far is ALSA on Linux;
//! elsewhere everything answers with [`Error::Unavailable`].

mod block;
mod clock;
mod error;
mod format;
pub mod midi;
mod midi_input;
mod output;
mod pump;
mod queue;
mod schedule;
mod stats;

#[cfg(target_os = "linux")]
mod alsa;
#[cfg(target_os = "linux")]
use alsa as backend;

#[cfg(not(target_os = "linux"))]
mod absent;
#[cfg(not(target_os = "linux"))]
use absent as backend;

pub use block::Block;
pub use clock::{now_ns, BlockTime};
pub use error::Error;
pub use format::SampleFormat;
pub use midi::{frame_offset, midi_queue, MidiEvent, MidiReceiver, MidiSender, Source, SourceId};
pub use midi_input::{MidiInput, MidiInputConfig, Stamping};
pub use output::{output_devices, Negotiated, Output, OutputConfig, OutputDevice};
pub use schedule::{raise_like_audio, Scheduling};
pub use stats::{Load, Stats};
