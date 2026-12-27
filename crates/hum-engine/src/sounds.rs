//! The sounds that plugins bring. None yet: hosting plugins does not cover them so far.

use plugin_host::Plugin;

pub(crate) fn of(_plugin: &Plugin) -> Vec<(String, String)> {
    Vec::new()
}

pub(crate) fn load(plugin: &mut Plugin, _index: usize) -> Result<(), String> {
    Err(format!("{} has no sounds to choose from", plugin.info().name))
}
