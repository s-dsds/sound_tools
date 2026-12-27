//! Hosting of audio plugins, for an application with a main thread and an audio thread.
//!
//! * [`search_paths`], [`find_files`], [`ChildScan`] and [`Catalog`] find out what is installed.
//! * [`PluginFile`] opens a file and makes a [`Plugin`] from it: the main thread's side, with ports, parameters,
//!   sounds, state and editor. [`Plugin::poll`] is to be called regularly.
//! * [`Plugin::activate`] makes the [`Processor`], the audio thread's side.
//! * [`Device`] is what an engine sees of it. [`Block`], [`Event`] and [`Transport`] know nothing of a plugin
//!   format, so devices that are built in, and later other formats, fit in the same place.
//!
//! The format is CLAP; all that knows of it is in the module `clap`.

mod buffers;
mod catalog;
mod clap;
mod device;
mod error;
mod event;
mod info;
mod queue;
mod scan;
mod transport;

pub use buffers::AudioBuffers;
pub use catalog::Catalog;
pub use clap::{FdWatch, LogLevel, Notice, ParamChange, Plugin, PluginFile, Processor};
pub use device::{Block, Device, Status};
pub use error::{Error, Result};
pub use event::{Event, EventKind, EventList, Expression, NoteAddress};
pub use info::{
    AudioPort, EditorSize, Host, Kind, NoteDialect, NoteName, NotePort, ParamFlags, ParamInfo, PluginInfo, Sound, Tail,
};
pub use scan::{find_files, print_scan, scan_file, search_paths, search_paths_from, ChildScan};
pub use transport::{LoopRange, Transport};
