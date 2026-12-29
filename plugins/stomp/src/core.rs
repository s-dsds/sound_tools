//! State shared by the host-facing plugin, the audio thread and the editor window.
//!
//! The sound is nothing but parameter values, which live lock-free in [`Core::params`]: the host,
//! the audio thread and the editor all write them. What is behind locks is what surrounds them:
//! the sound's name, the undo history, the list of the user's sounds, the mailbox.
//!
//! Methods marked "audio thread" never wait, allocate or free. Everything else is for the host's
//! main thread or the editor (which on Linux runs on its own thread).

mod history;
mod library;
mod mailbox;

use crate::params;
use plugin_kit::transport::LiveTransport;
use plugin_kit::{Edits, Latest, Params};
use stomp_engine::{Cut, Patch, PatchError, Telemetry};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU16, AtomicU32, AtomicU64, AtomicU8, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

pub use history::HISTORY;
pub use library::{user_folder, SaveError, Sound, SoundId, EXTENSION};
pub use mailbox::{Command, MAILBOX_LIMIT};

/// Largest saved state or sound file read, to bound memory on a corrupt one.
pub const MAX_STATE_BYTES: u64 = 1024 * 1024;
/// Tempo of what follows it while the host does not give one.
pub const DEFAULT_BPM: f64 = 150.0;
/// The sound a new instance starts with.
const FIRST: &str = "Hardstyle Anthem";

type Waker = Box<dyn Fn() + Send + Sync>;

pub struct Core {
    /// The parameter values, in the order of the engine's table. To change one from the editor use
    /// [`Core::param_edit`], so the host and undo know.
    pub params: Params,
    /// Parameter changes made in the editor, on their way to the host.
    pub edits: Edits,
    /// What the engine last reported. For meters see [`Core::take_peaks`].
    pub telemetry: Latest<Telemetry>,
    /// Tempo in use, and whether it is the host's.
    pub transport: LiveTransport,
    peaks: [AtomicU32; 2],
    history: Mutex<history::History>,
    commands: Mutex<Vec<Command>>,
    library: Mutex<Arc<Vec<Sound>>>,
    /// Where the user's sounds are, if anywhere.
    folder: Option<PathBuf>,
    revision: AtomicU64,
    /// The key held down with the mouse, or none.
    pointer: AtomicU16,
    /// How far along the chain is heard, as an index into [`Cut::ALL`]. Never saved.
    heard: AtomicU8,
    waker: Mutex<Option<Waker>>,
    host_notifier: Mutex<Option<Waker>>,
    main_thread_notifier: Mutex<Option<Waker>>,
    /// Values changed behind the host's back; it has not been told yet.
    values_changed: AtomicBool,
    /// The project needs saving and the host has not been told.
    state_dirty: AtomicBool,
    /// The list of sounds is another one and the host has not been told.
    sounds_changed: AtomicBool,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    // A panic elsewhere must not take the whole plugin down with it.
    m.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

impl Core {
    /// A core with the first sound, and the user's sounds in [`user_folder`].
    pub fn new() -> Arc<Self> {
        Self::with_folder(user_folder())
    }

    /// The same with the user's sounds in `folder` (None: they cannot be saved). The folder is
    /// made when the first one is saved.
    pub fn with_folder(folder: Option<PathBuf>) -> Arc<Self> {
        let first = stomp_engine::presets::factory().iter().position(|p| p.patch.name == FIRST).unwrap_or(0);
        let patch = stomp_engine::presets::factory().get(first).map_or_else(Patch::init, |p| p.patch.clone());
        let params = params::new();
        for (i, v) in patch.values.iter().enumerate() {
            params.set(i, f64::from(*v));
        }
        let core = Arc::new(Self {
            params,
            edits: Edits::default(),
            telemetry: Latest::default(),
            transport: LiveTransport::new(DEFAULT_BPM),
            peaks: [AtomicU32::new(0), AtomicU32::new(0)],
            history: Mutex::new(history::History::new(&patch, Some(SoundId::Factory(first)))),
            commands: Mutex::new(Vec::with_capacity(MAILBOX_LIMIT + 8)),
            library: Mutex::default(),
            folder,
            revision: AtomicU64::new(0),
            pointer: AtomicU16::new(mailbox::NO_KEY),
            heard: AtomicU8::new(Cut::ALL.len() as u8 - 1),
            waker: Mutex::new(None),
            host_notifier: Mutex::new(None),
            main_thread_notifier: Mutex::new(None),
            values_changed: AtomicBool::new(false),
            state_dirty: AtomicBool::new(false),
            sounds_changed: AtomicBool::new(false),
        });
        core.rescan();
        core
    }

