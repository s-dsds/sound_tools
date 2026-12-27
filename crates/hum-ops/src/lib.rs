//! The open song with its history, and what can be done to it.
//!
//! [`Workspace`] is the one place where a song changes: the interface, the MCP server and scripts all go through
//! [`Workspace::edit`], so each of them gets undo and each change reaches the engine.

mod deed;
mod workspace;

pub use deed::{perform, Deed, RenderTo, RenderWhat};
pub use workspace::{Step, Workspace};
