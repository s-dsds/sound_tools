//! State shared by the host-facing plugin, the audio thread and the editor window.
//!
//! Parameter values live in [`Core::params`], lock-free, because the host, the audio thread and the
//! editor all write them; the rest of a sound is its name. Methods marked "audio thread" never
//! wait, allocate or free; everything else may wait briefly on a lock, and is for other threads.

mod library;
mod sound;

use crate::params;
use bubble_engine::{Patch, PatchError, Telemetry, Values};
use plugin_kit::{Edits, Latest, Params};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU16, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, TryLockError};

pub use library::{user_folder, Preset, PresetError, PresetId};

/// Largest saved state or preset file read, to bound memory on a corrupt one.
pub const MAX_BYTES: u64 = 1024 * 1024;
/// Commands kept while nothing drains the mailbox (the plugin is not processing).
pub const MAILBOX_LIMIT: usize = 256;

type Notifier = Box<dyn Fn() + Send + Sync>;

/// Messages from the editor to the audio thread.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Command {
    /// A MIDI key at a velocity (0..=1).
    NoteOn(u8, f32),
    NoteOff(u8),
    AllOff,
}

const NO_KEY: u16 = u16::MAX;

pub struct Core {
    /// The values, by their place in `bubble_engine::params::TABLE`. Read them freely; to change
    /// one from the editor use [`Core::param_edit`], so the host and undo know.
    pub params: Params,
    /// Parameter changes made in the editor, on their way to the host.
    pub edits: Edits,
    /// What the engine last reported.
    pub telemetry: Latest<Telemetry>,
    /// Output peaks gathered since the editor last asked (f32 bits).
    peaks: [AtomicU32; 2],
    /// Held while many values change at once, so that the audio thread sees all of them or none.
    changing: Mutex<()>,
    sound: Mutex<sound::Sound>,
    commands: Mutex<Vec<Command>>,
    presets: Mutex<Arc<Vec<Preset>>>,
    /// Where the user's presets are, if anywhere.
    folder: Option<PathBuf>,
    revision: AtomicU64,
    /// The key held down with the mouse, or [`NO_KEY`].
    pointer: AtomicU16,
    waker: Mutex<Option<Notifier>>,
    host_notifier: Mutex<Option<Notifier>>,
    main_thread_notifier: Mutex<Option<Notifier>>,
    values_changed: AtomicBool,
    state_dirty: AtomicBool,
    /// The user's folder has been read; and the list is another one that the host has not been told of.
    presets_read: AtomicBool,
    presets_changed: AtomicBool,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    // A panic elsewhere must not take the whole plugin down with it.
    m.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

impl Core {
    /// A core with the first factory sound, and the user's presets in [`user_folder`].
    pub fn new() -> Arc<Self> {
        Self::with_folder(user_folder())
    }

    /// The same with the user's presets in `folder` (None: they cannot be saved). The folder is
    /// read by [`Core::rescan_presets`] and made when the first preset is saved.
    pub fn with_folder(folder: Option<PathBuf>) -> Arc<Self> {
        let patch = bubble_engine::factory()[0].patch.clone();
        let params = params::new();
        for (i, v) in patch.values.iter().enumerate() {
            params.set(i, f64::from(*v));
        }
        Arc::new(Self {
            params,
            edits: Edits::default(),
            telemetry: Latest::default(),
            peaks: Default::default(),
            changing: Mutex::default(),
            sound: Mutex::new(sound::Sound::new(&patch, Some(PresetId::Factory(0)))),
            commands: Mutex::new(Vec::with_capacity(MAILBOX_LIMIT + 8)),
            presets: Mutex::new(Arc::new(library::with_user(Vec::new()))),
            folder,
            revision: AtomicU64::new(0),
            pointer: AtomicU16::new(NO_KEY),
            waker: Mutex::new(None),
            host_notifier: Mutex::new(None),
            main_thread_notifier: Mutex::new(None),
            values_changed: AtomicBool::new(false),
            state_dirty: AtomicBool::new(false),
            presets_read: AtomicBool::new(false),
            presets_changed: AtomicBool::new(false),
        })
    }

    // ---- audio thread -------------------------------------------------------------------------

