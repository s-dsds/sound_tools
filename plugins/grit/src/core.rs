//! State shared by the host-facing plugin, the audio thread and the editor window. It has no lifetime
//! ties to the host, so the editor (which may run on its own thread) can hold it.

use crate::doc::{self, StateError};
use crate::params::{self, DEFS, SOUND};
use grit_engine::{factory_presets, Model, Picture, Preset, Settings, Telemetry};
use plugin_kit::transport::LiveTransport;
use plugin_kit::{Edit, Edits, Latest, Params};
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

type Waker = Box<dyn Fn() + Send + Sync>;

pub struct Core {
    pub params: Params,
    pub edits: Edits,
    pub telemetry: Latest<Telemetry>,
    /// The last moment of sound, for drawing.
    pub picture: Latest<Picture>,
    /// Number of the picture above, to be asked without copying it.
    picture_number: AtomicU32,
    /// Sample rate the sound above has (f64 bits).
    sample_rate: AtomicU64,
    pub transport: LiveTransport,
    pub presets: Vec<Preset>,
    /// Name of the preset last loaded.
    preset: Mutex<Option<String>>,
    waker: Mutex<Option<Waker>>,
    host_notifier: Mutex<Option<Waker>>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    // A panic elsewhere must not take the whole plugin down with it.
    m.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

impl Core {
    pub fn new() -> Arc<Self> {
        Arc::new(Self {
            params: params::new(),
            edits: Edits::default(),
            telemetry: Latest::new(Telemetry { held: -1.0, ..Telemetry::default() }),
            picture: Latest::default(),
            picture_number: AtomicU32::new(0),
            sample_rate: AtomicU64::new(48_000f64.to_bits()),
            transport: LiveTransport::new(DEFS[params::BPM].default),
            presets: factory_presets(),
            preset: Mutex::new(None),
            waker: Mutex::new(None),
            host_notifier: Mutex::new(None),
        })
    }

    pub fn settings(&self) -> Settings {
        params::settings(&self.params)
    }

    // ---- what the audio thread reports --------------------------------------------------------

    /// Audio thread: shows a new picture.
    pub fn show(&self, picture: &Picture) {
        self.picture.store(*picture);
        self.picture_number.store(picture.number, Ordering::Release);
    }

    pub fn set_sample_rate(&self, sample_rate: f64) {
        self.sample_rate.store(sample_rate.to_bits(), Ordering::Relaxed);
    }

    pub fn sample_rate(&self) -> f64 {
        f64::from_bits(self.sample_rate.load(Ordering::Relaxed))
    }

    pub fn picture_number(&self) -> u32 {
        self.picture_number.load(Ordering::Acquire)
    }

    // ---- editor -------------------------------------------------------------------------------

    fn wake(&self) {
        if let Some(wake) = lock(&self.waker).as_ref() {
            wake();
        }
    }

    /// Called (from any thread) whenever something the editor shows has changed.
    pub fn set_waker(&self, waker: Option<Waker>) {
        *lock(&self.waker) = waker;
    }

    /// Called after the editor queues parameter edits, so the host comes and collects them even
    /// when it is not processing audio.
    pub fn set_host_notifier(&self, notifier: Option<Waker>) {
        *lock(&self.host_notifier) = notifier;
    }

    /// A parameter change made in the editor: applies it and reports it to the host.
    pub fn param_edit(&self, index: usize, edit: Edit) {
        self.edits.push(&self.params, index, edit);
        if let Some(notify) = lock(&self.host_notifier).as_ref() {
            notify();
        }
    }

    /// Sets a parameter from the editor as one complete gesture.
    pub fn param_set(&self, index: usize, plain: f64) {
        self.param_edit(index, Edit::Begin);
        self.param_edit(index, Edit::Value(plain));
        self.param_edit(index, Edit::End);
    }

    /// Takes another machine as it is: its own bits, rate and filter.
    pub fn choose_model(&self, model: Model) {
        self.param_set(params::MODEL, model as usize as f64);
        for index in [params::BITS, params::OWN_RATE, params::FILTER] {
            self.param_set(index, 0.0);
        }
    }

    // ---- presets ------------------------------------------------------------------------------

    pub fn load_preset(&self, index: usize) {
        let Some(preset) = self.presets.get(index) else { return };
        for (i, value) in params::values(&preset.settings).into_iter().enumerate() {
            if self.params.get(i) != value {
                self.param_set(i, value);
            }
        }
        *lock(&self.preset) = Some(preset.name.to_owned());
        self.wake();
    }

    /// Name of the preset last loaded.
    pub fn preset_name(&self) -> Option<String> {
        lock(&self.preset).clone()
    }

    /// Index of the preset last loaded, and whether something was changed since.
    pub fn preset(&self) -> Option<(usize, bool)> {
        let name = self.preset_name()?;
        let index = self.presets.iter().position(|p| p.name == name)?;
        let wanted = params::values(&self.presets[index].settings);
        // Holding is playing, not changing.
        let changed = (0..SOUND).any(|i| i != params::HOLD && self.params.get(i) != DEFS[i].sanitize(wanted[i]));
        Some((index, changed))
    }

    // ---- saved state --------------------------------------------------------------------------

    pub fn save_state(&self) -> Vec<u8> {
        doc::save_state(&self.params, self.preset_name().as_deref())
    }

    pub fn load_state(&self, bytes: &[u8]) -> Result<(), StateError> {
        let saved = doc::load_state(bytes)?;
        self.params.load(&saved.params);
        *lock(&self.preset) = saved.preset;
        self.wake();
        Ok(())
    }

    /// Drops every callback into the host or the window. Must be called before the plugin library can be
    /// unloaded.
    pub fn shutdown(&self) {
        self.set_waker(None);
        self.set_host_notifier(None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_preset_is_known_by_name_until_something_changes() {
        let core = Core::new();
        assert_eq!(core.preset(), None);
        core.load_preset(3);
        assert_eq!(core.settings(), core.presets[3].settings);
        assert_eq!(core.preset(), Some((3, false)));
        core.params.set(params::HOLD, 1.0);
        assert_eq!(core.preset(), Some((3, false)), "holding does not count");
        core.params.set(params::DRIVE, 11.0);
        assert_eq!(core.preset(), Some((3, true)));
        let other = Core::new();
        other.load_state(&core.save_state()).unwrap();
        assert_eq!(other.preset(), Some((3, true)));
        core.load_preset(3);
        assert_eq!(core.preset(), Some((3, false)));
        core.load_preset(9_999);
        assert_eq!(core.preset(), Some((3, false)));
    }

    #[test]
    fn a_chosen_machine_comes_with_its_own_bits_rate_and_filter() {
        let core = Core::new();
        core.load_preset(5);
        core.params.set(params::DRIVE, 9.0);
        core.choose_model(Model::Keys8);
        let s = core.settings();
        assert_eq!((s.model, s.bits, s.rate, s.filter), (Model::Keys8, None, None, grit_engine::Filter::Model));
        assert_eq!(s.drive, 9.0, "the rest stays");
    }
}
