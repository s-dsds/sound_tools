//! State shared by the host-facing plugin, the audio thread and the editor window.
//!
//! [`Core`] owns the instrument and its undo history, the loaded sounds and the mailbox to the audio
//! thread. It has no lifetime ties to the host, so the editor (which on Linux runs on its own thread)
//! can hold it.
//!
//! **Threads.** Methods marked "audio thread" never wait, allocate or free. Everything else may wait
//! briefly on a lock and allocate, and is for the host's main thread, the editor or a background
//! thread. Files are read on background threads, one for the layers and one for the browser's
//! previews.
//!
//! **Memory.** Every `Arc<Program>` and previewed sound the audio thread may hold is also held here,
//! in a [`Retire`], until the audio thread has let go of it, so the audio thread never frees one.

mod history;
mod mailbox;
mod sounds;

use crate::params;
use layers_engine::presets::Preset;
use layers_engine::state::{View, VERSION};
use layers_engine::{Instrument, Program, State, Telemetry, PARAMS};
use plugin_kit::{Edit, Edits, Latest, Params, Retire};
use sample_kit::SampleData;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, Weak};
use std::thread::JoinHandle;

pub use history::HISTORY;
pub use mailbox::{Command, MAILBOX_LIMIT};
pub use sounds::{Sound, Status};

type Callback = Box<dyn Fn() + Send + Sync>;

/// What changed that the host has to be told, on its main thread.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct News {
    pub key_names: bool,
    /// Parameter values changed other than by gestures: a preset or an undo.
    pub values: bool,
    /// The project needs saving.
    pub dirty: bool,
}

pub struct Core {
    me: Weak<Core>,
    pub params: Params,
    /// Parameter changes made in the editor, on their way to the host.
    pub edits: Edits,
    /// The engine's telemetry for the last block.
    pub telemetry: Latest<Telemetry>,
    history: Mutex<history::History>,
    view: Mutex<View>,
    sounds: Mutex<sounds::Sounds>,
    /// Programs handed to the audio thread, until it lets go of them.
    programs: Retire<Program>,
    /// Previewed sounds, likewise.
    previews: Retire<SampleData>,
    /// The program as last built. Its lock also orders publications, so the last one always comes from
    /// the latest instrument.
    program: Mutex<Arc<Program>>,
    /// A program the audio thread has not picked up yet.
    pending: Mutex<Option<Arc<Program>>>,
    commands: Mutex<Vec<Command>>,
    /// The key held down with the mouse.
    pointer: Mutex<Option<u8>>,
    /// Counts previews asked for; one still loading plays only if it is the latest.
    preview_generation: AtomicU64,
    /// The background threads, for [`Core::shutdown`] to wait for.
    workers: Mutex<Vec<JoinHandle<()>>>,
    /// Set by [`Core::shutdown`] (under the `workers` lock): no more background work.
    stopping: AtomicBool,
    /// Parameters the editor is dragging: the host heard their Begin and not yet their End.
    open_params: Mutex<Vec<bool>>,
    revision: AtomicU64,
    key_names: Mutex<Vec<(u8, String)>>,
    news: Mutex<News>,
    waker: Mutex<Option<Callback>>,
    host_notifier: Mutex<Option<Callback>>,
    main_thread_notifier: Mutex<Option<Callback>>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    // A panic elsewhere must not take the whole plugin down with it.
    m.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

impl Core {
    /// A core playing the first factory preset.
    pub fn new() -> Arc<Self> {
        Self::with_state(layers_engine::presets::presets().swap_remove(0).state)
    }

    pub fn with_state(state: State) -> Arc<Self> {
        let core = Arc::new_cyclic(|me| Self {
            me: me.clone(),
            params: params::new(),
            edits: Edits::default(),
            telemetry: Latest::default(),
            history: Mutex::default(),
            view: Mutex::default(),
            sounds: Mutex::default(),
            programs: Retire::default(),
            previews: Retire::default(),
            program: Mutex::default(),
            pending: Mutex::new(None),
            commands: Mutex::new(Vec::with_capacity(MAILBOX_LIMIT + 8)),
            pointer: Mutex::new(None),
            preview_generation: AtomicU64::new(0),
            workers: Mutex::default(),
            stopping: AtomicBool::new(false),
            open_params: Mutex::new(vec![false; PARAMS.len()]),
            revision: AtomicU64::new(0),
            key_names: Mutex::default(),
            news: Mutex::default(),
            waker: Mutex::new(None),
            host_notifier: Mutex::new(None),
            main_thread_notifier: Mutex::new(None),
        });
        core.take_state(state);
        core
    }

    // ---- saved state --------------------------------------------------------------------------

    pub fn save_state(&self) -> Vec<u8> {
        let state = State {
            version: VERSION,
            params: self.param_values(),
            instrument: Instrument::clone(&self.instrument()),
            view: self.view(),
        };
        state.to_json()
    }

    /// Restores a saved state and starts loading its files. The undo history is cleared: it belonged
    /// to the project that was open before. Nothing changes if the state is refused.
    pub fn load_state(&self, bytes: &[u8]) -> Result<(), impl std::error::Error + use<>> {
        State::from_json(bytes).map(|state| self.take_state(state))
    }

    fn take_state(&self, mut state: State) {
        state.instrument.sanitize();
        self.params.load(&state.params);
        *lock(&self.view) = state.view;
        lock(&self.history).restart(state.instrument);
        self.instrument_changed();
    }

