//! State shared by the host's side, the audio thread and the window. No ties to the host's lifetimes, so the
//! window, which may run on its own thread, can hold it.

use crate::{params, state};
use finish_engine::{presets, Finish, Preset, Settings, Telemetry, Watch};
use plugin_kit::{Edit, Edits, Latest, Params};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

type Waker = Box<dyn Fn() + Send + Sync>;

pub struct Core {
    pub params: Params,
    pub edits: Edits,
    /// The meters after the last block.
    pub telemetry: Latest<Telemetry>,
    /// Published by the audio processor when it is activated.
    watch: Mutex<Option<Arc<Watch>>>,
    latency: AtomicU32,
    /// The window wants the meters of everything so far to begin anew.
    forget: AtomicBool,
    /// The preset the settings were made from.
    preset: Mutex<String>,
    revision: AtomicU64,
    waker: Mutex<Option<Waker>>,
    host_notifier: Mutex<Option<Waker>>,
    /// A preset was loaded and the host has not been told.
    preset_loaded: AtomicBool,
    main_thread_notifier: Mutex<Option<Waker>>,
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
            telemetry: Latest::default(),
            watch: Mutex::new(None),
            latency: AtomicU32::new(Finish::new(48_000.0).latency() as u32),
            forget: AtomicBool::new(false),
            preset: Mutex::new(presets()[0].name.to_owned()),
            revision: AtomicU64::new(0),
            waker: Mutex::new(None),
            host_notifier: Mutex::new(None),
            preset_loaded: AtomicBool::new(false),
            main_thread_notifier: Mutex::new(None),
        })
    }

    pub fn settings(&self) -> Settings {
        params::settings(&self.params)
    }

    /// The name of the preset last chosen, and whether the settings are still as it made them.
    pub fn preset(&self) -> (String, bool) {
        let name = lock(&self.preset).clone();
        let same = finish_engine::presets::find(&name).is_some_and(|p| p.settings() == self.settings());
        (name, same)
    }

    /// Takes all settings from a preset. The host reads the values anew: these are no moves of a hand that it
    /// should write down one by one.
    pub fn load_preset(&self, preset: &Preset) {
        let settings = preset.settings();
        for i in 0..self.params.len() {
            self.params.set(i, settings.get(i));
        }
        preset.name.clone_into(&mut lock(&self.preset));
        self.preset_loaded.store(true, Ordering::Release);
        if let Some(notify) = lock(&self.main_thread_notifier).as_ref() {
            notify();
        }
        self.touch();
    }

    /// Whether a preset was loaded since this was last asked.
    pub fn take_preset_loaded(&self) -> bool {
        self.preset_loaded.swap(false, Ordering::AcqRel)
    }

    pub fn save_state(&self) -> Vec<u8> {
        state::save(&self.params, &lock(&self.preset))
    }

    pub fn load_state(&self, bytes: &[u8]) -> Result<(), state::StateError> {
        let (values, preset) = state::load(bytes)?;
        self.params.load(&values);
        *lock(&self.preset) = preset;
        self.touch();
        Ok(())
    }

    // ---- what the audio thread reports --------------------------------------------------------

    /// Main thread: an effect was made for the audio thread. True if its latency is not what it was before.
    pub fn activated(&self, finish: &Finish) -> bool {
        *lock(&self.watch) = Some(finish.watch());
        let late = finish.latency() as u32;
        let before = self.latency.swap(late, Ordering::Relaxed);
        self.touch();
        before != late
    }

    /// The recent past of the sound, once audio has been activated.
    pub fn watch(&self) -> Option<Arc<Watch>> {
        lock(&self.watch).clone()
    }

    pub fn latency(&self) -> u32 {
        self.latency.load(Ordering::Relaxed)
    }

    /// Audio thread: whether [`Self::forget`] was called since this was last asked.
    pub fn take_forget(&self) -> bool {
        self.forget.swap(false, Ordering::Relaxed)
    }

    // ---- editor -------------------------------------------------------------------------------

    /// Counter that changes whenever a preset or a state is loaded or audio is activated.
    pub fn revision(&self) -> u64 {
        self.revision.load(Ordering::Relaxed)
    }

    /// Everything heard so far does not count any more: loudness and the highest peak begin anew.
    pub fn forget(&self) {
        self.forget.store(true, Ordering::Relaxed);
    }

    fn touch(&self) {
        self.revision.fetch_add(1, Ordering::Relaxed);
        if let Some(wake) = lock(&self.waker).as_ref() {
            wake();
        }
    }

    /// Called (from any thread) whenever something the window shows has changed.
    pub fn set_waker(&self, waker: Option<Waker>) {
        *lock(&self.waker) = waker;
    }

    /// Called after the window queues parameter edits, so the host comes and collects them even when it is
    /// not processing audio.
    pub fn set_host_notifier(&self, notifier: Option<Waker>) {
        *lock(&self.host_notifier) = notifier;
    }

    /// Called (from any thread) when the host's main thread has something to do, see [`Self::take_preset_loaded`].
    pub fn set_main_thread_notifier(&self, notifier: Option<Waker>) {
        *lock(&self.main_thread_notifier) = notifier;
    }

    /// A parameter change made in the window: applies it and reports it to the host.
    pub fn param_edit(&self, index: usize, edit: Edit) {
        self.edits.push(&self.params, index, edit);
        if let Some(notify) = lock(&self.host_notifier).as_ref() {
            notify();
        }
    }

    /// Sets a parameter as one complete gesture.
    pub fn param_set(&self, index: usize, plain: f64) {
        self.param_edit(index, Edit::Begin);
        self.param_edit(index, Edit::Value(plain));
        self.param_edit(index, Edit::End);
    }

    /// Lets go of everything that belongs to the host.
    pub fn shutdown(&self) {
        self.set_waker(None);
        self.set_host_notifier(None);
        self.set_main_thread_notifier(None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use finish_engine::params::DRIVE;

    #[test]
    fn a_preset_is_known_by_its_name_until_something_moves() {
        let core = Core::new();
        assert_eq!(core.preset(), ("Only the Limiter".to_owned(), true));
        let preset = finish_engine::presets::find("Bass Music").unwrap();
        core.load_preset(preset);
        assert_eq!((core.settings(), core.preset()), (preset.settings(), ("Bass Music".to_owned(), true)));
        assert!(core.take_preset_loaded() && !core.take_preset_loaded(), "said once");
        core.param_set(DRIVE, 0.5);
        assert_eq!(core.preset(), ("Bass Music".to_owned(), false));

        let other = Core::new();
        other.load_state(&core.save_state()).unwrap();
        assert_eq!((other.settings(), other.preset()), (core.settings(), core.preset()));
        assert!(other.load_state(b"nonsense").is_err());
        assert_eq!(other.settings(), core.settings(), "a damaged state changes nothing");
    }
}
