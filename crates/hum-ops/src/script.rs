//! Scripts: tool calls in a text file, run one after the other. Hum's own demo songs are made this way.

use crate::{Toolbox, Workspace};

/// What running a script came to.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Ran {
    pub calls: usize,
    /// The first call that was refused, with its number (from 1), the line it began on and what it said. The
    /// script stops there.
    pub failed: Option<(usize, usize, String)>,
}

/// Runs a script. `heard` gets every call's name and answer as it happens.
pub fn run(toolbox: &Toolbox, ws: &mut Workspace, script: &str, heard: &mut dyn FnMut(&str, &str)) -> Ran {
    let _ = (toolbox, ws, script, heard);
    Ran::default()
}
