//! The tools that read and write the song: machines, cables, patterns, the sequence, automation.
//!
//! Names instead of numbers, text in and text out ([`crate::text`]), one undo step for each call. [`args`] holds what all
//! of them share: reading what they are called with, and the form of an answer to a change.

pub(crate) mod args;
mod build;
mod cables;
mod feel;
mod guide;
mod history;
mod machine_read;
mod machines;
mod pattern_edit;
mod pattern_manage;
mod patterns;
mod play;
mod read;
mod sequence;
mod warn;

pub(crate) use feel::by_hand;

use crate::toolbox::Tool;

pub fn tools() -> Vec<Tool> {
    vec![
        guide::tool(),
        read::tool(),
        build::build_tool(),
        build::set_tool(),
        machines::types_tool(),
        machine_read::tool(),
        machines::add_tool(),
        machines::set_tool(),
        machines::remove_tool(),
        cables::set_tool(),
        cables::remove_tool(),
        cables::modulation_tool(),
        patterns::read_tool(),
        patterns::write_tool(),
        pattern_edit::tool(),
        pattern_manage::tool(),
        sequence::write_tool(),
        sequence::automation_tool(),
        play::tool(),
        history::tool(),
    ]
}

#[cfg(test)]
mod tests;
