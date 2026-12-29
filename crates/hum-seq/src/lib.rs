//! The sequencer of Hum: a song in, timed events for machines out.
//!
//! * [`Plan`] is what the audio thread needs of a [`Song`](hum_song::Song). It is made on another thread after every
//!   edit, with [`Plan::compile`].
//! * [`Player`] plays it, a [`Segment`] at a time, on the audio thread.
//! * [`Sink`] takes the events.
//!
//! It makes no sound and knows no plugins. `docs/design/hum.md` says how a song plays; what the player adds to that:
//!
//! * **Clips that touch.** If a pattern clip begins on a lane where another ends, the notes that still sound go on, and
//!   the column at the same place in the new clip has them: its next note ends them. If both clips play the same
//!   pattern the column also keeps its memory. A clip that nothing follows releases its notes where it ends.
//! * **Starting in the middle.** With an [`Arrival`] the song goes on as if it had been played up to there: the notes that
//!   are held begin again, and parameters, tempo and columns are as they were left. Without one (a loop's start, a clip
//!   with a first row, [`Player::seek`]) notes that began earlier are not played; envelopes, curves and parameter columns
//!   are set to what they have there, a column if a value stands above in the same pass of the pattern or it is a later pass.
//! * **Muted and solo.** A muted lane's envelopes rest too. Those of a lane that is not solo go on, because the lanes
//!   that are solo may hang on them. A curve belongs to its pattern and not to a track: muting tracks does not stop it.
//! * **Volume of the volume column alone** is measured like the velocity: `40` sets a note to the level that a note
//!   struck with `40` has, and the expression is that relative to its velocity.
//!
//! The effect commands are described at the head of `effects.rs`.

mod chase;
mod clock;
mod cursor;
mod effects;
mod overhang;
mod plan;
mod player;
mod score;
mod state;
mod strip;
mod swap;

pub use chase::Arrival;
pub use hum_song::{CableId, MachineId, ParamTarget};
pub use overhang::{overhangs, Overhang};
pub use plan::Plan;
pub use player::{Player, Segment};
pub use plugin_host::{Event, EventKind, Expression, LoopRange, NoteAddress, Transport};
pub use state::{MAX_COLUMNS, MAX_ENVELOPES, MAX_LINES, MAX_MOVED};
pub use strip::LAST_NOTE_ID;

/// Takes what the player sends, on the audio thread.
///
/// Within a segment the events of one machine come in the order of their frames, at one frame parameters before notes.
/// What is sent between two segments has frame 0 and comes before the events of the next one.
pub trait Sink {
    fn event(&mut self, machine: MachineId, event: Event);

    /// An envelope moves the gain of an audio cable. Linear: 1 is unity.
    fn cable_gain(&mut self, cable: CableId, frame: u32, gain: f32) {
        let _ = (cable, frame, gain);
    }
}

/// The linear gain of an envelope's value on an audio cable: 0 is silence, 0.5 unity, 1 four times (+12 dB).
pub fn cable_gain(value: f64) -> f64 {
    4.0 * value * value
}
