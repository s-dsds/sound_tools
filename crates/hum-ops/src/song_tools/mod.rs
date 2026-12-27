//! The tools that read and write the song: machines, cables, patterns, the sequence, automation.
//!
//! Names instead of numbers, text in and text out ([`crate::text`]), one undo step for each call. [`args`] holds what all
//! of them share: reading what they are called with, and the form of an answer to a change.

pub(crate) mod args;
mod build;
mod guide;
mod history;
mod patterns;
mod read;
mod warn;

use crate::toolbox::Tool;

pub fn tools() -> Vec<Tool> {
    vec![
        guide::tool(),
        read::tool(),
        build::build_tool(),
        build::set_tool(),
        patterns::read_tool(),
        patterns::write_tool(),
        history::tool(),
    ]
}

#[cfg(test)]
mod tests;
