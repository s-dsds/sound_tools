//! The engine of Hum: plays a song with its plugins, for the program and into files.
//!
//! ```no_run
//! use hum_engine::{Engine, Plugins};
//! use hum_link::{Link, Point, Render};
//! # let song = std::sync::Arc::new(hum_song::Song::new());
//! let mut engine = Engine::new(Plugins::default(), 48_000);
//! let what = Render {
//!     song, pattern: None, from: 0.0, to: 16.0, tail: 2.0, point: Point::Master,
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
//! **Whoever connects a sound card** takes the playback with [`Engine::hand_out`], calls [`Playback::process`] in the
//! card's callback, and brings it back to the main thread for [`Engine::take_back`] when the card is closed. Meanwhile
//! [`Link::happened`](hum_link::Link::happened) has to be called regularly, as the program does anyway.

mod background;
mod editors;
mod engine;
mod finder;
mod gain;
mod hosted;
mod late;
mod loudness;
mod moved;
mod orders;
mod playback;
mod plumbing;
mod pool;
mod rack;
mod render;
mod ring;
mod stereo;
mod tapes;
mod values;
mod wiring;
mod world;

pub use engine::Engine;
pub use finder::Plugins;
pub use playback::Playback;
