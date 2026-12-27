//! Pads: an MPC-style drum instrument. 64 pads in four banks, each stacking synthesized drums
//! and samples, played from the keyboard (pad 1 on C2 by default), with sixteen stereo outputs.
//!
//! * [`params`]: the automatable controls.
//! * [`doc`]: the kit and its keys, the operations the editor performs on it, and the
//!   saved-state format.
//! * [`pool`]: the decoded samples.
//! * [`sounds`]: the ready-made kits, for hosts that list them themselves.
//! * [`core`]: state shared between host, audio thread and editor; undo; background loading.
//! * [`processor`]: the audio thread.
//! * [`editor`]: the window.
//!
//! This file is the CLAP face of the plugin: descriptor, ports, parameters, key names and state.
//!
//! Test aid: with `PADS_FILL_BANKS=1` in the host's environment a new instance starts with the
//! factory kit on every bank instead of bank A only, so hosts whose test notes fall above bank A
//! (OTAkit's headless test plays keys 55 to 72) are heard. See [`core::Core::new`].

pub mod core;
pub mod doc;
pub mod editor;
pub mod params;
pub mod pool;
pub mod preview;
pub mod processor;
mod sounds;

use crate::core::Core;
use crate::editor::Editor;
use clack_extensions::audio_ports::{
    AudioPortFlags, AudioPortInfo, AudioPortInfoWriter, AudioPortType, PluginAudioPorts, PluginAudioPortsImpl,
};
use clack_extensions::gui::PluginGui;
use clack_extensions::note_name::{HostNoteName, NoteName, NoteNameWriter, PluginNoteName, PluginNoteNameImpl};
use clack_extensions::note_ports::{
    NoteDialect, NoteDialects, NotePortInfo, NotePortInfoWriter, PluginNotePorts, PluginNotePortsImpl,
};
use clack_extensions::params::{HostParams, ParamDisplayWriter, ParamInfoWriter, PluginMainThreadParams, PluginParams};
use clack_extensions::state::{HostState, PluginState, PluginStateImpl};
use clack_plugin::events::Match;
use clack_plugin::plugin::features::{DRUM_MACHINE, INSTRUMENT, SAMPLER, STEREO, SYNTHESIZER};
use clack_plugin::prelude::*;
use clack_plugin::stream::{InputStream, OutputStream};
use pads_engine::OUTPUTS;
use plugin_kit::gui::Gui;
use plugin_kit::sounds::{PluginSounds, Shelf, SoundsAsPresets};
use std::ffi::CStr;
use std::io::{Read, Write};
use std::sync::Arc;

pub const PLUGIN_ID: &str = "com.dsds.pads";
pub const PLUGIN_NAME: &str = "Pads";
/// Largest saved state accepted, to bound memory on a corrupt stream.
const MAX_STATE_BYTES: u64 = 16 * 1024 * 1024;
/// The output ports, by engine bus: the main output, then the fifteen extra ones.
pub const OUTPUT_NAMES: [&str; OUTPUTS] = [
    "Main", "Out 2", "Out 3", "Out 4", "Out 5", "Out 6", "Out 7", "Out 8", "Out 9", "Out 10", "Out 11", "Out 12", "Out 13",
    "Out 14", "Out 15", "Out 16",
];

pub struct PadsPlugin;

impl Plugin for PadsPlugin {
    type AudioProcessor<'a> = processor::Processor<'a>;
    type Shared<'a> = Shared<'a>;
    type MainThread<'a> = MainThread<'a>;

    fn declare_extensions(builder: &mut PluginExtensions<Self>, _shared: Option<&Shared<'_>>) {
        builder
            .register::<PluginAudioPorts>()
            .register::<PluginNotePorts>()
            .register::<PluginNoteName>()
            .register::<PluginParams>()
            .register::<PluginState>()
            .register::<PluginGui>()
            .register::<PluginSounds>()
            .register::<SoundsAsPresets>();
    }
}

impl DefaultPluginFactory for PadsPlugin {
    fn get_descriptor() -> PluginDescriptor {
        PluginDescriptor::new(PLUGIN_ID, PLUGIN_NAME)
            .with_vendor("dsds")
            .with_version(env!("CARGO_PKG_VERSION"))
            .with_description("Drum instrument: 64 pads of layered synthesized drums and samples, choke groups, sixteen outputs.")
            .with_features([INSTRUMENT, DRUM_MACHINE, SAMPLER, SYNTHESIZER, STEREO])
    }

    fn new_shared(host: HostSharedHandle<'_>) -> Result<Shared<'_>, PluginError> {
        Ok(Shared { host, core: Core::new() })
    }

    fn new_main_thread<'a>(
        host: HostMainThreadHandle<'a>,
        shared: &'a Shared<'a>,
    ) -> Result<MainThread<'a>, PluginError> {
        // Renaming pads and editing the kit change what the host must hear about (key names, the
        // project needing a save); it hears in `on_main_thread`.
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
    shelf: Shelf<usize>,
}

impl<'a> PluginMainThread<'a, Shared<'a>> for MainThread<'a> {
    fn on_main_thread(&self) {
        self.gui.on_main_thread();
        let core = &self.shared.core;
        if core.take_key_names_changed() {
            if let Some(note_names) = self.shared.host.get_extension::<HostNoteName>() {
                note_names.changed(&self.host);
            }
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
        this.shared.core.stop_audition();
        this.shared.core.end_gestures();
    },
    on_destroy: {
        this.shared.core.release_pointer();
        this.shared.core.stop_audition();
        this.shared.core.end_gestures();
        this.shared.core.set_waker(None);
    },
});

impl PluginAudioPortsImpl for MainThread<'_> {
    fn count(&self, is_input: bool) -> u32 {
        if is_input {
            0
        } else {
            OUTPUTS as u32
        }
    }

    fn get(&self, index: u32, is_input: bool, writer: &mut AudioPortInfoWriter) {
        let Some(name) = OUTPUT_NAMES.get(index as usize).filter(|_| !is_input) else { return };
        writer.set(&AudioPortInfo {
            id: ClapId::new(index + 1),
            name: name.as_bytes(),
            channel_count: 2,
            flags: if index == 0 { AudioPortFlags::IS_MAIN } else { AudioPortFlags::empty() },
            port_type: Some(AudioPortType::STEREO),
            in_place_pair: None,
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
                id: ClapId::new(1),
                name: b"Pads",
                supported_dialects: NoteDialects::CLAP | NoteDialects::MIDI,
                preferred_dialect: Some(NoteDialect::Midi),
            });
        }
    }
}

/// Each key that plays a pad is named after the pad, for hosts that label their piano roll.
impl PluginNoteNameImpl for MainThread<'_> {
    fn count(&self) -> u32 {
        let count = self.shared.core.key_names().len() as u32;
        plugin_kit::trace::log(format_args!("the host asked for the note names ({count})"));
        count
    }

    fn get(&self, index: u32, writer: &mut NoteNameWriter) {
        if let Some((key, name)) = self.shared.core.key_names().get(index as usize) {
            writer.write(&NoteName {
                name: name.as_bytes(),
                port: Match::All,
                channel: Match::All,
                key: Match::Specific(u16::from(*key)),
            });
        }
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

plugin_kit::export_entry!(SinglePluginEntry<PadsPlugin>);
