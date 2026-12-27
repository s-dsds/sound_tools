//! Playing into a file instead of to somebody.

use super::Plugin;
use clack_extensions::render::{PluginRender, RenderMode};

impl Plugin {
    /// Tells the plugin that nobody waits for its sound (true): it may take its time over it, and wait for files it
    /// needs. It is as it was with false. Best before it is activated. False if it makes no difference to this plugin.
    pub fn set_offline(&mut self, offline: bool) -> bool {
        let mode = if offline { RenderMode::Offline } else { RenderMode::Realtime };
        self.call(|plugin| plugin.get_extension::<PluginRender>().is_some_and(|render| render.set(plugin, mode).is_ok()))
    }
}
