//! State shared by the host-facing plugin, the audio thread and the editor window.
//!
//! [`Core`] owns the current sound and its undo history, the preset library and the mailbox to
//! the audio thread, and carries what the audio thread reports back. It has no lifetime ties to
//! the host, so the editor (which on Linux runs on its own thread) can hold it.
//!
//! **The sound** is a name, a category and the parameter values. The values live in
//! [`Core::params`], lock-free, because the host, the audio thread and the editor all write them.
//!
//! **Threads.** Methods marked "audio thread" never wait, allocate or free; everything else may
//! wait briefly on a lock and allocate, and is for the host's main thread, the editor or the
//! thread that reads the preset folder.

mod history;
mod library;
mod mailbox;

use crate::params;
use horns_engine::params::Values;
use horns_engine::{Patch, PatchError, Telemetry};
use plugin_kit::{Edits, Latest, Params};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU16, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, TryLockError, Weak};
use std::thread::JoinHandle;

pub use history::HISTORY;
pub use library::{user_folder, Preset, PresetError, PresetId, EXTENSION};
pub use mailbox::{Command, MAILBOX_LIMIT};

use history::History;

/// Largest saved state or preset file read, to bound memory on a corrupt one.
pub const MAX_PATCH_BYTES: u64 = 4 * 1024 * 1024;

type Waker = Box<dyn Fn() + Send + Sync>;

pub struct Core {
    me: Weak<Core>,
    /// The parameter values, by index in `horns_engine::params::table()`. Read them freely; to
    /// change one from the editor use [`Core::param_edit`], so the host and undo know.
    pub params: Params,
    /// Parameter changes made in the editor, on their way to the host.
    pub edits: Edits,
    /// What the engine last reported. See also [`Core::take_peaks`].
    pub telemetry: Latest<Telemetry>,
    /// Output peaks gathered since the editor last asked (f32 bits).
    peaks: [AtomicU32; 2],
    history: Mutex<History>,
    /// Held while many values change at once, so the audio thread never plays half a preset.
    turning: Mutex<()>,
    commands: Mutex<Vec<Command>>,
    library: Mutex<library::Library>,
    /// Where the user's presets are, if anywhere.
    folder: Option<PathBuf>,
    /// The threads reading the folder, for [`Core::shutdown`] to wait for.
    workers: Mutex<Vec<JoinHandle<()>>>,
    /// Set by [`Core::shutdown`] (under the `workers` lock): no more background work.
    stopping: AtomicBool,
    revision: AtomicU64,
    /// The key held down with the mouse, or [`NO_KEY`].
    pointer: AtomicU16,
    /// The pitch wheel on screen is away from its middle.
    pointer_bend: AtomicBool,
    waker: Mutex<Option<Waker>>,
    host_notifier: Mutex<Option<Waker>>,
    main_thread_notifier: Mutex<Option<Waker>>,
    /// Values changed behind the host's back; it has not been told yet.
    values_changed: AtomicBool,
    /// The sound changed and the host has not been told that the project needs saving.
    state_dirty: AtomicBool,
    /// The list of presets is another one and the host has not been told.
    presets_changed: AtomicBool,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    // A panic elsewhere must not take the whole plugin down with it.
    m.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

const NO_KEY: u16 = u16::MAX;

impl Core {
    /// A core with the init sound, and the user's presets in [`user_folder`].
    pub fn new() -> Arc<Self> {
        Self::with_folder(user_folder())
    }

    /// The same with the user's presets in `folder` (None: they cannot be saved). The folder is
    /// made when the first preset is saved.
    pub fn with_folder(folder: Option<PathBuf>) -> Arc<Self> {
        let patch = Patch::init();
        let core = Arc::new_cyclic(|me| Self {
            me: me.clone(),
            params: params::new(),
            edits: Edits::default(),
            telemetry: Latest::default(),
            peaks: [AtomicU32::new(0), AtomicU32::new(0)],
            history: Mutex::new(History::new(&patch, library::factory_id(&patch))),
            turning: Mutex::new(()),
            commands: Mutex::new(Vec::with_capacity(MAILBOX_LIMIT + 8)),
            library: Mutex::new(library::Library::new()),
            folder,
            workers: Mutex::new(Vec::new()),
            stopping: AtomicBool::new(false),
            revision: AtomicU64::new(0),
            pointer: AtomicU16::new(NO_KEY),
            pointer_bend: AtomicBool::new(false),
            waker: Mutex::new(None),
            host_notifier: Mutex::new(None),
            main_thread_notifier: Mutex::new(None),
            values_changed: AtomicBool::new(false),
            state_dirty: AtomicBool::new(false),
            presets_changed: AtomicBool::new(false),
        });
        core.rescan_presets();
        core
    }

    // ---- the audio thread ---------------------------------------------------------------------

