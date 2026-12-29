//! The presets as a host sees them that lists them itself: those of the window's menu, in its order.

use crate::MainThread;
use clack_plugin::prelude::{HostMainThreadHandle, PluginError};
use plugin_kit::sounds::{Shelf, Sound, Sounds};
use finish_engine::{presets, Preset};

impl Sounds for MainThread<'_> {
    /// Place among the presets.
    type Id = usize;

    fn shelf(&self) -> &Shelf<usize> {
        &self.shelf
    }

    fn host(&self) -> HostMainThreadHandle<'_> {
        self.host
    }

    fn list(&self) -> Vec<Sound<usize>> {
        let sound = |(id, p): (usize, &Preset)| Sound { id, name: p.name.into(), group: p.group.into(), user: false };
        presets().iter().enumerate().map(sound).collect()
    }

    fn current(&self) -> Option<usize> {
        let (name, _same) = self.shared.core.preset();
        presets().iter().position(|p| p.name == name)
    }

    fn load(&self, id: &usize) -> Result<(), PluginError> {
        let preset = presets().get(*id).ok_or(PluginError::Message("there is no such preset"))?;
        self.shared.core.load_preset(preset);
        Ok(())
    }
}
