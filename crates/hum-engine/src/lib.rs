//! The engine of Hum: plays a song with its plugins, for the program and into files.
//!
//! ```no_run
//! use hum_engine::{Engine, Plugins};
//! use hum_link::{Link, Point, Render, RunUp};
//! # let song = std::sync::Arc::new(hum_song::Song::new());
//! let mut engine = Engine::new(Plugins::default(), 48_000);
//! let what = Render {
//!     song, pattern: None, from: 0.0, run_up: RunUp::None, to: 16.0, tail: 2.0, point: Point::Master,
//!     sample_rate: 48_000, file: Some("song.wav".into()), bits: 24, keep: false,
//! };
//! let rendered = engine.render(&what, &mut |share| { println!("{share}"); true })?;
//! println!("{} frames, {} LUFS", rendered.frames, rendered.loudness);
//! # Ok::<(), String>(())
//! ```
//!
//! [`Engine`] is what the main thread has. Inside, a rack holds the main thread's side of the song that plays: it
//! compares each song with the one before and does what differs. [`Playback`] is the other side, and the only thing that
//! an audio thread touches; orders go to it, and worn-out things come back, through rings that never wait. A render has
//! a rack and a playback of its own.
//!
//! Plugins may be late: [`Engine::latency`] says how many frames after the song's place its sound comes out. All that is
//! heard together is late by the same amount, and a render has it taken off.
//!
//! **A program that plays live** opens a sound card with [`Link::open_output`](hum_link::Link::open_output), and calls
//! [`Link::happened`](hum_link::Link::happened) about once per frame: that also serves the plugins and their windows, and
//! notices when the card is gone. The card's thread has the playback until the card is closed. MIDI devices are listened
//! to from [`Engine::open_midi`] on.
//!
//! Something else than a card can play as well: it takes the playback with [`Engine::hand_out`], calls
//! [`Playback::process`] where it needs the sound, and brings it back for [`Engine::take_back`].

mod background;
mod card;
mod cores;
mod devices;
mod editors;
mod engine;
mod finder;
mod gain;
mod hosted;
mod late;
mod loudness;
mod heard;
mod midi;
mod moved;
mod orders;
mod playback;
mod plumbing;
mod pool;
mod rack;
mod recorder;
mod render;
mod ring;
mod songs;
mod stereo;
mod tapes;
mod values;
mod voices;
mod wiring;
mod world;

pub use engine::Engine;
pub use finder::Plugins;
pub use playback::Playback;
