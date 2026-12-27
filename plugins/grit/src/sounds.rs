//! The presets as a host sees them that lists them itself: those of the window's menu, shelf by shelf.

use crate::MainThread;
use clack_plugin::prelude::{HostMainThreadHandle, PluginError};
use plugin_kit::sounds::{Shelf, Sound, Sounds};

impl Sounds for MainThread<'_> {
    /// Place among the factory presets.
    type Id = usize;

    fn shelf(&self) -> &Shelf<usize> {
        &self.shelf
    }

    fn host(&self) -> HostMainThreadHandle<'_> {
        self.host
    }

    fn list(&self) -> Vec<Sound<usize>> {
        let presets = self.shared.core.presets.iter().enumerate();
        presets.map(|(id, p)| Sound { id, name: p.name.into(), group: p.group.into(), user: false }).collect()
    }

    fn current(&self) -> Option<usize> {
        self.shared.core.preset().map(|(index, _changed)| index)
    }

    fn load(&self, id: &usize) -> Result<(), PluginError> {
        self.shared.core.load_preset(*id);
        Ok(())
    }
}