    // ---- what the audio thread reports --------------------------------------------------------

    /// Audio thread: a new report from the engine.
    pub fn store_telemetry(&self, t: &Telemetry) {
        for (held, new) in self.peaks.iter().zip(t.peak) {
            // Only this thread raises it; a reader clearing it in between loses one report at most.
            if new > f32::from_bits(held.load(Ordering::Relaxed)) {
                held.store(new.to_bits(), Ordering::Relaxed);
            }
        }
        self.telemetry.store(*t);
    }

    /// The highest output peaks (left, right) since the last call. Call it from one place only.
    pub fn take_peaks(&self) -> [f32; 2] {
        std::array::from_fn(|i| f32::from_bits(self.peaks[i].swap(0, Ordering::Relaxed)))
    }

    // ---- hearing a part of the chain ---------------------------------------------------------

    /// How far along the chain is heard.
    pub fn heard(&self) -> Cut {
        Cut::ALL.get(usize::from(self.heard.load(Ordering::Relaxed))).copied().unwrap_or_default()
    }

    /// Hears the chain up to `cut` only, until told otherwise or the window closes.
    pub fn hear(&self, cut: Cut) {
        let index = Cut::ALL.iter().position(|c| *c == cut).unwrap_or(Cut::ALL.len() - 1);
        self.heard.store(index as u8, Ordering::Relaxed);
        self.touch();
    }

    // ---- telling the editor and the host -------------------------------------------------------

    /// Changes whenever something but parameter values and telemetry changes.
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

    /// Called after the editor queues parameter edits, so the host comes and collects them even
    /// when it is not processing audio.
    pub fn set_host_notifier(&self, notifier: Option<Waker>) {
        *lock(&self.host_notifier) = notifier;
    }

    /// `notifier` asks the host to call the plugin back on its main thread.
    pub fn set_main_thread_notifier(&self, notifier: Option<Waker>) {
        *lock(&self.main_thread_notifier) = notifier;
    }

    /// Values were replaced other than by the host: it is to read them all again.
    fn replaced(&self, dirty: bool) {
        self.values_changed.store(true, Ordering::Release);
        if dirty {
            self.state_dirty.store(true, Ordering::Release);
        }
        if let Some(notify) = lock(&self.main_thread_notifier).as_ref() {
            notify();
        }
        self.touch();
    }

    /// True once after a sound was loaded or undone.
    pub fn take_values_changed(&self) -> bool {
        self.values_changed.swap(false, Ordering::AcqRel)
    }

    /// True once after something changed that the host cannot see in the parameters alone.
    pub fn take_state_dirty(&self) -> bool {
        self.state_dirty.swap(false, Ordering::AcqRel)
    }

    /// True once after the list of sounds has become another one.
    pub fn take_sounds_changed(&self) -> bool {
        self.sounds_changed.swap(false, Ordering::AcqRel)
    }

    // ---- saved state --------------------------------------------------------------------------

    /// The project's copy of the sound: a complete sound file.
    pub fn save_state(&self) -> Vec<u8> {
        self.patch().to_json().into_bytes()
    }

    /// Restores a saved state, and forgets the history: it belonged to what was open before.
    /// Nothing changes if the state is refused.
    pub fn load_state(&self, bytes: &[u8]) -> Result<(), PatchError> {
        let patch = Patch::from_json(bytes)?;
        let id = self.find(&patch.name, &patch.group);
        self.restore(&patch, id);
        Ok(())
    }

    /// Drops every callback into the host or the window. Must be called before the plugin library
    /// can be unloaded.
    pub fn shutdown(&self) {
        self.set_waker(None);
        self.set_host_notifier(None);
        self.set_main_thread_notifier(None);
    }
}

#[cfg(test)]
mod tests;
