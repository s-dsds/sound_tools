//! The plugins' own windows.

use hum_editors::{Editors, Event, Key, Plugins};
use hum_link::Happened;
use hum_song::MachineId;
use plugin_host::{Notice, Plugin};

/// Connects to the display when the first window is opened. Without a display there are no windows, and nothing else is
/// missing.
#[derive(Default)]
pub(crate) struct Windows {
    /// None for the one that the environment names.
    display: Option<String>,
    /// The program's main window, which these belong to.
    owner: Option<u32>,
    editors: Option<Editors>,
    /// Keys that the windows had no use for.
    pub keys: Vec<(MachineId, Key)>,
}

fn id(machine: MachineId) -> hum_editors::Id {
    machine.0.into()
}

impl Windows {
    pub fn on(display: Option<String>) -> Self {
        Self { display, ..Self::default() }
    }

    /// The program's main window by its X11 number: the plugins' windows stay above it and go with it.
    pub fn set_owner(&mut self, owner: Option<u32>) {
        self.owner = owner;
        if let Some(editors) = &mut self.editors {
            editors.set_owner(owner);
        }
    }

    /// Opens a plugin's window, or brings it to the front.
    pub fn open(&mut self, machine: MachineId, name: &str, plugin: &mut Plugin) -> Result<(), String> {
        if !self.editors.as_ref().is_some_and(Editors::is_connected) {
            let mut editors = Editors::connect(self.display.as_deref()).map_err(|error| error.to_string())?;
            editors.set_owner(self.owner);
            self.editors = Some(editors);
        }
        let Some(editors) = &mut self.editors else { return Ok(()) };
        editors.open(id(machine), name, plugin).map_err(|error| error.to_string())
    }

    /// True if there was a window.
    pub fn close(&mut self, machine: MachineId, plugin: &mut Plugin) -> bool {
        let Some(editors) = self.editors.as_mut().filter(|editors| editors.is_open(id(machine))) else { return false };
        editors.close(id(machine), plugin);
        true
    }

    /// What the plugin of a machine said.
    pub fn hear(&mut self, machine: MachineId, plugin: &mut Plugin, notice: &Notice) {
        if let Some(editors) = &mut self.editors {
            editors.hear(id(machine), plugin, notice);
        }
    }

    /// Does what there is to do for the windows. To be called about once per frame.
    pub fn tend(&mut self, plugins: &mut dyn Plugins, news: &mut Vec<Happened>) {
        let Some(editors) = &mut self.editors else { return };
        for event in editors.pump(plugins) {
            match event {
                Event::Closed(id) => news.push(Happened::EditorClosed(MachineId(id as u32))),
                Event::Key(id, key) => self.keys.push((MachineId(id as u32), key)),
            }
        }
        // Nobody may be interested; then the last ones are the ones to keep.
        let surplus = self.keys.len().saturating_sub(256);
        self.keys.drain(..surplus);
    }
}
