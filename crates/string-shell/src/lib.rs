//! The plugin around the four plucked instruments: Upright, Offbeat, Wacka and Roots are this
//! crate with another [`Instrument`] each. So is Dubwise, which has sound going in instead of notes.
//!
//! * [`params`]: the engine's parameters as the host sees them; [`names`]: its key names.
//! * [`sounds`]: the presets, for hosts that list them themselves.
//! * [`core`]: state shared between host, audio thread and editor; undo; presets.
//! * [`processor`]: the audio thread, on top of a [`sound`].
//! * [`editor`]: the window; [`looks`]: what makes it five different windows.
//!
//! This file is the CLAP face: descriptor, ports, parameters, key names and state. The sound
//! itself is made in `crates/string-engine`; see docs/design/strings.md.

pub mod core;
pub mod editor;
pub mod looks;
pub mod names;
pub mod params;
pub mod processor;
pub mod sound;
mod sounds;

pub use looks::Look;
pub use string_engine::Kind;

use crate::core::{Core, MAX_PATCH_BYTES};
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
use clack_extensions::tail::PluginTail;
use clack_plugin::events::spaces::CoreEventSpace;
use clack_plugin::events::Match;
use clack_plugin::plugin::features::{AUDIO_EFFECT, DELAY, INSTRUMENT, REVERB, STEREO, SYNTHESIZER};
use clack_plugin::prelude::*;
use clack_plugin::stream::{InputStream, OutputStream};
use plugin_kit::gui::Gui;
use plugin_kit::sounds::{PluginSounds, Shelf, SoundsAsPresets};
use std::ffi::CStr;
use std::fmt::Write as _;
use std::io::{Read, Write};
use std::marker::PhantomData;
use std::sync::Arc;

/// One of them, as a plugin of its own:
///
/// ```ignore
/// pub struct Roots;
/// impl string_shell::Instrument for Roots { ... }
/// plugin_kit::export_entry!(SinglePluginEntry<string_shell::StringPlugin<Roots>>);
/// ```
pub trait Instrument: 'static {
    const KIND: Kind;
    /// The CLAP id. Never change it: projects are saved with it.
    const ID: &'static str;
    /// One sentence for the host's list of plugins.
    const DESCRIPTION: &'static str;
    fn look() -> &'static Look;
}

/// The plugin of an instrument. Only this knows the instrument as a type; everything behind it
/// takes the [`Kind`] and the [`Look`] as values.
pub struct StringPlugin<I>(PhantomData<fn() -> I>);

impl<I: Instrument> Plugin for StringPlugin<I> {
    type AudioProcessor<'a> = processor::Processor<'a>;
    type Shared<'a> = Shared<'a>;
    type MainThread<'a> = MainThread<'a>;

    fn declare_extensions(builder: &mut PluginExtensions<Self>, _shared: Option<&Shared<'_>>) {
        builder.register::<PluginAudioPorts>().register::<PluginParams>().register::<PluginState>().register::<PluginGui>();
        builder.register::<PluginSounds>().register::<SoundsAsPresets>();
        // Hosts take whatever has a port for notes for an instrument.
        if I::KIND.is_effect() {
            builder.register::<PluginLatency>().register::<PluginTail>();
        } else {
            builder.register::<PluginNotePorts>().register::<PluginNoteName>();
        }
    }
}

impl<I: Instrument> DefaultPluginFactory for StringPlugin<I> {
    fn get_descriptor() -> PluginDescriptor {
        let all = PluginDescriptor::new(I::ID, I::KIND.name())
            .with_vendor("dsds")
            .with_version(env!("CARGO_PKG_VERSION"))
            .with_description(I::DESCRIPTION);
        if I::KIND.is_effect() {
            all.with_features([AUDIO_EFFECT, DELAY, REVERB, STEREO])
        } else {
            all.with_features([INSTRUMENT, SYNTHESIZER, STEREO])
        }
    }

    fn new_shared(host: HostSharedHandle<'_>) -> Result<Shared<'_>, PluginError> {
        Ok(Shared { host, core: Core::new(I::KIND), look: I::look() })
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
        let (core, look) = (Arc::clone(&shared.core), shared.look);
        let gui = Gui::new(I::KIND.name(), editor::WIDTH, editor::HEIGHT, move |waker| {
            let core = Arc::clone(&core);
            core.set_waker(Some(Box::new(move || waker.wake())));
            Editor::new(core, look)
        });
        Ok(MainThread { shared, host, gui, shelf: Shelf::default() })
    }
}

pub struct Shared<'a> {
    host: HostSharedHandle<'a>,
    pub core: Arc<Core>,
    look: &'static Look,
}

impl<'a> PluginShared<'a> for Shared<'a> {}

pub struct MainThread<'a> {
    shared: &'a Shared<'a>,
    host: HostMainThreadHandle<'a>,
    gui: Gui<Editor>,
    shelf: Shelf<sounds::SoundId>,
}

