//! Growl: a bass synth for drum'n'bass, dubstep and brostep.
//!
//! * [`params`]: the engine's parameter table as the host sees it.
//! * [`sounds`]: the presets, for hosts that list them themselves.
//! * [`core`]: state shared between host, audio thread and editor; undo; presets; background work.
//! * [`processor`]: the audio thread.
//! * [`editor`]: the window.
//!
//! This file is the CLAP face of the plugin: descriptor, ports, parameters, key names and state.
//! The sound itself is made in `crates/bass-engine`; see docs/design/growl.md.

pub mod core;
pub mod editor;
pub mod params;
pub mod processor;
mod sounds;

use crate::core::{Core, MAX_PATCH_BYTES, RATE_KEY, RATE_KEY_NAMES};
use crate::editor::Editor;
use clack_extensions::audio_ports::{
    AudioPortFlags, AudioPortInfo, AudioPortInfoWriter, AudioPortType, PluginAudioPorts, PluginAudioPortsImpl,
};
use clack_extensions::gui::PluginGui;
use clack_extensions::latency::{PluginLatency, PluginLatencyImpl};
use clack_extensions::note_name::{HostNoteName, NoteName, NoteNameWriter, PluginNoteName, PluginNoteNameImpl};
use clack_extensions::note_ports::{
    NoteDialect, NoteDialects, NotePortInfo, NotePortInfoWriter, PluginNotePorts, PluginNotePortsImpl,
};
use clack_extensions::params::{HostParams, ParamDisplayWriter, ParamInfoWriter, ParamRescanFlags, PluginMainThreadParams, PluginParams};
use clack_extensions::state::{HostState, PluginState, PluginStateImpl};
use clack_plugin::events::Match;
use clack_plugin::plugin::features::{INSTRUMENT, STEREO, SYNTHESIZER};
use clack_plugin::prelude::*;
use clack_plugin::stream::{InputStream, OutputStream};
use plugin_kit::gui::Gui;
use plugin_kit::sounds::{PluginSounds, Shelf, SoundsAsPresets};
use std::ffi::CStr;
use std::io::{Read, Write};
use std::sync::atomic::Ordering;
use std::sync::Arc;

pub const PLUGIN_ID: &str = "com.dsds.growl";
pub const PLUGIN_NAME: &str = "Growl";

pub struct GrowlPlugin;

impl Plugin for GrowlPlugin {
    type AudioProcessor<'a> = processor::Processor<'a>;
    type Shared<'a> = Shared<'a>;
    type MainThread<'a> = MainThread<'a>;

    fn declare_extensions(builder: &mut PluginExtensions<Self>, _shared: Option<&Shared<'_>>) {
        builder
            .register::<PluginAudioPorts>()
            .register::<PluginNotePorts>()
            .register::<PluginLatency>()
            .register::<PluginNoteName>()
            .register::<PluginParams>()
            .register::<PluginState>()
            .register::<PluginGui>()
            .register::<PluginSounds>()
            .register::<SoundsAsPresets>();
    }
}

impl DefaultPluginFactory for GrowlPlugin {
    fn get_descriptor() -> PluginDescriptor {
        PluginDescriptor::new(PLUGIN_ID, PLUGIN_NAME)
            .with_vendor("dsds")
            .with_version(env!("CARGO_PKG_VERSION"))
            .with_description("Bass synth: wavetables, wobbles and mangling for drum'n'bass, dubstep and brostep.")
            .with_features([INSTRUMENT, SYNTHESIZER, STEREO])
    }

    fn new_shared(host: HostSharedHandle<'_>) -> Result<Shared<'_>, PluginError> {
        Ok(Shared { host, core: Core::new() })
    }

    fn new_main_thread<'a>(
        host: HostMainThreadHandle<'a>,
        shared: &'a Shared<'a>,
    ) -> Result<MainThread<'a>, PluginError> {
        // Loading a preset or editing the sound changes what the host must hear about (parameter
        // values, key names, the project needing a save); it hears in `on_main_thread`.
        {
            // SAFETY: as for the notifier below.
            let host = unsafe { std::mem::transmute::<HostSharedHandle<'a>, HostSharedHandle<'static>>(shared.host) };
            shared.core.set_main_thread_notifier(Some(Box::new(move || host.request_callback())));
        }
        // Edits made in the editor reach the host through `flush` when audio is not running.
        if let Some(host_params) = shared.host.get_extension::<HostParams>() {
            // SAFETY: only the lifetime changes. The closure is removed by `Core::shutdown`,
            // which `MainThread::drop` calls before the host handle can become invalid.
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
    host: HostSharedHandle<'a>,
    pub core: Arc<Core>,
}

impl<'a> PluginShared<'a> for Shared<'a> {}

pub struct MainThread<'a> {
    shared: &'a Shared<'a>,
    host: HostMainThreadHandle<'a>,
    gui: Gui<Editor>,
    shelf: Shelf<core::PresetId>,
}

