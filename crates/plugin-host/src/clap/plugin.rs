//! The main thread's side of a plugin.

use super::convert::{param_value, EventsIn, EventsOut};
use super::host::{AnyThread, AudioThread, ClapHost, MainThread};
use super::processor::Setup;
use super::shared::{AudioWork, Shared, Waker};
use super::sounds::PluginSounds;
use super::{read, Processor};
use crate::{AudioPort, Error, Host, NoteDialect, NoteName, NotePort, ParamInfo, PluginInfo, Result, Sound, Tail};
use clack_extensions::audio_ports::PluginAudioPorts;
use clack_extensions::gui::PluginGui;
use clack_extensions::latency::PluginLatency;
use clack_extensions::note_name::PluginNoteName;
use clack_extensions::note_ports::PluginNotePorts;
use clack_extensions::params::PluginParams;
#[cfg(unix)]
use clack_extensions::posix_fd::PluginPosixFd;
use clack_extensions::state::PluginState;
use clack_extensions::tail::{PluginTail, TailLength};
use clack_extensions::timer::PluginTimer;
use clack_host::events::io::{InputEvents, OutputEvents};
use clack_host::prelude::*;
use std::cell::RefCell;
use std::ffi::CString;
use std::sync::atomic::Ordering::SeqCst;
use std::sync::Arc;

/// What the plugin offers.
pub(super) struct Offers {
    pub audio_ports: Option<PluginAudioPorts>,
    pub note_ports: Option<PluginNotePorts>,
    pub params: Option<PluginParams>,
    pub state: Option<PluginState>,
    pub note_names: Option<PluginNoteName>,
    pub sounds: Option<PluginSounds>,
    pub latency: Option<PluginLatency>,
    pub tail: Option<PluginTail>,
    pub gui: Option<PluginGui>,
    pub timer: Option<PluginTimer>,
    #[cfg(unix)]
    pub fd: Option<PluginPosixFd>,
}

/// An instance of a plugin, on the thread that loaded it: its main thread.
///
/// The lists it returns are read once and kept. When the plugin changes one, [`poll`](Self::poll) reads it again and
/// says so.
///
/// A processor that is still out when this is dropped stays usable, and the plugin then stays in memory for good.
pub struct Plugin {
    /// Never borrowed while something else is: the plugin's callbacks do not come here.
    pub(super) instance: RefCell<PluginInstance<ClapHost>>,
    pub(super) shared: Arc<Shared>,
    pub(super) offers: Offers,
    info: PluginInfo,
    /// Inputs, outputs. None if the plugin does not describe them properly.
    audio_ports: [Option<Vec<AudioPort>>; 2],
    note_ports: [Vec<NotePort>; 2],
    pub(super) params: Vec<ParamInfo>,
    pub(super) note_names: Vec<NoteName>,
    pub(super) sounds: Vec<Sound>,
    pub(super) latency: u32,
    /// Sample rate and largest block, while it is active.
    active: Option<(f64, usize)>,
    /// Values that found no room in the queue to the audio thread.
    pub(super) sets_waiting: Vec<(u32, f64)>,
    /// Parameters that are held in the editor, as far as the application has been told.
    pub(super) gestures: Vec<u32>,
    /// The hand that holds them is gone: say so with the next poll.
    pub(super) end_gestures: bool,
    pub(super) editor_open: bool,
    /// Audio and note ports were read again, and the application has not been told.
    pub(super) ports_changed: [bool; 2],
}

