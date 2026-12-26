//! State shared by the host-facing plugin, the audio thread and the editor window.
//!
//! [`Core`] owns the document and its undo history, the decoded samples, and the mailbox to the
//! audio thread, and carries what the audio thread reports back. It has no lifetime ties to the
//! host, so the editor (which on Linux runs on its own thread) can hold it.
//!
//! **Threads.** Methods marked "audio thread" never wait, allocate or free; everything else may
//! wait briefly on a lock and allocate, and is for the host's main thread, the editor or a
//! background thread, never the audio thread. Audio files are decoded, transients found, synth
//! hits drawn and auditions decoded on background threads, at most one of each kind, each
//! working on one item at a time (see [`Core::shutdown`]).
//!
//! **Memory.** Every `Arc<Kit>` and `Arc<SampleData>` the audio thread may hold is also held
//! here until the audio thread has let go of it, so the audio thread never frees one. Kits wait
//! in a [`Retire`]; a sample the document (and its undo history) no longer uses goes to a
//! graveyard and is freed only once nothing else holds it, by [`Core::collect_garbage`], which
//! runs after edits and loads, from the host's `on_main_thread`, and when the editor calls it.

mod history;
mod mailbox;
mod samples;
mod work;

use crate::doc::{self, clean_name, Document, StateError};
use crate::params;
use crate::pool::SamplePool;
use pads_engine::{Kit, Telemetry};
use plugin_kit::{Edit, Edits, Latest, Params, Retire};
use sample_kit::SampleData;
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU16, AtomicU64, AtomicU8, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, Weak};
use std::thread::JoinHandle;

pub use history::HISTORY;
pub use mailbox::{Command, MAILBOX_LIMIT};
pub use samples::UNREADABLE;

use history::History;
use mailbox::post;

/// Largest kit file read.
const MAX_KIT_BYTES: u64 = 16 * 1024 * 1024;
/// Decoded audio that only undo steps still use, at most, before the oldest steps are let go
/// of (so a long session of trying samples does not hold every one of them in memory).
pub const PINNED_BUDGET: usize = 512 * 1024 * 1024;

/// The last pad a note from the host hit.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NoteHit {
    pub pad: usize,
    /// 0..=1.
    pub velocity: f32,
    /// Counts every hit, so the same pad hit twice can be told from one hit.
    pub serial: u64,
}

/// A kit file could not be written or read.
#[derive(Debug)]
pub enum KitError {
    Io(std::io::Error),
    Format(StateError),
}

