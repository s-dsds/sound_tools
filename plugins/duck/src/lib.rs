//! Duck: makes room for the kick, the same every time. An effect with a second input, the key: whenever a hit
//! begins there, on the beat of the song, or at every note that comes in, two bands of the sound go down and come back
//! along drawn curves.
//!
//! * [`params`]: the automatable controls, straight from the engine's table.
//! * [`state`]: the saved form.
//! * [`core`]: state shared between host, audio thread and window.
//! * [`processor`]: the audio thread.
//! * [`editor`]: the window.
//! * [`sounds`]: the presets, for hosts that list them themselves.
//!
//! This file is the CLAP face of the plugin: descriptor, ports, latency, parameters and state. The sound is
//! in `crates/duck-engine`.

pub mod core;
pub mod editor;
pub mod params;
pub mod processor;
mod sounds;
pub mod state;

use crate::core::Core;
use crate::editor::Editor;
use clack_extensions::audio_ports::{
    AudioPortFlags, AudioPortInfo, AudioPortInfoWriter, AudioPortType, PluginAudioPorts, PluginAudioPortsImpl,
};
use clack_extensions::gui::PluginGui;
use clack_extensions::latency::{PluginLatency, PluginLatencyImpl};
use clack_extensions::note_ports::{
    NoteDialect, NoteDialects, NotePortInfo, NotePortInfoWriter, PluginNotePorts, PluginNotePortsImpl,
};
use clack_extensions::params::{
    HostParams, ParamDisplayWriter, ParamInfoWriter, ParamRescanFlags, PluginMainThreadParams, PluginParams,
};
use clack_extensions::state::{HostState, PluginState, PluginStateImpl};
use clack_plugin::plugin::features::{AUDIO_EFFECT, COMPRESSOR, MIXING, STEREO};
use clack_plugin::prelude::*;
use clack_plugin::stream::{InputStream, OutputStream};
use plugin_kit::gui::Gui;
use plugin_kit::sounds::{PluginSounds, Shelf, SoundsAsPresets};
use std::ffi::CStr;
use std::io::{Read, Write};
use std::sync::Arc;

pub const PLUGIN_ID: &str = "com.dsds.duck";
pub const PLUGIN_NAME: &str = "Duck";
/// Largest saved state accepted, to bound memory on a corrupt stream.
const MAX_STATE_BYTES: u64 = 1024 * 1024;
/// Id of the main audio port, on both sides: they are an in-place pair.
const MAIN_PORT: u32 = 1;
/// Id of the input for the hits that make room.
const KEY_PORT: u32 = 2;
/// Id of the input for notes.
const NOTE_PORT: u32 = 1;

pub struct DuckPlugin;

impl Plugin for DuckPlugin {
    type AudioProcessor<'a> = processor::Processor<'a>;
    type Shared<'a> = Shared<'a>;
    type MainThread<'a> = MainThread<'a>;

    fn declare_extensions(builder: &mut PluginExtensions<Self>, _shared: Option<&Shared<'_>>) {
        builder
            .register::<PluginAudioPorts>()
            .register::<PluginNotePorts>()
            .register::<PluginLatency>()
            .register::<PluginParams>()
            .register::<PluginState>()
            .register::<PluginGui>()
            .register::<PluginSounds>()
            .register::<SoundsAsPresets>();
    }
}

impl DefaultPluginFactory for DuckPlugin {
    fn get_descriptor() -> PluginDescriptor {
        PluginDescriptor::new(PLUGIN_ID, PLUGIN_NAME)
            .with_vendor("dsds")
            .with_version(env!("CARGO_PKG_VERSION"))
            .with_description(
                "Makes room for the kick, the same every time: two bands that go down and come back along drawn curves, \
                 at every hit in the Key input, on the beat of the song, or at every note.",
            )
            .with_features([AUDIO_EFFECT, COMPRESSOR, MIXING, STEREO])
    }

    fn new_shared(host: HostSharedHandle<'_>) -> Result<Shared<'_>, PluginError> {
        Ok(Shared { host, core: Core::new() })
    }

    fn new_main_thread<'a>(host: HostMainThreadHandle<'a>, shared: &'a Shared<'a>) -> Result<MainThread<'a>, PluginError> {
        // A preset is news for the host (values, the project needs saving); it hears of it in `on_main_thread`.
        {
            // SAFETY: as for the notifier below.
            let host = unsafe { std::mem::transmute::<HostSharedHandle<'a>, HostSharedHandle<'static>>(shared.host) };
            shared.core.set_main_thread_notifier(Some(Box::new(move || host.request_callback())));
        }
        // Edits made in the window reach the host through `flush` when audio is not running.
        if let Some(host_params) = shared.host.get_extension::<HostParams>() {
            // SAFETY: only the lifetime changes. The closure is removed by `Core::shutdown`, which
            // `MainThread::drop` calls before the host handle can become invalid.
            let host = unsafe { std::mem::transmute::<HostSharedHandle<'a>, HostSharedHandle<'static>>(shared.host) };
            shared.core.set_host_notifier(Some(Box::new(move || host_params.request_flush(&host))));
        }
        let core = Arc::clone(&shared.core);
        let gui = Gui::new(PLUGIN_NAME, editor::WIDTH, editor::HEIGHT, move |waker| {
            let core = Arc::clone(&core);
            core.set_waker(Some(Box::new(move || waker.wake())));
            Editor::new(core)
        });
        Ok(MainThread { shared, host, gui, shelf: Shelf::default() })
    }
}

