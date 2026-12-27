//! The remote control of Hum for assistants: the protocol and the ways in. It knows nothing about songs.
//!
//! ```text
//! assistant's program --stdin/stdout--> hum mcp --Unix socket, same lines--> running Hum, once per frame
//!                                       (run)                                (Server::poll)
//! ```
//!
//! The tools themselves come from outside, as a [`Tools`]. [`Rpc`] is the protocol alone: a line in, a line out.
//! [`run`] is the whole of the small program `hum mcp`. [`Server`] lives inside the running Hum.
//!
//! ```no_run
//! use hum_mcp::{default_socket, run, Hints, Reply, Server, Table, Tool, Tools};
//! use serde_json::{json, Value};
//!
//! struct Song { table: Table, title: String }
//!
//! impl Tools for Song {
//!     fn list(&self) -> &[Tool] { &self.table.tools }
//!     fn instructions(&self) -> &str { &self.table.instructions }
//!     fn call(&mut self, name: &str, arguments: &Value) -> Reply {
//!         match (name, arguments["title"].as_str()) {
//!             ("song_name", Some(title)) => { self.title = title.into(); Reply::text("Renamed.") }
//!             _ => Reply::error("title is missing. Nothing was changed. Give it as text."),
//!         }
//!     }
//! }
//!
//! let table = Table { instructions: "Hum is a modular tracker.".into(), tools: vec![Tool {
//!     name: "song_name".into(), title: "Name the song".into(), description: "Gives the song a title.".into(),
//!     input: json!({"type": "object", "required": ["title"], "properties": {"title": {"type": "string"}}}),
//!     hints: Hints::CHANGES.idempotent(),
//! }] };
//! let socket = default_socket()?;
//! if std::env::args().nth(1).as_deref() == Some("mcp") {
//!     run(&table, &socket).map_err(|e| e.to_string())?; // answers without any song
//! } else {
//!     let mut song = Song { table, title: String::new() };
//!     let mut server = Server::open(&socket)?; // while the switch in Hum is on
//!     loop {
//!         server.poll(&mut song); // once per frame
//!         # break
//!     }
//! }
//! # Ok::<(), String>(())
//! ```

#![forbid(unsafe_code)]

mod base64;
mod bridge;
mod http;
mod http_text;
mod lines;
mod message;
mod place;
mod rpc;
mod server;
mod tools;

pub use bridge::{run, serve};
pub use http::fresh_token;
pub use message::{HANDSHAKE, MODERN};
pub use place::default_socket;
pub use rpc::Rpc;
pub use server::Server;
pub use tools::{Hints, Reply, Table, Tool, Tools};

/// The version both ends of the socket tell each other, and the one the assistant's program is told.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