impl Plugin {
    pub(super) fn new(entry: &PluginEntry, info: PluginInfo, host: &Host) -> Result<Self> {
        let failed = |error: &dyn std::error::Error| Error::Create(error.to_string());
        let host = HostInfo::new(&host.name, &host.vendor, &host.url, &host.version).map_err(|error| failed(&error))?;
        let id = CString::new(info.id.as_str()).map_err(|error| failed(&error))?;
        let shared = Arc::new(Shared::new());
        let (any, main) = (AnyThread(shared.clone()), MainThread(shared.clone()));
        let mut instance = PluginInstance::new(move |_| any, move |_| main, entry, &id, &host).map_err(|error| failed(&error))?;
        let plugin = instance.plugin_handle();
        let offers = Offers {
            audio_ports: plugin.get_extension(),
            note_ports: plugin.get_extension(),
            params: plugin.get_extension(),
            state: plugin.get_extension(),
            note_names: plugin.get_extension(),
            sounds: plugin.get_extension(),
            latency: plugin.get_extension(),
            tail: plugin.get_extension(),
            gui: plugin.get_extension(),
            timer: plugin.get_extension(),
            #[cfg(unix)]
            fd: plugin.get_extension(),
        };
        let mut plugin = Self {
            instance: RefCell::new(instance),
            shared,
            offers,
            info,
            audio_ports: [None, None],
            note_ports: Default::default(),
            params: Vec::new(),
            note_names: Vec::new(),
            sounds: Vec::new(),
            latency: 0,
            active: None,
            sets_waiting: Vec::new(),
            gestures: Vec::new(),
            end_gestures: false,
            editor_open: false,
            ports_changed: [false; 2],
        };
        plugin.read_ports();
        plugin.read_params();
        plugin.read_note_names();
        plugin.read_sounds();
        Ok(plugin)
    }

    /// Calls something of the plugin.
    pub(super) fn call<R>(&self, call: impl FnOnce(&PluginMainThreadHandle) -> R) -> R {
        call(&self.instance.borrow_mut().plugin_handle())
    }

    pub(super) fn read_ports(&mut self) {
        self.audio_ports = [true, false].map(|input| self.call(|p| read::audio_ports(self.offers.audio_ports, p, input)));
        self.note_ports = [true, false].map(|input| self.call(|p| read::note_ports(self.offers.note_ports, p, input)));
    }

    pub(super) fn read_changed_ports(&mut self) {
        let flags = [&self.shared.audio_ports_rescan, &self.shared.note_ports_rescan];
        for (changed, flags) in self.ports_changed.iter_mut().zip(flags) {
            *changed |= flags.swap(0, SeqCst) != 0;
        }
        self.read_ports();
    }

    pub(super) fn read_params(&mut self) {
        self.params = self.call(|p| read::params(self.offers.params, p));
    }

    pub(super) fn read_note_names(&mut self) {
        self.note_names = self.call(|p| read::note_names(self.offers.note_names, p));
    }

    pub(super) fn read_latency(&mut self) {
        self.latency = self.offers.latency.map_or(0, |latency| self.call(|p| latency.get(p)));
    }

    /// Called whenever [`poll`](Self::poll) has something to do, at most once between two polls. It runs on any
    /// thread, also the audio thread, so it must neither lock nor allocate, and it cannot call the plugin: it should
    /// just make the main thread's event loop turn.
    pub fn set_waker(&self, waker: Box<dyn Fn() + Send + Sync>) {
        let waker: Waker = waker;
        self.shared.set_waker(waker);
    }

    pub fn info(&self) -> &PluginInfo {
        &self.info
    }

    pub fn audio_inputs(&self) -> &[AudioPort] {
        self.audio_ports[0].as_deref().unwrap_or(&[])
    }

    pub fn audio_outputs(&self) -> &[AudioPort] {
        self.audio_ports[1].as_deref().unwrap_or(&[])
    }

    /// An effect may have these too. It is then played with notes.
    pub fn note_inputs(&self) -> &[NotePort] {
        &self.note_ports[0]
    }

    pub fn note_outputs(&self) -> &[NotePort] {
        &self.note_ports[1]
    }

    /// In the plugin's order.
    pub fn params(&self) -> &[ParamInfo] {
        &self.params
    }

    pub fn param(&self, id: u32) -> Option<&ParamInfo> {
        self.params.iter().find(|param| param.id == id)
    }

    /// Where the parameter stands now. A value that was just set shows once the plugin has seen it: at once while
    /// it is not active, and else after the next block.
    pub fn param_value(&self, id: u32) -> Option<f64> {
        let (params, id) = (self.offers.params?, ClapId::from_raw(id)?);
        self.call(|p| params.get_value(p, id))
    }

