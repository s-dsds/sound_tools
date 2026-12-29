//! The sounds as a host sees them that lists them itself: those of the window, in its order.

use crate::core::SoundId;
use crate::MainThread;
use clack_plugin::prelude::{HostMainThreadHandle, PluginError};
use plugin_kit::sounds::{Shelf, Sound, Sounds};

impl Sounds for MainThread<'_> {
    type Id = SoundId;

    fn shelf(&self) -> &Shelf<SoundId> {
        &self.shelf
    }

    fn host(&self) -> HostMainThreadHandle<'_> {
        self.host
    }

    fn list(&self) -> Vec<Sound<SoundId>> {
        let sounds = self.shared.core.sounds();
        let sound = |s: &crate::core::Sound| {
            let user = matches!(s.id, SoundId::File(_));
            Sound { id: s.id.clone(), name: s.name.clone(), group: s.group.clone(), user }
        };
        sounds.iter().map(sound).collect()
    }

    fn current(&self) -> Option<SoundId> {
        self.shared.core.sound_id()
    }

    fn load(&self, id: &SoundId) -> Result<(), PluginError> {
        self.shared.core.load_sound(id).map_err(|error| PluginError::Error(Box::new(error)))
    }
}
