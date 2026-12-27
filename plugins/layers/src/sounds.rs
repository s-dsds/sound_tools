//! The presets as a host sees them that lists them itself: those of the window's menu, group by group.

use crate::MainThread;
use clack_plugin::prelude::{HostMainThreadHandle, PluginError};
use layers_engine::presets::{presets, Preset};
use plugin_kit::sounds::{Shelf, Sound, Sounds};
use std::sync::LazyLock;

/// Made once: a host may ask often which one is current.
static PRESETS: LazyLock<Vec<Preset>> = LazyLock::new(presets);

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
        let sound = |(id, p): (usize, &Preset)| Sound { id, name: p.name.into(), group: p.group.into(), user: false };
        PRESETS.iter().enumerate().map(sound).collect()
    }

    /// A preset calls its instrument after itself, and that name is saved and undone with it.
    fn current(&self) -> Option<usize> {
        let name = &self.shared.core.instrument().name;
        PRESETS.iter().position(|p| p.name == *name)
    }

    fn load(&self, id: &usize) -> Result<(), PluginError> {
        let preset = PRESETS.get(*id).ok_or(PluginError::Message("there is no such preset"))?;
        self.shared.core.take_preset(preset);
        Ok(())
    }
}
