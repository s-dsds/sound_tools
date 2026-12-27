//! The contract between a view of Hum and the program around it.
//!
//! A view is one screen: the pattern editor, the machine view, the arrangement, the sample editor. It implements
//! [`View`]. The program owns the window, the open song and the engine; for every key, mouse event and frame it
//! hands the view a [`Ctx`] through which the view reads and edits the song, talks to the engine and asks the
//! program for what it cannot do itself (an [`Action`]). What views share, such as the current instrument and
//! octave, is in the [`Session`].
//!
//! [`Harness`] is the program's side of that contract for tests: a song on a stand-in engine, a screen in memory.

mod action;
mod ctx;
mod harness;
pub mod piano;
mod session;
mod view;

pub use action::{Action, FileRequest, Look, Which};
pub use ctx::Ctx;
pub use harness::Harness;
pub use piano::Held;
pub use session::Session;
pub use view::{HelpLine, View};

pub use hum_ops::{sounds_of, Deed, RenderTo, RenderWhat, Station, Workspace, MOST_STATIONS};
