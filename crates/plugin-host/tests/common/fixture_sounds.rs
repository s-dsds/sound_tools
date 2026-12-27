//! The fixture's sounds. Its state says which one plays: "fixture {gain} {voice}".

use super::*;
use plugin_kit::sounds::{refresh, Shelf, Sound, Sounds};

/// Group, name, gain and voice of those it comes with.
pub const FACTORY: [(&str, &str, f64, f64); 4] =
    [("Levels", "Quiet", 0.5, 1.0), ("Levels", "Loud", 2.0, 1.0), ("Tones", "Bright", 1.0, 3.0), ("Tones", "Broken", 0.0, 0.0)];

#[derive(Default)]
pub struct State {
    shelf: Shelf<&'static str>,
    current: Cell<Option<&'static str>>,
    saved: Cell<bool>,
}

impl Main<'_> {
    pub fn save_sound(&self) {
        self.sounds.saved.set(true);
        refresh(self);
    }
}

impl Sounds for Main<'_> {
    type Id = &'static str;

    fn shelf(&self) -> &Shelf<&'static str> {
        &self.sounds.shelf
    }

    fn host(&self) -> HostMainThreadHandle<'_> {
        self.host
    }

    /// The user's own come first, so that all others move when there is one.
    fn list(&self) -> Vec<Sound<&'static str>> {
        let mine = Sound { id: "Mine", name: "Mine".into(), group: "Own".into(), user: true };
        let own = self.sounds.saved.get().then_some(mine);
        let factory = FACTORY.map(|(group, id, ..)| Sound { id, name: id.into(), group: group.into(), user: false });
        own.into_iter().chain(factory).collect()
    }

    fn current(&self) -> Option<&'static str> {
        self.sounds.current.get()
    }

    /// "Bright" names the keys and parameters otherwise, "Broken" cannot be loaded.
    fn load(&self, id: &&'static str) -> Result<(), PluginError> {
        let (gain, voice) = match FACTORY.iter().find(|sound| sound.1 == *id) {
            Some((_, "Broken", ..)) => return Err(PluginError::Message("it is broken")),
            Some((_, _, gain, voice)) => (*gain, *voice),
            None => (1.5, 2.0),
        };
        self.shared.gain.store(gain.to_bits(), SeqCst);
        self.shared.voice.store(voice.to_bits(), SeqCst);
        self.shared.names.store(u32::from(*id == "Bright"), SeqCst);
        self.sounds.current.set(Some(id));
        self.host.get_extension::<HostState>().unwrap().mark_dirty(&self.host);
        Ok(())
    }
}