    /// How the plugin writes a value. Never format values any other way.
    pub fn param_text(&self, id: u32, value: f64) -> Option<String> {
        let (params, id) = (self.offers.params?, ClapId::from_raw(id)?);
        let mut buffer = [0; 256];
        let text = self.call(|p| params.value_to_text(p, id, value, &mut buffer).ok().map(|text| text.to_vec()))?;
        Some(String::from_utf8_lossy(&text).into_owned())
    }

    /// The value the user means by a text.
    pub fn param_from_text(&self, id: u32, text: &str) -> Option<f64> {
        let (params, id, text) = (self.offers.params?, ClapId::from_raw(id)?, CString::new(text).ok()?);
        self.call(|p| params.text_to_value(p, id, &text)).filter(|value| value.is_finite())
    }

    /// Sets a parameter to a plain value, kept to its range and steps. While the plugin is active this happens with
    /// the next block or [`Processor::flush`]. No value is lost if there are more than fit in between.
    pub fn set_param(&mut self, id: u32, value: f64) -> Result<()> {
        let param = self.param(id).ok_or(Error::UnknownParam(id))?;
        if param.flags.read_only {
            return Err(Error::ReadOnlyParam(id));
        }
        if !value.is_finite() {
            return Err(Error::Refused("a value that is not a number"));
        }
        let value = if param.flags.stepped { value.round() } else { value };
        // Not `clamp`, which panics if a plugin mixes up the two.
        self.sets_waiting.push((id, value.max(param.min).min(param.max)));
        self.send_sets();
        Ok(())
    }

    /// Passes on the values that were set: all of them now, or as many as the queue has room for.
    pub(super) fn send_sets(&mut self) {
        if self.active.is_none() {
            let sets = self.take_sets();
            if !sets.is_empty() {
                self.flush(&sets);
            }
            return;
        }
        let sent = self.sets_waiting.iter().take_while(|set| self.shared.sets.push(**set).is_ok()).count();
        self.sets_waiting.drain(..sent);
        if !self.sets_waiting.is_empty() {
            self.shared.sets_waiting.store(true, SeqCst);
        }
    }

    /// The values that have not reached the plugin yet. Set before a state or a sound came, they are not to be applied
    /// on top of it.
    pub(super) fn take_sets(&mut self) -> Vec<(u32, f64)> {
        std::iter::from_fn(|| self.shared.sets.pop()).chain(self.sets_waiting.drain(..)).collect()
    }

    /// Exchanges values with a plugin that is not active.
    pub(super) fn flush(&mut self, sets: &[(u32, f64)]) {
        let Some(params) = self.offers.params else { return };
        let mut instance = self.instance.borrow_mut();
        let Some(mut plugin) = instance.inactive_plugin_handle() else { return };
        let mut events = EventsIn::with_capacity(sets.len());
        sets.iter().for_each(|&(id, value)| events.push(param_value(0, false, id, value)));
        let mut out = EventsOut { shared: &self.shared, list: None, offset: 0, last: 0 };
        params.flush(&mut plugin, &InputEvents::from_buffer(&events), &mut OutputEvents::from_buffer(&mut out));
    }

    pub fn has_state(&self) -> bool {
        self.offers.state.is_some()
    }

    /// Everything the plugin needs to sound the same again. While it is active, a value set since the last block may
    /// be missing.
    pub fn save_state(&self) -> Result<Vec<u8>> {
        let state = self.offers.state.ok_or(Error::NotOffered("state"))?;
        let mut bytes = Vec::new();
        self.call(|p| state.save(p, &mut bytes)).map_err(|_| Error::Refused("to save its state"))?;
        Ok(bytes)
    }

    /// Also allowed while it plays. Afterwards all values, names of parameters and names of keys may be others; the
    /// lists here are already the new ones.
    pub fn load_state(&mut self, mut bytes: &[u8]) -> Result<()> {
        let state = self.offers.state.ok_or(Error::NotOffered("state"))?;
        self.take_sets();
        self.call(|p| state.load(p, &mut bytes)).map_err(|_| Error::Refused("the state"))?;
        self.read_params();
        self.read_note_names();
        Ok(())
    }

