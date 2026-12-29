//! The open song with its history, and what can be done to it.
//!
//! [`Workspace`] is the one place where a song changes: the interface, the MCP server and scripts all go through
//! [`Workspace::edit`], so each of them gets undo and each change reaches the engine.
//!
//! * [`Deed`] and [`perform`]: what changes more than the song value (files, sounds, renders, recordings).
//! * [`Toolbox`]: the tools that assistants and scripts call, each a function over a workspace.
//! * [`script`]: tool calls in a text file.

mod deed;
pub mod hand;
pub mod measure;
pub mod pool;
pub mod script;
pub mod song_tools;
pub mod sound_tools;
mod text;
mod toolbox;
mod workspace;

pub use deed::{mark_rescued, perform, sounds_of, Deed, RenderTo, RenderWhat, Station, MOST_STATIONS};
pub use toolbox::{Answer, Effect, Reply, Run, Tool, Toolbox};
pub use workspace::{Hand, Step, Workspace};
