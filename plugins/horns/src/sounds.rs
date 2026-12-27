//! The presets as a host sees them that lists them itself: those of the window, in its order.

use crate::core::PresetId;
use crate::MainThread;
use clack_plugin::prelude::{HostMainThreadHandle, PluginError};
use plugin_kit::sounds::{Shelf, Sound, Sounds};

impl Sounds for MainThread<'_> {
    type Id = PresetId;

    fn shelf(&self) -> &Shelf<PresetId> {
        &self.shelf
    }

    fn host(&self) -> HostMainThreadHandle<'_> {
        self.host
    }

    fn list(&self) -> Vec<Sound<PresetId>> {
        let presets = self.shared.core.presets();
        let sound = |p: &crate::core::Preset| Sound { id: p.id.clone(), name: p.name.clone(), group: p.category.clone(), user: p.is_user() };
        presets.iter().map(sound).collect()
    }

    fn current(&self) -> Option<PresetId> {
        self.shared.core.preset()
    }

    fn load(&self, id: &PresetId) -> Result<(), PluginError> {
        self.shared.core.load_preset(id).map_err(|error| PluginError::Error(Box::new(error)))
    }
}
