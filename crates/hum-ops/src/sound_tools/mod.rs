//! The tools that deal in sound: samples, instruments made of them, measuring and rendering, and the song's file.

mod args;
mod edit;
mod effects;
mod find;
mod from_file;
mod instrument;
mod instrument_text;
mod listen;
mod load;
mod measure;
mod names;
mod picture;
mod read;
mod render;
mod song;
mod steps;
#[cfg(test)]
mod tests;
mod units;
mod without;

use crate::song_tools::args::check_revision_in;
use crate::toolbox::{Reply, Run, Tool};
use crate::Workspace;
use serde_json::{json, Value};

/// Longest text of an answer, in letters.
const LONGEST: usize = 20_000;

/// A tool that changes the song, with what all of those have in common around its own function.
macro_rules! changing {
    ($tool:expr, $run:path) => {{
        fn run(ws: &mut Workspace, arguments: &Value) -> Result<Reply, String> {
            change(ws, arguments, $run)
        }
        let mut tool = $tool;
        tool.schema["properties"]["expect_revision"] = json!({"type": "integer", "description": "Refuse if the song has changed since this revision"});
        Tool { run, ..tool }
    }};
}

pub fn tools() -> Vec<Tool> {
    vec![
        find::tool(),
        changing!(load::tool(), load::run),
        read::tool(),
        changing!(edit::tool(), edit::run),
        changing!(instrument::tool(), instrument::run),
        measure::tool(),
        changing!(render::tool(), render::run),
        changing!(song::open_tool(), song::open_run),
        changing!(song::save_tool(), song::save_run),
    ]
}

/// Refuses if the song is not the one that the caller knows, marks the steps as made by a tool, and says the new revision.
fn change(ws: &mut Workspace, arguments: &Value, run: Run) -> Result<Reply, String> {
    check_revision_in(ws, arguments)?;
    let before = ws.revision();
    let mut reply = ws.by_tool(|ws| run(ws, arguments))?;
    if ws.revision() != before {
        reply.text += &format!("\n\nrevision {}", ws.revision());
    }
    Ok(reply)
}

/// Cuts a text that is too long at the end of a line and says how to get the rest.
fn cut(text: String, how: &str) -> Reply {
    if text.chars().count() <= LONGEST {
        return Reply::text(text);
    }
    let end = text.char_indices().nth(LONGEST - 200).map_or(text.len(), |(at, _)| at);
    let end = text[..end].rfind('\n').unwrap_or(end);
    Reply::text(format!("{}\n... cut here: {how}", &text[..end]))
}
