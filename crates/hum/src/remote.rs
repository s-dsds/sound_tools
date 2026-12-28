//! How assistants reach the tools: the [`Toolbox`] of hum-ops as the [`Tools`] that hum-mcp asks for.
//!
//! `hum mcp` needs only the [`table`]. The window program keeps a [`Server`](hum_mcp::Server) and hands it a
//! [`Remote`] over the open song once per frame:
//!
//! ```no_run
//! # fn frame(server: &mut hum_mcp::Server, table: &hum_mcp::Table, toolbox: &hum_ops::Toolbox, ws: &mut hum_ops::Workspace) {
//! server.poll(&mut hum::remote::Remote { table, toolbox, ws });
//! # }
//! ```

use crate::look;
use hum_mcp::{Hints, Reply, Table, Tool, Tools};
use hum_ops::{Effect, Toolbox, Workspace};
use serde_json::Value;

/// What an assistant is told before it calls anything.
pub fn instructions() -> &'static str {
    "Hum is a modular tracker. The song that is open in it is a graph of machines (instruments and effects) wired \
     with cables, patterns of rows, and an arrangement of clips in beats. The tools read and change that song while \
     its owner watches; every call that changes it is one step of undo. Only song_open cannot be undone: it closes the \
     song. A call that is refused says why and has changed nothing. Begin with the tool guide: it tells how Hum works \
     and how notes are written."
}

/// The tools an assistant has: all that work on a song, and `look`.
pub fn toolbox() -> Toolbox {
    let mut toolbox = Toolbox::new();
    toolbox.add(look::tool());
    toolbox
}

/// What is fixed when the program is built: the tools and the instructions.
pub fn table(toolbox: &Toolbox) -> Table {
    Table { instructions: instructions().to_owned(), tools: toolbox.tools().iter().map(shown).collect() }
}

fn shown(tool: &hum_ops::Tool) -> Tool {
    let hints = match tool.effect {
        Effect::Reads => Hints::READS,
        Effect::Changes => Hints::CHANGES,
        Effect::CanLose => Hints::CAN_LOSE,
    };
    Tool {
        name: tool.name.to_owned(),
        title: tool.title.to_owned(),
        description: tool.description.clone(),
        input: tool.schema.clone(),
        hints: if tool.idempotent { hints.idempotent() } else { hints },
    }
}

/// The tools over the open song. Made anew for each frame; the table is made once, from the same toolbox.
pub struct Remote<'a> {
    pub table: &'a Table,
    pub toolbox: &'a Toolbox,
    pub ws: &'a mut Workspace,
}

impl Tools for Remote<'_> {
    fn list(&self) -> &[Tool] {
        &self.table.tools
    }

    fn instructions(&self) -> &str {
        &self.table.instructions
    }

    fn call(&mut self, name: &str, arguments: &Value) -> Reply {
        self.ws.gave_up = false;
        // Whoever comes this way is an assistant, and works behind the fence: see `hum_ops::pool`.
        let mut answer = self.ws.behind_fence(|ws| ws.by_tool(|ws| self.toolbox.call(ws, name, arguments)));
        let gave_up = std::mem::take(&mut self.ws.gave_up);
        if gave_up && answer.is_error {
            answer.reply.text += " The user gave it up: ask them before you try again.";
        }
        Reply { text: answer.reply.text, is_error: answer.is_error, png: answer.reply.image, gave_up, ..Reply::default() }
    }
}
