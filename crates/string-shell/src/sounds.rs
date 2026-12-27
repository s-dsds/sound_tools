//! The presets as a host sees them that lists them itself: those of the window, in its order. A factory sound is there
//! once in each of its takes, since a host has no switch for them.

use crate::core::PresetId;
use crate::MainThread;
use clack_plugin::prelude::{HostMainThreadHandle, PluginError};
use plugin_kit::sounds::{Shelf, Sound, Sounds};

/// Which preset, and in which take if it has some.
pub type SoundId = (PresetId, Option<usize>);

impl Sounds for MainThread<'_> {
    type Id = SoundId;

    fn shelf(&self) -> &Shelf<SoundId> {
        &self.shelf
    }

    fn host(&self) -> HostMainThreadHandle<'_> {
        self.host
    }

    fn list(&self) -> Vec<Sound<SoundId>> {
        let core = &self.shared.core;
        let takes = core.kind().takes();
        let mut all = Vec::new();
        for preset in core.presets().iter() {
            let sound = |name, take| {
                Sound { id: (preset.id.clone(), take), name, group: preset.category.clone(), user: preset.is_user() }
            };
            if preset.is_user() || takes.is_empty() {
                all.push(sound(preset.name.clone(), None));
            } else {
                all.extend(takes.iter().enumerate().map(|(i, take)| sound(format!("{} ({})", preset.name, take.name), Some(i))));
            }
        }
        all
    }

    fn current(&self) -> Option<SoundId> {
        let core = &self.shared.core;
        let preset = core.preset()?;
        let taken = matches!(preset, PresetId::Factory(_)) && !core.kind().takes().is_empty();
        Some((preset, taken.then(|| core.doc().take.into())))
    }

    fn load(&self, id: &SoundId) -> Result<(), PluginError> {
        let core = &self.shared.core;
        match id {
            (PresetId::Factory(index), Some(take)) => core.load_take(*index, *take),
            (preset, _) => core.load_preset(preset),
        }
        .map_err(|error| PluginError::Error(Box::new(error)))
    }
}
