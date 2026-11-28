//! Scratch: a vinyl scratch sampler.
//!
//! * [`params`]: the automatable controls.
//! * [`doc`]: cues, moves, settings and the saved-state format.
//! * [`core`]: state shared between host, audio thread and editor.
//! * [`processor`]: the audio thread.
//!
//! This file is the CLAP face of the plugin: descriptor, ports, parameters and state.

pub mod core;
pub mod doc;
pub mod params;
pub mod processor;

use crate::core::Core;
use clack_extensions::audio_ports::{
    AudioPortFlags, AudioPortInfo, AudioPortInfoWriter, AudioPortType, PluginAudioPorts, PluginAudioPortsImpl,
};
use clack_extensions::note_ports::{
    NoteDialect, NoteDialects, NotePortInfo, NotePortInfoWriter, PluginNotePorts, PluginNotePortsImpl,
};
use clack_extensions::params::{ParamDisplayWriter, ParamInfoWriter, PluginMainThreadParams, PluginParams};
use clack_extensions::state::{PluginState, PluginStateImpl};
use clack_plugin::plugin::features::{INSTRUMENT, SAMPLER, STEREO};
use clack_plugin::prelude::*;
use clack_plugin::stream::{InputStream, OutputStream};
use std::ffi::CStr;
use std::io::{Read, Write};
use std::sync::Arc;

pub const PLUGIN_ID: &str = "com.dsds.scratch";
pub const PLUGIN_NAME: &str = "Scratch";
/// Largest saved state accepted, to bound memory on a corrupt stream.
const MAX_STATE_BYTES: u64 = 16 * 1024 * 1024;

pub struct ScratchPlugin;

impl Plugin for ScratchPlugin {
    type AudioProcessor<'a> = processor::Processor<'a>;
    type Shared<'a> = Shared<'a>;
    type MainThread<'a> = MainThread<'a>;

    fn declare_extensions(builder: &mut PluginExtensions<Self>, _shared: Option<&Shared<'_>>) {
        builder
            .register::<PluginAudioPorts>()
            .register::<PluginNotePorts>()
            .register::<PluginParams>()
            .register::<PluginState>();
    }
}

impl DefaultPluginFactory for ScratchPlugin {
    fn get_descriptor() -> PluginDescriptor {
        PluginDescriptor::new(PLUGIN_ID, PLUGIN_NAME)
            .with_vendor("dsds")
            .with_version(env!("CARGO_PKG_VERSION"))
            .with_description("Vinyl scratch sampler: cue points, editable scratch moves, live modifiers.")
            .with_features([INSTRUMENT, SAMPLER, STEREO])
    }

    fn new_shared(host: HostSharedHandle<'_>) -> Result<Shared<'_>, PluginError> {
        Ok(Shared { host, core: Core::new() })
    }

    fn new_main_thread<'a>(
        _host: HostMainThreadHandle<'a>,
        shared: &'a Shared<'a>,
    ) -> Result<MainThread<'a>, PluginError> {
        Ok(MainThread { shared })
    }
}

pub struct Shared<'a> {
    #[allow(dead_code, reason = "used once the editor needs to talk to the host")]
    host: HostSharedHandle<'a>,
    pub core: Arc<Core>,
}

impl<'a> PluginShared<'a> for Shared<'a> {}

pub struct MainThread<'a> {
    shared: &'a Shared<'a>,
}

impl<'a> PluginMainThread<'a, Shared<'a>> for MainThread<'a> {}

impl Drop for MainThread<'_> {
    fn drop(&mut self) {
        // Background threads run code from this library; they must be gone before it is unloaded.
        self.shared.core.shutdown();
    }
}

impl PluginAudioPortsImpl for MainThread<'_> {
    fn count(&self, is_input: bool) -> u32 {
        u32::from(!is_input)
    }

    fn get(&self, index: u32, is_input: bool, writer: &mut AudioPortInfoWriter) {
        if !is_input && index == 0 {
            writer.set(&AudioPortInfo {
                id: ClapId::new(1),
                name: b"Output",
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
                name: b"Keys",
                supported_dialects: NoteDialects::CLAP | NoteDialects::MIDI,
                preferred_dialect: Some(NoteDialect::Midi),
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
            if core.params.apply_event(event) == Some(params::CUE) {
                core.send(core::Command::SelectCue(core.params.get(params::CUE) as usize));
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
        input.take(MAX_STATE_BYTES).read_to_end(&mut bytes)?;
        self.shared.core.load_state(&bytes).map_err(|e| PluginError::Error(Box::new(e)))
    }
}

clack_export_entry!(SinglePluginEntry<ScratchPlugin>);