pub struct Shared<'a> {
    pub(crate) host: HostSharedHandle<'a>,
    pub core: Arc<Core>,
}

impl<'a> PluginShared<'a> for Shared<'a> {}

pub struct MainThread<'a> {
    shared: &'a Shared<'a>,
    pub(crate) host: HostMainThreadHandle<'a>,
    gui: Gui<Editor>,
    shelf: Shelf<usize>,
}

impl<'a> PluginMainThread<'a, Shared<'a>> for MainThread<'a> {
    fn on_main_thread(&self) {
        self.gui.on_main_thread();
        if self.shared.core.take_preset_loaded() {
            if let Some(params) = self.shared.host.get_extension::<HostParams>() {
                params.rescan(&self.host, ParamRescanFlags::VALUES);
            }
            if let Some(state) = self.shared.host.get_extension::<HostState>() {
                state.mark_dirty(&self.host);
            }
        }
    }
}

impl Drop for MainThread<'_> {
    fn drop(&mut self) {
        // The window runs code from this library and holds host handles; it must be gone before the instance is.
        self.gui.destroy();
        self.shared.core.shutdown();
    }
}

plugin_kit::impl_plugin_gui!(MainThread<'_>, |this| {
    gui: this.gui,
    host: this.shared.host,
    on_destroy: this.shared.core.set_waker(None),
});

impl PluginAudioPortsImpl for MainThread<'_> {
    fn count(&self, is_input: bool) -> u32 {
        if is_input {
            2
        } else {
            1
        }
    }

    fn get(&self, index: u32, is_input: bool, writer: &mut AudioPortInfoWriter) {
        let (id, name, main): (_, &[u8], _) = match (index, is_input) {
            (0, true) => (MAIN_PORT, b"Input", true),
            (0, false) => (MAIN_PORT, b"Output", true),
            (1, true) => (KEY_PORT, b"Key", false),
            _ => return,
        };
        writer.set(&AudioPortInfo {
            id: ClapId::new(id),
            name,
            channel_count: 2,
            flags: if main { AudioPortFlags::IS_MAIN } else { AudioPortFlags::empty() },
            port_type: Some(AudioPortType::STEREO),
            in_place_pair: main.then(|| ClapId::new(MAIN_PORT)),
        });
    }
}

impl PluginNotePortsImpl for MainThread<'_> {
    fn count(&self, is_input: bool) -> u32 {
        u32::from(is_input)
    }

    fn get(&self, index: u32, is_input: bool, writer: &mut NotePortInfoWriter) {
        if is_input && index == 0 {
            writer.set(&NotePortInfo {
                id: ClapId::new(NOTE_PORT),
                name: b"Hits",
                supported_dialects: NoteDialects::CLAP | NoteDialects::MIDI,
                preferred_dialect: Some(NoteDialect::Clap),
            });
        }
    }
}

impl PluginLatencyImpl for MainThread<'_> {
    fn get(&self) -> u32 {
        self.shared.core.latency()
    }
}

impl PluginMainThreadParams for MainThread<'_> {
    fn count(&self) -> u32 {
        self.shared.core.params.len() as u32
    }

    fn get_info(&self, param_index: u32, info: &mut ParamInfoWriter) {
        self.shared.core.params.write_info(param_index, info);
    }

    fn get_value(&self, param_id: ClapId) -> Option<f64> {
        self.shared.core.params.value_of_id(param_id)
    }

    fn value_to_text(&self, param_id: ClapId, value: f64, writer: &mut ParamDisplayWriter) -> std::fmt::Result {
        self.shared.core.params.value_to_text(param_id, value, writer)
    }

    fn text_to_value(&self, param_id: ClapId, text: &CStr) -> Option<f64> {
        self.shared.core.params.text_to_value(param_id, text)
    }

    /// Runs instead of `process` while the plugin is not processing audio.
    fn flush(&self, input: &InputEvents, output: &mut OutputEvents) {
        let core = &self.shared.core;
        for event in input {
            core.params.apply_event(event);
        }
        core.edits.drain_into(&core.params, output, 0);
    }
}

impl PluginStateImpl for MainThread<'_> {
    fn save(&self, output: &mut OutputStream) -> Result<(), PluginError> {
        output.write_all(&self.shared.core.save_state())?;
        Ok(())
    }

    fn load(&self, input: &mut InputStream) -> Result<(), PluginError> {
        let mut bytes = Vec::new();
        input.take(MAX_STATE_BYTES).read_to_end(&mut bytes)?;
        self.shared.core.load_state(&bytes).map_err(|e| PluginError::Error(Box::new(e)))
    }
}

plugin_kit::export_entry!(SinglePluginEntry<DuckPlugin>);
