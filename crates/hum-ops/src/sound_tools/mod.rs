//! The tools that deal in sound: samples, instruments made of them, measuring and rendering, and the song's file.

mod args;
mod edit;
mod find;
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

use crate::toolbox::{Reply, Tool};

/// Longest text of an answer, in letters.
const LONGEST: usize = 20_000;

pub fn tools() -> Vec<Tool> {
    vec![find::tool(), load::tool(), read::tool(), edit::tool(), instrument::tool(), measure::tool(), render::tool(), song::open_tool(), song::save_tool()]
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