    /// Audio thread: copies the values, unless many are changing right now: then the old ones do
    /// for another block.
    pub fn read_values(&self, out: &mut Values) {
        match self.changing.try_lock() {
            Err(TryLockError::WouldBlock) => {}
            _ => params::read(&self.params, out),
        }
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

    /// Audio thread: swaps the pending commands into `out` (which must be empty, with room for
    /// [`MAILBOX_LIMIT`] + 1 commands). Never waits.
    pub fn take_commands(&self, out: &mut Vec<Command>) {
        if let Ok(mut commands) = self.commands.try_lock() {
            if !commands.is_empty() {
                std::mem::swap(&mut *commands, out);
            }
        }
    }

    // ---- the editor ---------------------------------------------------------------------------

    /// The highest output peaks (left, right) since the last call.
    pub fn take_peaks(&self) -> [f32; 2] {
        std::array::from_fn(|i| f32::from_bits(self.peaks[i].swap(0, Ordering::Relaxed)))
    }

    /// Changes whenever the sound's name, the preset list or the undo history changes.
    pub fn revision(&self) -> u64 {
        self.revision.load(Ordering::Relaxed)
    }

    fn touch(&self) {
        self.revision.fetch_add(1, Ordering::Relaxed);
        if let Some(wake) = lock(&self.waker).as_ref() {
            wake();
        }
    }

    fn send(&self, command: Command) {
        let mut commands = lock(&self.commands);
        if commands.len() >= MAILBOX_LIMIT {
            commands.clear();
            commands.push(Command::AllOff);
        }
        commands.push(command);
    }

    pub fn press_key(&self, key: u8, velocity: f32) {
        self.send(Command::NoteOn(key.min(127), velocity));
    }

    pub fn release_key(&self, key: u8) {
        self.send(Command::NoteOff(key.min(127)));
    }

    /// The mouse presses `key` on the keyboard on screen, and lets go of the one it held before.
    pub fn press_pointer(&self, key: u8, velocity: f32) {
        let previous = self.pointer.swap(u16::from(key), Ordering::AcqRel);
        if previous != u16::from(key) {
            if previous != NO_KEY {
                self.release_key(previous as u8);
            }
            self.press_key(key, velocity);
        }
    }

    /// Lets go of the key held with the mouse, if any.
    pub fn release_pointer(&self) {
        let previous = self.pointer.swap(NO_KEY, Ordering::AcqRel);
        if previous != NO_KEY {
            self.release_key(previous as u8);
        }
    }

    pub fn pointer_key(&self) -> Option<u8> {
        let key = self.pointer.load(Ordering::Relaxed);
        (key != NO_KEY).then_some(key as u8)
    }

    /// Throws away notes meant for an audio thread that no longer exists.
    pub fn clear_commands(&self) {
        lock(&self.commands).clear();
    }

    // ---- telling the host ---------------------------------------------------------------------

    /// Called (from any thread) whenever [`Core::revision`] changes.
    pub fn set_waker(&self, waker: Option<Notifier>) {
        *lock(&self.waker) = waker;
    }

    /// Called after the editor queues parameter edits, so the host comes and collects them even
    /// when it is not processing audio.
    pub fn set_host_notifier(&self, notifier: Option<Notifier>) {
        *lock(&self.host_notifier) = notifier;
    }

    /// `notifier` asks the host to call the plugin back on its main thread.
    pub fn set_main_thread_notifier(&self, notifier: Option<Notifier>) {
        *lock(&self.main_thread_notifier) = notifier;
    }

    /// True once after a preset or undo changed values: the host then reads them again.
    pub fn take_values_changed(&self) -> bool {
        self.values_changed.swap(false, Ordering::AcqRel)
    }

    /// True once after the sound changed other than by parameters: the project needs saving.
    pub fn take_state_dirty(&self) -> bool {
        self.state_dirty.swap(false, Ordering::AcqRel)
    }

    /// True once after the list of presets has become another one.
    pub fn take_presets_changed(&self) -> bool {
        self.presets_changed.swap(false, Ordering::AcqRel)
    }

    /// Drops every callback into the host or the window. Must be called before the plugin library
    /// can be unloaded.
    pub fn shutdown(&self) {
        self.set_waker(None);
        self.set_host_notifier(None);
        self.set_main_thread_notifier(None);
    }

    // ---- saved state --------------------------------------------------------------------------

    /// The project's copy of the sound: a complete preset file.
    pub fn save_state(&self) -> Vec<u8> {
        self.patch().to_json().into_bytes()
    }

    /// Restores a saved state and forgets the undo history. Nothing changes if it is refused.
    pub fn load_state(&self, bytes: &[u8]) -> Result<(), PatchError> {
        let patch = Patch::from_json(bytes)?;
        let id = library::factory_id(&patch);
        self.set_all(&patch.values);
        *lock(&self.sound) = sound::Sound::new(&patch, id);
        self.touch();
        Ok(())
    }
}

#[cfg(test)]
mod tests;