impl std::fmt::Display for KitError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io(e) => write!(f, "{e}"),
            Self::Format(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for KitError {}

type Waker = Box<dyn Fn() + Send + Sync>;

/// Samples nobody may need any more, kept until nothing else holds them so that the last
/// reference is never dropped on the audio thread. Unlike a [`Retire`], it holds each sample
/// once, however often it is buried: two entries of one sample would keep each other alive.
#[derive(Default)]
struct Graveyard(Mutex<Vec<Arc<SampleData>>>);

impl Graveyard {
    fn bury(&self, data: &Arc<SampleData>) {
        let mut held = lock(&self.0);
        if !held.iter().any(|d| Arc::ptr_eq(d, data)) {
            held.push(Arc::clone(data));
        }
    }

    fn collect(&self) {
        lock(&self.0).retain(|d| Arc::strong_count(d) > 1);
    }

    #[cfg(test)]
    fn len(&self) -> usize {
        lock(&self.0).len()
    }
}

pub struct Core {
    me: Weak<Core>,
    pub params: Params,
    /// Parameter changes made in the editor, on their way to the host.
    pub edits: Edits,
    /// The engine's telemetry for the last block (meters, voice count).
    pub telemetry: Latest<Telemetry>,
    /// Peaks gathered since the editor last asked, see [`Core::meters`].
    meters: Mutex<Telemetry>,
    history: Mutex<History>,
    /// The document's key of pad 1, for the audio thread, which never locks the document.
    base_key: AtomicU8,
    pool: Mutex<SamplePool>,
    /// Samples the document no longer uses, until nothing else holds them.
    graveyard: Graveyard,
    /// Kits handed to the audio thread, until it lets go of them.
    kits: Retire<Kit>,
    /// The kit as last built. Its lock also orders publications, so the last one always comes
    /// from the latest document.
    kit: Mutex<Arc<Kit>>,
    /// A kit the audio thread has not picked up yet.
    pending_kit: Mutex<Option<Arc<Kit>>>,
    commands: Mutex<Vec<Command>>,
    /// Files waiting to be decoded, see [`samples`].
    loads: Mutex<samples::Loads>,
    /// The file last auditioned, kept while the audio thread may play it.
    audition: Mutex<Option<(PathBuf, Arc<SampleData>)>>,
    /// Counts auditions and stops; an audition still decoding plays only if it is the latest.
    audition_generation: AtomicU64,
    auditions: Mutex<work::Auditions>,
    analyses: Mutex<work::Analyses>,
    previews: Mutex<work::Previews>,
    /// The background threads, for [`Core::shutdown`] to wait for.
    workers: Mutex<Vec<JoinHandle<()>>>,
    /// Set by [`Core::shutdown`] (under the `workers` lock): no more background work.
    stopping: AtomicBool,
    /// See [`PINNED_BUDGET`].
    pinned_budget: AtomicUsize,
    /// Parameters the editor is dragging: the host heard their Begin and not yet their End.
    open_params: Mutex<Vec<bool>>,
    revision: AtomicU64,
    /// The pad held down with the mouse, or [`NO_PAD`].
    pointer: AtomicU16,
    /// [`NoteHit`] packed: pad + 1 (0: none) in bits 0..8, velocity·127 in 8..16, serial above.
    last_note: AtomicU64,
    waker: Mutex<Option<Waker>>,
    host_notifier: Mutex<Option<Waker>>,
    main_thread_notifier: Mutex<Option<Waker>>,
    /// Each pad key and its pad's label, as last worked out from the document.
    key_names: Mutex<Vec<(u8, String)>>,
    /// The host has not been told about the current `key_names` yet.
    key_names_changed: AtomicBool,
    /// The kit changed and the host has not been told that the project needs saving.
    state_dirty: AtomicBool,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    // A panic elsewhere must not take the whole plugin down with it.
    m.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

const NO_PAD: u16 = u16::MAX;

impl Core {
    /// A core holding the default document (the first ready-made kit) with the bus set as that kit
    /// wants it, or, with the environment variable
    /// `PADS_FILL_BANKS` set to anything but "" or "0", that kit copied onto every bank.
    /// The variable is a test aid for hosts whose test notes fall outside bank A; it is read
    /// once here and only changes the starting kit, which any loaded state replaces.
    pub fn new() -> Arc<Self> {
        let mut doc = Document::default();
        if std::env::var_os("PADS_FILL_BANKS").is_some_and(|v| !v.is_empty() && v != "0") {
            let bank: Vec<_> = doc.pads[..pads_engine::BANK_PADS].to_vec();
            for (i, pad) in doc.pads.iter_mut().enumerate().skip(pads_engine::BANK_PADS) {
                *pad = bank[i % pads_engine::BANK_PADS].clone();
            }
        }
        let core = Self::with_document(doc);
        if let Some(ready) = pads_engine::kits::kits().first() {
            for (i, v) in params::BUS.into_iter().zip(params::bus_values(&ready.bus)) {
                core.params.set(i, v);
            }
        }
        core
    }

    /// A core holding `doc`.
    pub fn with_document(mut doc: Document) -> Arc<Self> {
        doc.sanitize();
        let kit = Arc::new(doc::build_kit(&doc, &SamplePool::new()));
        let core = Arc::new_cyclic(|me| Self {
            me: me.clone(),
            params: Params::new(&params::DEFS),
            edits: Edits::default(),
            telemetry: Latest::default(),
            meters: Mutex::new(Telemetry::default()),
            base_key: AtomicU8::new(doc.base_key),
            key_names: Mutex::new(doc.key_names()),
            history: Mutex::new(History { doc: Arc::new(doc), undo: VecDeque::new(), redo: Vec::new(), gesture: None }),
            pool: Mutex::new(SamplePool::new()),
            graveyard: Graveyard::default(),
            kits: Retire::default(),
            kit: Mutex::new(Arc::clone(&kit)),
            pending_kit: Mutex::new(None),
            commands: Mutex::new(Vec::with_capacity(MAILBOX_LIMIT + 8)),
            loads: Mutex::default(),
            audition: Mutex::new(None),
            audition_generation: AtomicU64::new(0),
            auditions: Mutex::default(),
            analyses: Mutex::default(),
            previews: Mutex::default(),
            workers: Mutex::new(Vec::new()),
            stopping: AtomicBool::new(false),
            pinned_budget: AtomicUsize::new(PINNED_BUDGET),
            open_params: Mutex::new(vec![false; params::COUNT]),
            revision: AtomicU64::new(0),
            pointer: AtomicU16::new(NO_PAD),
            last_note: AtomicU64::new(0),
            waker: Mutex::new(None),
            host_notifier: Mutex::new(None),
            main_thread_notifier: Mutex::new(None),
            key_names_changed: AtomicBool::new(false),
            state_dirty: AtomicBool::new(false),
        });
        core.kits.keep(&kit);
        let doc = core.doc();
        core.load_missing(&doc);
        core
    }

    // ---- keys ---------------------------------------------------------------------------------

    /// Key of pad 1. Audio thread.
    pub fn base_key(&self) -> u8 {
        self.base_key.load(Ordering::Relaxed)
    }

    /// The key and label of every pad that plays something, in key order.
    pub fn key_names(&self) -> Vec<(u8, String)> {
        lock(&self.key_names).clone()
    }

    /// True once after the key names changed; the caller then tells the host.
    pub fn take_key_names_changed(&self) -> bool {
        self.key_names_changed.swap(false, Ordering::AcqRel)
    }

    /// Stores the key names; true if they changed (the caller then tells the host).
    fn set_key_names(&self, names: Vec<(u8, String)>) -> bool {
        let mut current = lock(&self.key_names);
        if *current == names {
            return false;
        }
        *current = names;
        self.key_names_changed.store(true, Ordering::Release);
        true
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

    // ---- what the audio thread reports --------------------------------------------------------

    /// Audio thread: the telemetry of the block just rendered.
    pub fn store_telemetry(&self, t: Telemetry) {
        self.telemetry.store(t);
        if let Ok(mut held) = self.meters.try_lock() {
            for (h, p) in held.pads.iter_mut().zip(t.pads) {
                *h = h.max(p);
            }
            held.peak = [held.peak[0].max(t.peak[0]), held.peak[1].max(t.peak[1])];
            held.glue_reduction = held.glue_reduction.max(t.glue_reduction);
            held.voices = t.voices;
        }
    }

    /// The meters since the previous call: the highest pad levels, output peaks and glue
    /// reduction of every block in between (the voice count is the latest). For the editor's
    /// frame, so short hits between two frames still light up; call it from one place only.
    pub fn meters(&self) -> Telemetry {
        let mut held = lock(&self.meters);
        let out = *held;
        *held = Telemetry { voices: out.voices, ..Telemetry::default() };
        out
    }

    /// Audio thread: a note from the host hit `pad`.
    pub fn note_hit(&self, pad: usize, velocity: f32) {
        let serial = (self.last_note.load(Ordering::Relaxed) >> 16) + 1;
        let velocity = (velocity.clamp(0.0, 1.0) * 127.0).round() as u64;
        self.last_note.store(serial << 16 | velocity << 8 | (pad as u64 + 1).min(255), Ordering::Relaxed);
    }

    /// The last pad a note from the host hit, so the editor can follow the keyboard.
    pub fn last_note(&self) -> Option<NoteHit> {
        let packed = self.last_note.load(Ordering::Relaxed);
        let pad = (packed & 0xff) as usize;
        (pad != 0).then(|| NoteHit { pad: pad - 1, velocity: ((packed >> 8) & 0xff) as f32 / 127.0, serial: packed >> 16 })
    }

    // ---- editor -------------------------------------------------------------------------------

    /// Counter that changes whenever the document, a sample's status or an analysis changes.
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
    pub fn set_waker(&self, waker: Option<Waker>) {
        *lock(&self.waker) = waker;
    }

    /// Called after the editor queues parameter edits, so the host comes and collects them even
    /// when it is not processing audio.
    pub fn set_host_notifier(&self, notifier: Option<Waker>) {
        *lock(&self.host_notifier) = notifier;
    }

    /// A parameter change made in the editor: applies it and reports it to the host. A gesture
    /// that is already open is not opened again, nor one that is not open closed.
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

    /// Closes whatever the editor left open: the undo step being gathered and every parameter
    /// gesture. For a window that closes or hides in the middle of a drag.
    pub fn end_gestures(&self) {
        self.end_gesture();
        let open: Vec<usize> = lock(&self.open_params).iter().enumerate().filter(|(_, open)| **open).map(|(i, _)| i).collect();
        for index in open {
            self.param_edit(index, Edit::End);
        }
    }

    // ---- saved state and kit files ------------------------------------------------------------

    pub fn save_state(&self) -> Vec<u8> {
        doc::save_state(&self.params, &self.doc())
    }

    /// Restores a saved state (parameters and document) and starts loading its samples; files
    /// that cannot be found load as silent layers with a status saying why. The undo history is
    /// cleared: it belonged to the project that was open before. Nothing changes if the state is
    /// refused.
    pub fn load_state(&self, bytes: &[u8]) -> Result<(), StateError> {
        let (values, doc) = doc::load_state(bytes)?;
        self.params.load(&values);
        {
            let mut history = lock(&self.history);
            history.doc = Arc::new(doc);
            history.undo.clear();
            history.redo.clear();
            history.gesture = None;
        }
        self.document_changed(true);
        self.recheck(&self.doc());
        Ok(())
    }

    /// Writes the kit (its name and pads) to a kit file.
    pub fn save_kit(&self, path: &Path) -> Result<(), KitError> {
        let bytes = doc::save_kit(&self.doc());
        // Through a temporary file, so a failed write leaves the old file whole.
        let mut name = path.file_name().unwrap_or_default().to_owned();
        name.push(".tmp");
        let temp = path.with_file_name(name);
        std::fs::write(&temp, bytes).and_then(|()| std::fs::rename(&temp, path)).map_err(|e| {
            let _ = std::fs::remove_file(&temp);
            KitError::Io(e)
        })
    }

    /// Replaces the kit (its name, pads and room) with a kit file's, or the kit of a saved plugin
    /// state, as one undo step. The keys, the view and the parameters stay. A kit without a
    /// name takes the file's.
    pub fn load_kit(&self, path: &Path) -> Result<(), KitError> {
        use std::io::Read;
        let mut bytes = Vec::new();
        std::fs::File::open(path).and_then(|f| f.take(MAX_KIT_BYTES).read_to_end(&mut bytes)).map_err(KitError::Io)?;
        let kit = doc::load_kit(&bytes).map_err(KitError::Format)?;
        let name = if kit.kit_name.trim().is_empty() {
            path.file_stem().map_or_else(String::new, |s| s.to_string_lossy().into_owned())
        } else {
            kit.kit_name
        };
        self.edit(move |doc| doc.take_kit(Document { kit_name: clean_name(&name), ..kit }));
        self.recheck(&self.doc());
        Ok(())
    }

    /// Stops background work and drops every callback into the host or the window. Must be
    /// called before the plugin library can be unloaded.
    ///
    /// It waits for the background threads to end. They cannot simply be left to finish: the
    /// host may unload the library right after, and a thread still running its code would crash
    /// the host. They end soon: each takes one item at a time (a file, an analysis, a drawing)
    /// and looks for the stop before the next, so the wait is for the items in hand at most; a
    /// decode cannot be stopped part way, the decoder offers no way to. The threads hold the
    /// core only weakly, so a core dropped without this does not live on in them.
    pub fn shutdown(&self) {
        let workers: Vec<_> = {
            let mut workers = lock(&self.workers);
            self.stopping.store(true, Ordering::SeqCst);
            workers.drain(..).collect()
        };
        self.audition_generation.fetch_add(1, Ordering::SeqCst);
        self.set_waker(None);
        self.set_host_notifier(None);
        self.set_main_thread_notifier(None);
        for worker in workers {
            let _ = worker.join();
        }
        self.collect_garbage();
    }

    /// Starts `work` on a background thread that holds the core only weakly. Refused once
    /// [`Core::shutdown`] has begun.
    fn spawn(&self, name: &str, work: fn(Weak<Core>)) -> std::io::Result<()> {
        let mut workers = lock(&self.workers);
        if self.stopping.load(Ordering::SeqCst) {
            return Err(std::io::Error::other("shutting down"));
        }
        let me = self.me.clone();
        let handle = std::thread::Builder::new().name(name.to_owned()).spawn(move || work(me))?;
        workers.retain(|h| !h.is_finished());
        workers.push(handle);
        Ok(())
    }
}

#[cfg(test)]
mod tests;