    /// See [`NoteName::find`].
    pub fn note_names(&self) -> &[NoteName] {
        &self.note_names
    }

    /// In frames. Known once the plugin is active, and may be another after each activation.
    pub fn latency(&self) -> u32 {
        self.latency
    }

    /// None if the plugin does not say. As of the last block.
    pub fn tail(&self) -> Option<Tail> {
        self.offers.tail?;
        Some(match TailLength::from_raw(self.shared.tail.load(SeqCst)) {
            TailLength::Finite(frames) => Tail::Frames(frames),
            TailLength::Infinite => Tail::Endless,
        })
    }

    pub fn is_active(&self) -> bool {
        self.active.is_some()
    }

    /// Gets the plugin ready to play. `max_frames` is the length up to which a block is given to it in one piece.
    pub fn activate(&mut self, sample_rate: f64, max_frames: usize) -> Result<Processor> {
        if self.is_active() {
            return Err(Error::StillActive);
        }
        let possible = sample_rate.is_finite() && sample_rate > 0.0 && (1..=1 << 24).contains(&max_frames);
        if !possible {
            return Err(Error::BadConfiguration);
        }
        // They may have changed while the plugin was active, and must be right now.
        self.read_changed_ports();
        let [Some(inputs), Some(outputs)] = &self.audio_ports else { return Err(Error::Refused("to describe its audio ports")) };
        let channels = |ports: &[AudioPort]| ports.iter().map(|port| port.channels).collect();
        let midi_only = |port: &NotePort| !port.supports(NoteDialect::Clap) && port.supports(NoteDialect::Midi);
        let setup = Setup {
            params: self.offers.params,
            tail: self.offers.tail,
            sample_rate,
            max_frames,
            inputs: channels(inputs),
            outputs: channels(outputs),
            midi_only: self.note_ports[0].iter().map(midi_only).collect(),
        };
        let configuration = PluginAudioConfiguration { sample_rate, min_frames_count: 1, max_frames_count: max_frames as u32 };
        let audio = AudioThread(self.shared.clone());
        let activated = self.instance.get_mut().activate(move |_, _| audio, configuration);
        let mut plugin = PluginAudioProcessor::from(activated.map_err(|_| Error::Refused("to be activated"))?);
        self.active = Some((sample_rate, max_frames));
        self.read_latency();
        if let Some(tail) = self.offers.tail {
            self.shared.tail.store(tail.get(&plugin.plugin_handle()).to_raw(), SeqCst);
        }
        Ok(Processor::new(plugin, self.shared.clone(), setup))
    }

    /// Takes the processor back from the audio thread, which should have called [`Processor::stop`] before.
    pub fn deactivate(&mut self, processor: Processor) -> Result<()> {
        if !processor.belongs_to(self.instance.get_mut()) {
            return Err(Error::WrongProcessor);
        }
        {
            let _audio = AudioWork::begin();
            drop(processor.into_plugin().into_stopped());
        }
        self.deactivate_dropped()
    }

    /// The same for a processor that was dropped, wherever that was.
    pub fn deactivate_dropped(&mut self) -> Result<()> {
        if !self.is_active() {
            return Err(Error::NotActive);
        }
        self.instance.get_mut().try_deactivate().map_err(|_| Error::StillActive)?;
        self.active = None;
        self.end_gestures = true;
        self.shared.wake();
        // Values that were still on their way.
        self.send_sets();
        Ok(())
    }

    /// Answers [`Notice::RestartWanted`](crate::Notice::RestartWanted). If this fails the plugin is not active.
    pub fn restart(&mut self, processor: Processor) -> Result<Processor> {
        let (sample_rate, max_frames) = self.active.ok_or(Error::NotActive)?;
        self.deactivate(processor)?;
        self.shared.restart.store(false, SeqCst);
        self.activate(sample_rate, max_frames)
    }
}

impl Drop for Plugin {
    fn drop(&mut self) {
        self.close_editor();
    }
}