impl<'a> PluginMainThread<'a, Shared<'a>> for MainThread<'a> {
    fn on_main_thread(&self) {
        self.gui.on_main_thread();
        let core = &self.shared.core;
        if core.take_values_changed() {
            if let Some(params) = self.shared.host.get_extension::<HostParams>() {
                params.rescan(&self.host, ParamRescanFlags::VALUES);
            }
        }
        if core.take_key_names_changed() {
            if let Some(note_names) = self.shared.host.get_extension::<HostNoteName>() {
                note_names.changed(&self.host);
            }
        }
        if core.take_presets_changed() {
            plugin_kit::sounds::refresh(self);
        }
        if core.take_state_dirty() {
            if let Some(state) = self.shared.host.get_extension::<HostState>() {
                state.mark_dirty(&self.host);
            }
        }
        core.collect_garbage();
    }
}

impl Drop for MainThread<'_> {
    fn drop(&mut self) {
        // The window and background threads run code from this library and hold host handles;
        // they must be gone before the instance is.
        self.gui.destroy();
        self.shared.core.shutdown();
    }
}

plugin_kit::impl_plugin_gui!(MainThread<'_>, |this| {
    gui: this.gui,
    host: this.shared.host,
    on_hide: {
        this.shared.core.release_pointer();
        this.shared.core.end_gestures();
    },
    on_destroy: {
        this.shared.core.release_pointer();
        this.shared.core.end_gestures();
        this.shared.core.set_waker(None);
    },
});

impl PluginAudioPortsImpl for MainThread<'_> {
    fn count(&self, is_input: bool) -> u32 {
        u32::from(!is_input)
    }

    fn get(&self, index: u32, is_input: bool, writer: &mut AudioPortInfoWriter) {
        if !is_input && index == 0 {
            writer.set(&AudioPortInfo {
                id: ClapId::new(1),
                name: b"Main",
                channel_count: 2,
                flags: AudioPortFlags::IS_MAIN,
                port_type: Some(AudioPortType::STEREO),
                in_place_pair: None,
            });
        }
    }
}

impl PluginNotePortsImpl for MainThread<'_> {
    fn count(&self, is_input: bool) -> u32 {
        u32::from(is_input)
    }

    fn get(&self, index: u32, is_input: bool, writer: &mut NotePortInfoWriter) {
        if is_input && index == 0 {
            writer.set(&NotePortInfo {
                id: ClapId::new(1),
                name: b"Notes",
                supported_dialects: NoteDialects::CLAP | NoteDialects::MIDI,
                preferred_dialect: Some(NoteDialect::Midi),
            });
        }
    }
}

/// The keys that play the wobble's speed are named after it, for hosts that label their piano
/// roll.
impl PluginNoteNameImpl for MainThread<'_> {
    fn count(&self) -> u32 {
        let count = if self.shared.core.rate_keys() { RATE_KEY_NAMES.len() as u32 } else { 0 };
        plugin_kit::trace::log(format_args!("the host asked for the note names ({count})"));
        count
    }

    fn get(&self, index: u32, writer: &mut NoteNameWriter) {
        let Some(rate) = RATE_KEY_NAMES.get(index as usize).filter(|_| self.shared.core.rate_keys()) else { return };
        writer.write(&NoteName {
            name: format!("Wobble {rate}").as_bytes(),
            port: Match::All,
            channel: Match::All,
            key: Match::Specific(u16::from(RATE_KEY) + index as u16),
        });
    }
}

/// None, unless the squash listens ahead to catch the starts of notes.
impl PluginLatencyImpl for MainThread<'_> {
    fn get(&self) -> u32 {
        self.shared.core.latency.load(Ordering::Relaxed)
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
            if core.params.apply_event(event) == Some(params::RATE_KEYS) {
                self.shared.host.request_callback();
            }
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
        input.take(MAX_PATCH_BYTES + 1).read_to_end(&mut bytes)?;
        if bytes.len() as u64 > MAX_PATCH_BYTES {
            return Err(PluginError::Message("the saved state is too large"));
        }
        self.shared.core.load_state(&bytes).map_err(|e| PluginError::Error(Box::new(e)))
    }
}

plugin_kit::export_entry!(SinglePluginEntry<GrowlPlugin>);