    /// Audio thread: copies the values, unless a preset is being loaded right now; then they
    /// arrive with the next block. False if so.
    pub fn read_values(&self, out: &mut Values) -> bool {
        let _still = match self.turning.try_lock() {
            Ok(guard) => guard,
            Err(TryLockError::Poisoned(poisoned)) => poisoned.into_inner(),
            Err(TryLockError::WouldBlock) => return false,
        };
        params::read(&self.params, out);
        true
    }

    /// Audio thread: a new report from the engine.
    pub fn store_telemetry(&self, t: &Telemetry) {
        for (held, new) in self.peaks.iter().zip(t.peak) {
            // Only this thread raises it; a reader clearing it in between loses at most one report.
            if new > f32::from_bits(held.load(Ordering::Relaxed)) {
                held.store(new.to_bits(), Ordering::Relaxed);
            }
        }
        self.telemetry.store(*t);
    }

    /// The highest output peaks (left, right) since the last call, for a meter that misses no
    /// peak between two frames. Call it from one place only.
    pub fn take_peaks(&self) -> [f32; 2] {
        std::array::from_fn(|i| f32::from_bits(self.peaks[i].swap(0, Ordering::Relaxed)))
    }

    // ---- editor -------------------------------------------------------------------------------

    /// Counter that changes whenever something but parameter values and telemetry changes: the
    /// sound's name or preset, the preset list.
    pub fn revision(&self) -> u64 {
        self.revision.load(Ordering::Relaxed)
    }

    fn touch(&self) {
        self.revision.fetch_add(1, Ordering::Relaxed);
        if let Some(wake) = lock(&self.waker).as_ref() {
            wake();
        }
    }

    /// Called (from any thread) whenever [`Core::revision`] changes.
    pub fn set_waker(&self, waker: Option<Waker>) {
        *lock(&self.waker) = waker;
    }

    // ---- telling the host ---------------------------------------------------------------------

    /// Called after the editor queues parameter edits, so the host comes and collects them even
    /// when it is not processing audio.
    pub fn set_host_notifier(&self, notifier: Option<Waker>) {
        *lock(&self.host_notifier) = notifier;
    }

    /// `notifier` asks the host to call the plugin back on its main thread.
    pub fn set_main_thread_notifier(&self, notifier: Option<Waker>) {
        *lock(&self.main_thread_notifier) = notifier;
    }

    fn notify_main_thread(&self) {
        // The host may only be told things on its main thread.
        if let Some(notify) = lock(&self.main_thread_notifier).as_ref() {
            notify();
        }
    }

    /// True once after a preset, undo or the like changed parameter values: the caller then has
    /// the host read them again.
    pub fn take_values_changed(&self) -> bool {
        self.values_changed.swap(false, Ordering::AcqRel)
    }

    /// True once after the list of presets has become another one.
    pub fn take_presets_changed(&self) -> bool {
        self.presets_changed.swap(false, Ordering::AcqRel)
    }

    /// True once after the sound changed other than by parameters: the caller then tells the host
    /// that the project needs saving.
    pub fn take_state_dirty(&self) -> bool {
        self.state_dirty.swap(false, Ordering::AcqRel)
    }

    // ---- saved state --------------------------------------------------------------------------

    /// The project's copy of the sound: a complete patch file.
    pub fn save_state(&self) -> Vec<u8> {
        self.patch().to_json().into_bytes()
    }

    /// Restores a saved state. The undo history is cleared: it belonged to the project that was
    /// open before. Nothing changes if the state is refused.
    pub fn load_state(&self, bytes: &[u8]) -> Result<(), PatchError> {
        let patch = Patch::from_json(bytes)?;
        let preset = library::factory_id(&patch).or_else(|| self.find_preset(&patch.name, &patch.category));
        self.restore(patch, preset);
        Ok(())
    }

    // ---- background work ----------------------------------------------------------------------

    /// Stops background work and drops every callback into the host or the window. Must be
    /// called before the plugin library can be unloaded: it waits for the thread that reads the
    /// presets, which would otherwise go on running code that is gone.
    pub fn shutdown(&self) {
        let workers: Vec<_> = {
            let mut workers = lock(&self.workers);
            self.stopping.store(true, Ordering::SeqCst);
            workers.drain(..).collect()
        };
        self.set_waker(None);
        self.set_host_notifier(None);
        self.set_main_thread_notifier(None);
        for worker in workers {
            let _ = worker.join();
        }
    }

    fn stopping(&self) -> bool {
        self.stopping.load(Ordering::SeqCst)
    }

    /// Starts `work` on a background thread that holds the core only weakly. False once
    /// [`Core::shutdown`] has begun or when no thread can be had.
    fn spawn(&self, name: &str, work: fn(Weak<Core>)) -> bool {
        let mut workers = lock(&self.workers);
        if self.stopping() {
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