    /// Replaces instrument and parameters by a preset's, as one undo step. The next-note parameters
    /// and the volume a song automates are part of that, too: a preset is a whole sound.
    pub fn take_preset(&self, preset: &Preset) {
        self.replace(preset.state.instrument.clone(), Some(preset.state.params.clone()));
    }

    fn param_values(&self) -> BTreeMap<String, f64> {
        self.params.defs().iter().enumerate().map(|(i, d)| (d.key.to_owned(), self.params.get(i))).collect()
    }

    // ---- view ---------------------------------------------------------------------------------

    pub fn view(&self) -> View {
        lock(&self.view).clone()
    }

    pub fn set_view(&self, change: impl FnOnce(&mut View)) {
        change(&mut lock(&self.view));
        self.touch();
    }

    // ---- telling others -----------------------------------------------------------------------

    /// Counter that changes whenever something the editor shows does.
    pub fn revision(&self) -> u64 {
        self.revision.load(Ordering::Relaxed)
    }

    fn touch(&self) {
        self.revision.fetch_add(1, Ordering::Relaxed);
        if let Some(wake) = lock(&self.waker).as_ref() {
            wake();
        }
    }

    /// Called (from any thread) whenever something the editor shows has changed.
    pub fn set_waker(&self, waker: Option<Callback>) {
        *lock(&self.waker) = waker;
    }

    /// Called after the editor queues parameter edits, so the host comes and collects them even when it
    /// is not processing audio.
    pub fn set_host_notifier(&self, notifier: Option<Callback>) {
        *lock(&self.host_notifier) = notifier;
    }

    /// `notifier` asks the host to call the plugin back on its main thread.
    pub fn set_main_thread_notifier(&self, notifier: Option<Callback>) {
        *lock(&self.main_thread_notifier) = notifier;
    }

    /// What the host has to be told, once.
    pub fn take_news(&self) -> News {
        std::mem::take(&mut lock(&self.news))
    }

    fn tell(&self, news: News) {
        {
            let mut held = lock(&self.news);
            held.key_names |= news.key_names;
            held.values |= news.values;
            held.dirty |= news.dirty;
        }
        if let Some(notify) = lock(&self.main_thread_notifier).as_ref() {
            notify();
        }
    }

    /// The keys that play slices, with their names.
    pub fn key_names(&self) -> Vec<(u8, String)> {
        lock(&self.key_names).clone()
    }

    /// Works the key names out anew; true if they changed.
    fn name_keys(&self, instrument: &Instrument) -> bool {
        let mut names = BTreeMap::new();
        for layer in instrument.layers.iter().filter(|l| l.slices.on) {
            for slice in 0..layer.slices.markers.len() {
                if let Some(key) = layer.slices.base_key.checked_add(slice as u8).filter(|k| *k < 128) {
                    names.entry(key).or_insert_with(|| format!("{} {}", layer.label(), slice + 1));
                }
            }
        }
        let names: Vec<_> = names.into_iter().collect();
        let mut held = lock(&self.key_names);
        let changed = *held != names;
        *held = names;
        changed
    }

    // ---- parameters from the editor -----------------------------------------------------------

    /// A parameter change made in the editor: applies it and reports it to the host. A gesture that is
    /// already open is not opened again, nor one that is not open closed.
    pub fn param_edit(&self, index: usize, edit: Edit) {
        {
            let mut open = lock(&self.open_params);
            let Some(open) = open.get_mut(index) else { return };
            match edit {
                Edit::Begin if *open => return,
                Edit::End if !*open => return,
                Edit::Begin => *open = true,
                Edit::End => *open = false,
                Edit::Value(_) => {}
            }
        }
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

    /// The window closes or hides, perhaps in the middle of a drag: lets go of everything it held.
    pub fn editor_gone(&self) {
        self.release_pointer();
        self.stop_preview();
        self.end_gesture();
        let open: Vec<usize> = lock(&self.open_params).iter().enumerate().filter(|(_, open)| **open).map(|(i, _)| i).collect();
        for index in open {
            self.param_edit(index, Edit::End);
        }
    }

    // ---- background work ----------------------------------------------------------------------

    /// Frees what the audio thread has let go of.
    pub fn collect_garbage(&self) {
        self.programs.collect();
        self.previews.collect();
    }

    /// Stops background work and drops every callback into the host or the window. Must be called
    /// before the plugin library can be unloaded: it waits for the file in hand to be read, since a
    /// thread still running the library's code would crash the host.
    pub fn shutdown(&self) {
        let workers: Vec<_> = {
            let mut workers = lock(&self.workers);
            self.stopping.store(true, Ordering::SeqCst);
            workers.drain(..).collect()
        };
        self.preview_generation.fetch_add(1, Ordering::SeqCst);
        self.set_waker(None);
        self.set_host_notifier(None);
        self.set_main_thread_notifier(None);
        for worker in workers {
            let _ = worker.join();
        }
        self.collect_garbage();
    }

    /// Starts `work` on a background thread, which holds the core only weakly. False once
    /// [`Core::shutdown`] has begun, or if there is no thread to be had.
    fn spawn(&self, name: &str, work: impl FnOnce(Weak<Core>) + Send + 'static) -> bool {
        let mut workers = lock(&self.workers);
        if self.stopping.load(Ordering::SeqCst) {
            return false;
        }
        let me = self.me.clone();
        let Ok(handle) = std::thread::Builder::new().name(name.to_owned()).spawn(move || work(me)) else { return false };
        workers.retain(|h| !h.is_finished());
        workers.push(handle);
        true
    }
}

#[cfg(test)]
mod tests;
