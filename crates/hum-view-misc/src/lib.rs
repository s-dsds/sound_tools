//! The smaller screens of Hum, and the two lines that every screen shares.
//!
//! * [`FilesView`]: choosing a file to open, save, import or export.
//! * [`SongView`]: title, tempo and the other settings of the song.
//! * [`InstrumentsView`]: the instrument list.
//! * [`SetupView`]: sound card, MIDI devices, the look, plugin folders. It owns the [`Settings`] file.
//! * [`HelpView`]: the keys of the screen one came from.
//! * [`MessagesView`]: everything the status line has shown.
//! * [`top_line`] and [`status_line`].
//!
//! What they share: a view's commands are one table (`commands`), from which come its keys, its menu and its
//! help; labelled fields under each other are a `form`; bars, hints and texts that are cut to a width are in
//! `look`.

mod clock;
mod commands;
mod files;
mod form;
mod help;
mod instruments;
mod look;
mod messages;
mod settings;
mod setup;
mod song;
mod top;

pub use files::{FilesView, SONG_ENDING};
pub use help::HelpView;
pub use instruments::InstrumentsView;
pub use messages::MessagesView;
pub use settings::Settings;
pub use setup::SetupView;
pub use song::SongView;
pub use top::{status_line, top_line, Top, TopSpot};