impl<'a> PluginMainThread<'a, Shared<'a>> for MainThread<'a> {
    fn on_main_thread(&self) {
        self.gui.on_main_thread();
        let core = &self.shared.core;
        // Old devices, which the audio thread may not free.
        core.sweep();
        // Everything here is allowed while the plugin is active: the list and the ranges stay.
        let what = match (core.take_names_changed(), core.take_values_changed()) {
            (true, _) => ParamRescanFlags::INFO | ParamRescanFlags::TEXT | ParamRescanFlags::VALUES,
            (false, true) => ParamRescanFlags::VALUES,
            (false, false) => ParamRescanFlags::empty(),
        };
        if !what.is_empty() {
            if let Some(params) = self.shared.host.get_extension::<HostParams>() {
                params.rescan(&self.host, what);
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
        this.shared.core.let_ring();
        this.shared.core.end_gestures();
    },
    on_destroy: {
        this.shared.core.release_pointer();
        this.shared.core.let_ring();
        this.shared.core.end_gestures();
        this.shared.core.set_waker(None);
    },
});

/// The one way out, and the one way in of an effect.
const MAIN_PORT: u32 = 1;
/// Frames an effect is late: it works in steps on a grid of its own, however the host cuts its blocks.
pub const LATENCY: u32 = string_engine::rig::STEP as u32;

impl PluginAudioPortsImpl for MainThread<'_> {
    fn count(&self, is_input: bool) -> u32 {
        u32::from(!is_input || self.shared.core.kind().is_effect())
    }

    fn get(&self, index: u32, is_input: bool, writer: &mut AudioPortInfoWriter) {
        if index < PluginAudioPortsImpl::count(self, is_input) {
            writer.set(&AudioPortInfo {
                id: ClapId::new(MAIN_PORT),
                name: b"Main",
                channel_count: 2,
                flags: AudioPortFlags::IS_MAIN,
                port_type: Some(AudioPortType::STEREO),
                in_place_pair: self.shared.core.kind().is_effect().then(|| ClapId::new(MAIN_PORT)),
            });
        }
    }
}

impl PluginLatencyImpl for MainThread<'_> {
    fn get(&self) -> u32 {
        LATENCY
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

/// The keys beside the instrument's own are named after what they do, for hosts that label their
/// piano roll.
impl PluginNoteNameImpl for MainThread<'_> {
    fn count(&self) -> u32 {
        let core = &self.shared.core;
        let count = names::named_keys(core.kind(), core.right_keys()) as u32;
        plugin_kit::trace::log(format_args!("the host asked for the note names ({count})"));
        count
    }

    fn get(&self, index: u32, writer: &mut NoteNameWriter) {
        let core = &self.shared.core;
        let Some((key, name)) = names::named_key(core.kind(), core.right_keys(), index as usize) else { return };
        writer.write(&NoteName {
            name: name.as_bytes(), port: Match::All, channel: Match::All, key: Match::Specific(u16::from(key)),
        });
    }
}

impl MainThread<'_> {
    /// Index of the parameter with this id, if the instrument shows it.
    fn shown(&self, id: ClapId) -> Option<usize> {
        let core = &self.shared.core;
        core.params.index_of_id(id.get()).filter(|i| params::shows(core.kind(), *i))
    }
}

impl PluginMainThreadParams for MainThread<'_> {
    fn count(&self) -> u32 {
        string_engine::params::exposed(self.shared.core.kind()).len() as u32
    }

    fn get_info(&self, param_index: u32, info: &mut ParamInfoWriter) {
        let core = &self.shared.core;
        if let Some(index) = string_engine::params::exposed(core.kind()).get(param_index as usize) {
            params::write_info(&core.doc().rig, core.kind(), *index, info);
        }
    }

    fn get_value(&self, param_id: ClapId) -> Option<f64> {
        Some(self.shared.core.params.get(self.shown(param_id)?))
    }

    fn value_to_text(&self, param_id: ClapId, value: f64, writer: &mut ParamDisplayWriter) -> std::fmt::Result {
        let core = &self.shared.core;
        let index = self.shown(param_id).ok_or(std::fmt::Error)?;
        writer.write_str(&params::text(&core.doc().rig, core.kind(), index, value))
    }

    fn text_to_value(&self, param_id: ClapId, text: &CStr) -> Option<f64> {
        let core = &self.shared.core;
        params::parse(&core.doc().rig, core.kind(), self.shown(param_id)?, text.to_str().ok()?)
    }

    /// Runs instead of `process` while the plugin is not processing audio.
    fn flush(&self, input: &InputEvents, output: &mut OutputEvents) {
        let core = &self.shared.core;
        for event in input {
            let Some(CoreEventSpace::ParamValue(e)) = event.as_core_event() else { continue };
            if processor::apply(core, e) == Some(params::RIGHT_KEYS) {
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
