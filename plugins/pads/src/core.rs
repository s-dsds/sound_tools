//! State shared by the host-facing plugin, the audio thread and the editor window.
//!
//! [`Core`] owns the document and its undo history, the decoded samples, and the mailbox to the
//! audio thread, and carries what the audio thread reports back. It has no lifetime ties to the
//! host, so the editor (which on Linux runs on its own thread) can hold it.
//!
//! **Threads.** Methods marked "audio thread" never wait, allocate or free; everything else may
//! wait briefly on a lock and allocate, and is for the host's main thread, the editor or a
//! background thread, never the audio thread. Audio files are decoded, and transients found, on
//! background threads of their own.
//!
//! **Memory.** Every `Arc<Kit>` and `Arc<SampleData>` the audio thread may hold is also held
//! here until the audio thread has let go of it, so the audio thread never frees one. Kits wait
//! in a [`Retire`]; a sample the document (and its undo history) no longer uses goes to a
//! graveyard and is freed only once nothing else holds it, by [`Core::collect_garbage`], which
//! runs after edits and loads, from the host's `on_main_thread`, and when the editor calls it.

use crate::doc::{self, clean_name, DropAs, Document, StateError, View};
use crate::params;
use crate::pool::{SamplePool, SampleStatus};
use pads_engine::{Kit, Telemetry, PADS};
use plugin_kit::{Edits, Latest, Params, Retire};
use sample_kit::{loader, slice, Peaks, SampleData};
use std::collections::{HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU16, AtomicU64, AtomicU8, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, Weak};
use std::thread::JoinHandle;

/// Undo steps kept.
pub const HISTORY: usize = 64;
/// Commands kept while nothing drains the mailbox (the plugin is not processing).
pub const MAILBOX_LIMIT: usize = 256;
/// Largest kit file read.
const MAX_KIT_BYTES: u64 = 16 * 1024 * 1024;
/// Transient analyses remembered.
const TRANSIENT_CACHE: usize = 8;

/// Messages to the audio thread.
#[derive(Clone)]
pub enum Command {
    /// Hits a pad (0..64) at a velocity (0..=1).
    NoteOn { pad: usize, velocity: f32 },
    NoteOff(usize),
    /// Fades every voice out quickly.
    AllOff,
    /// Previews a file on the main output; `None` stops.
    Audition(Option<Arc<SampleData>>),
}

impl std::fmt::Debug for Command {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoteOn { pad, velocity } => write!(f, "NoteOn {{ pad: {pad}, velocity: {velocity} }}"),
            Self::NoteOff(pad) => write!(f, "NoteOff({pad})"),
            Self::AllOff => f.write_str("AllOff"),
            Self::Audition(Some(data)) => write!(f, "Audition({} frames)", data.frames()),
            Self::Audition(None) => f.write_str("Audition(None)"),
        }
    }
}

impl PartialEq for Command {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::NoteOn { pad: a, velocity: v }, Self::NoteOn { pad: b, velocity: w }) => a == b && v == w,
            (Self::NoteOff(a), Self::NoteOff(b)) => a == b,
            (Self::AllOff, Self::AllOff) => true,
            (Self::Audition(a), Self::Audition(b)) => match (a, b) {
                (Some(a), Some(b)) => Arc::ptr_eq(a, b),
                (None, None) => true,
                _ => false,
            },
            _ => false,
        }
    }
}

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

/// The document and its undo history.
struct History {
    doc: Arc<Document>,
    undo: VecDeque<Arc<Document>>,
    redo: Vec<Arc<Document>>,
    /// While a gesture is open: whether it has pushed its undo step yet.
    gesture: Option<bool>,
}

/// What an edit changed.
enum Change {
    Nothing,
    /// Only the [`View`].
    View,
    /// The kit or its keys; `forget` when samples may have stopped being used.
    Kit { forget: bool },
}

impl History {
    fn commit(&mut self, next: Document) -> Change {
        if next == *self.doc {
            return Change::Nothing;
        }
        if next.same_kit(&self.doc) {
            self.doc = Arc::new(next);
            return Change::View;
        }
        let paths_changed = next.sample_paths() != self.doc.sample_paths();
        let previous = std::mem::replace(&mut self.doc, Arc::new(next));
        let push = match &mut self.gesture {
            Some(true) => false,
            Some(pushed) => {
                *pushed = true;
                true
            }
            None => true,
        };
        let mut trimmed = false;
        if push {
            self.undo.push_back(previous);
            if self.undo.len() > HISTORY {
                self.undo.pop_front();
                trimmed = true;
            }
        }
        let had_redo = !self.redo.is_empty();
        self.redo.clear();
        Change::Kit { forget: paths_changed || trimmed || had_redo }
    }

    /// Every document kept: the current one and those undo and redo go back to.
    fn all(&self) -> impl Iterator<Item = &Arc<Document>> {
        std::iter::once(&self.doc).chain(&self.undo).chain(&self.redo)
    }
}

/// `doc` with `view` instead of its own.
fn with_view(doc: &Document, view: View) -> Arc<Document> {
    let mut doc = doc.clone();
    doc.view = view;
    doc.sanitize();
    Arc::new(doc)
}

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

/// A transient analysis: done (`Some`) or running (`None`).
struct Transients {
    path: PathBuf,
    sensitivity: u32,
    cuts: Option<Vec<usize>>,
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
    /// The file last auditioned, kept while the audio thread may play it.
    audition: Mutex<Option<(PathBuf, Arc<SampleData>)>>,
    audition_generation: AtomicU64,
    transients: Mutex<VecDeque<Transients>>,
    workers: Mutex<Vec<JoinHandle<()>>>,
    stopping: AtomicBool,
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

/// Decodes a file into a pool entry.
fn decode(path: &Path) -> SampleStatus {
    match loader::load(path) {
        Ok(data) => {
            let peaks = Arc::new(Peaks::build(&data));
            SampleStatus::Ready { data: Arc::new(data), peaks }
        }
        Err(e) => SampleStatus::Failed(e.to_string()),
    }
}

/// The audio files of `paths`, a folder standing for the audio files directly in it (by name).
fn expand_folders(paths: &[PathBuf]) -> Vec<PathBuf> {
    let mut files = Vec::new();
    for path in paths {
        if path.is_dir() {
            let mut inside: Vec<PathBuf> = std::fs::read_dir(path)
                .map(|dir| dir.flatten().map(|e| e.path()).filter(|p| p.is_file() && plugin_kit::browser::is_audio_file(p)).collect())
                .unwrap_or_default();
            inside.sort_by_key(|p| p.file_name().map(|n| n.to_string_lossy().to_lowercase()));
            files.extend(inside);
        } else {
            files.push(path.clone());
        }
    }
    files
}

impl Core {
    /// A core holding the default document (the factory kit), or, with the environment variable
    /// `PADS_FILL_BANKS` set to anything but "" or "0", the factory kit copied onto every bank.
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
        Self::with_document(doc)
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
            audition: Mutex::new(None),
            audition_generation: AtomicU64::new(0),
            transients: Mutex::new(VecDeque::new()),
            workers: Mutex::new(Vec::new()),
            stopping: AtomicBool::new(false),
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

    // ---- document -----------------------------------------------------------------------------

    /// The document as it is now. Cheap (a shared pointer): the editor can call it every frame.
    pub fn doc(&self) -> Arc<Document> {
        Arc::clone(&lock(&self.history).doc)
    }

    /// Changes the document, then makes everything follow: the change is sanitised, becomes an
    /// undo step (one per gesture, see [`Core::begin_gesture`]), the kit is rebuilt and handed to
    /// the audio thread, new sample files start loading, the host learns that the project changed
    /// and what the keys are called. An edit that changes nothing does none of this, and one that
    /// changes only the [`View`] only redraws the editor.
    ///
    /// `change` runs with the document locked: it must not call back into the core.
    pub fn edit<R>(&self, change: impl FnOnce(&mut Document) -> R) -> R {
        let (result, outcome) = {
            let mut history = lock(&self.history);
            let mut next = Document::clone(&history.doc);
            let result = change(&mut next);
            next.sanitize();
            (result, history.commit(next))
        };
        match outcome {
            Change::Nothing => {}
            Change::View => self.touch(),
            Change::Kit { forget } => {
                self.document_changed(forget);
                self.mark_dirty();
            }
        }
        result
    }

    /// Changes the editor conveniences only: no undo step, nothing for the host.
    pub fn set_view(&self, change: impl FnOnce(&mut View)) {
        self.edit(|doc| change(&mut doc.view));
    }

    /// Starts a gesture (a knob drag): the edits until [`Core::end_gesture`] make one undo step.
    pub fn begin_gesture(&self) {
        let mut history = lock(&self.history);
        if history.gesture.is_none() {
            history.gesture = Some(false);
        }
    }

    pub fn end_gesture(&self) {
        lock(&self.history).gesture = None;
    }

    pub fn can_undo(&self) -> bool {
        !lock(&self.history).undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !lock(&self.history).redo.is_empty()
    }

    /// Goes back one step; false if there is none. The [`View`] stays as it is.
    pub fn undo(&self) -> bool {
        self.step(true)
    }

    /// Goes forward again after an undo; false if there is nothing to redo.
    pub fn redo(&self) -> bool {
        self.step(false)
    }

    fn step(&self, back: bool) -> bool {
        {
            let mut history = lock(&self.history);
            history.gesture = None;
            let target = if back { history.undo.pop_back() } else { history.redo.pop() };
            let Some(target) = target else { return false };
            let view = history.doc.view.clone();
            let current = std::mem::replace(&mut history.doc, with_view(&target, view));
            if back {
                history.redo.push(current);
            } else {
                history.undo.push_back(current);
            }
        }
        // Undo and redo only move documents between the stacks: every sample they use is still
        // in use.
        self.document_changed(false);
        self.mark_dirty();
        true
    }

    /// Forgets every undo and redo step.
    pub fn clear_history(&self) {
        {
            let mut history = lock(&self.history);
            history.undo.clear();
            history.redo.clear();
            history.gesture = None;
        }
        self.forget_unused_samples();
        self.collect_garbage();
        self.touch();
    }

    /// Puts audio files dropped on pad `pad` into the kit, as one undo step; see
    /// [`Document::drop_files`]. A folder stands for the audio files directly in it, by name.
    /// Returns how many files were placed.
    pub fn drop_files(&self, pad: usize, paths: &[PathBuf], how: DropAs) -> usize {
        let files = expand_folders(paths);
        self.edit(|doc| doc.drop_files(pad, &files, how))
    }

    /// Everything that follows a change of the kit or its keys.
    fn document_changed(&self, forget: bool) {
        let doc = self.doc();
        self.base_key.store(doc.base_key, Ordering::Relaxed);
        self.set_key_names(doc.key_names());
        self.load_missing(&doc);
        if forget {
            self.forget_unused_samples();
        }
        self.republish();
        self.collect_garbage();
        self.touch();
    }

    /// Builds the kit from the latest document and samples and hands it to the audio thread.
    fn republish(&self) {
        let mut current = lock(&self.kit);
        let doc = self.doc();
        let kit = Arc::new(doc::build_kit(&doc, &lock(&self.pool)));
        // Kept before it can reach the audio thread; this also frees the kits it is done with.
        self.kits.keep(&kit);
        *current = Arc::clone(&kit);
        *lock(&self.pending_kit) = Some(kit);
    }

    fn mark_dirty(&self) {
        self.state_dirty.store(true, Ordering::Release);
        self.notify_main_thread();
    }

    /// True once after the kit changed; the caller then tells the host that the project needs
    /// saving.
    pub fn take_state_dirty(&self) -> bool {
        self.state_dirty.swap(false, Ordering::AcqRel)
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

    fn set_key_names(&self, names: Vec<(u8, String)>) {
        {
            let mut current = lock(&self.key_names);
            if *current == names {
                return;
            }
            *current = names;
        }
        self.key_names_changed.store(true, Ordering::Release);
        self.notify_main_thread();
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

    // ---- samples ------------------------------------------------------------------------------

    /// Where `path` is in its loading; None for a file the kit does not use.
    pub fn sample_status(&self, path: &Path) -> Option<SampleStatus> {
        lock(&self.pool).get(path).cloned()
    }

    /// Whether any file is still being decoded.
    pub fn is_loading(&self) -> bool {
        lock(&self.pool).is_loading()
    }

    /// Decodes `path` again (after it failed, or changed on disk). Its layers fall silent until
    /// it is ready.
    pub fn reload_sample(&self, path: &Path) {
        {
            let mut pool = lock(&self.pool);
            if !pool.contains(path) {
                return;
            }
            if let Some(SampleStatus::Ready { data, .. }) = pool.insert(path.to_owned(), SampleStatus::Loading) {
                self.graveyard.bury(&data);
            }
        }
        // Its transients may have moved too; an analysis still running is let go of.
        lock(&self.transients).retain(|t| t.path != path);
        self.spawn_loader(vec![path.to_owned()]);
        self.republish();
        self.touch();
    }

    /// Starts decoding every file of `doc` that the pool does not have.
    fn load_missing(&self, doc: &Document) {
        let wanted: Vec<PathBuf> = {
            let mut pool = lock(&self.pool);
            let missing: Vec<PathBuf> = doc.sample_paths().into_iter().filter(|p| !pool.contains(p)).map(Path::to_owned).collect();
            for path in &missing {
                pool.insert(path.clone(), SampleStatus::Loading);
            }
            missing
        };
        if !wanted.is_empty() {
            self.spawn_loader(wanted);
        }
    }

    fn spawn_loader(&self, paths: Vec<PathBuf>) {
        let Some(core) = self.me.upgrade() else { return };
        let list = paths.clone();
        let spawned = std::thread::Builder::new().name("pads-load".into()).spawn(move || core.load_files(list));
        match spawned {
            Ok(handle) => {
                let mut workers = lock(&self.workers);
                workers.retain(|h| !h.is_finished());
                workers.push(handle);
            }
            Err(e) => {
                let mut pool = lock(&self.pool);
                for path in paths {
                    pool.insert(path, SampleStatus::Failed(format!("cannot start loading: {e}")));
                }
            }
        }
    }

    /// Background thread: decodes `paths` one after the other, publishing each as it is ready.
    fn load_files(&self, paths: Vec<PathBuf>) {
        for path in paths {
            if self.stopping.load(Ordering::Relaxed) {
                break;
            }
            if !lock(&self.pool).get(&path).is_some_and(SampleStatus::is_loading) {
                continue;
            }
            let status = decode(&path);
            {
                let mut pool = lock(&self.pool);
                // Forgotten (or decoded by someone else) meanwhile: this result is not wanted.
                if !pool.get(&path).is_some_and(SampleStatus::is_loading) {
                    continue;
                }
                pool.insert(path, status);
            }
            self.republish();
            self.collect_garbage();
            self.touch();
        }
    }

    /// Moves the samples no kept document uses from the pool to the graveyard.
    fn forget_unused_samples(&self) {
        let history = lock(&self.history);
        let used: HashSet<&Path> = history.all().flat_map(|d| d.sample_paths()).collect();
        let mut pool = lock(&self.pool);
        let unused: Vec<PathBuf> = pool.paths().filter(|p| !used.contains(p)).map(Path::to_owned).collect();
        for path in unused {
            if let Some(SampleStatus::Ready { data, .. }) = pool.remove(&path) {
                self.graveyard.bury(&data);
            }
        }
    }

    /// Frees the kits and samples nothing holds any more: neither the audio thread (its kit, its
    /// voices, its audition) nor the document. Never frees what the audio thread may still use.
    pub fn collect_garbage(&self) {
        self.kits.collect();
        self.graveyard.collect();
    }

    // ---- slicing helpers ----------------------------------------------------------------------

    /// Frames where the transients of `path` start, from 0, at `sensitivity` (0..=1; see
    /// [`sample_kit::slice::transients`]). The analysis runs on a background thread: until it is
    /// done (or while the file is not decoded yet) this returns None, and the editor is woken when
    /// the result is ready. The last few results are remembered, so asking again is cheap.
    pub fn transients(&self, path: &Path, sensitivity: f32) -> Option<Vec<usize>> {
        let key = (sensitivity.clamp(0.0, 1.0) * 100.0).round() as u32;
        let data = {
            let mut cache = lock(&self.transients);
            if let Some(entry) = cache.iter().find(|t| t.path == path && t.sensitivity == key) {
                return entry.cuts.clone();
            }
            let data = lock(&self.pool).data(path)?;
            if cache.len() >= TRANSIENT_CACHE {
                if let Some(done) = cache.iter().position(|t| t.cuts.is_some()) {
                    cache.remove(done);
                }
            }
            cache.push_back(Transients { path: path.to_owned(), sensitivity: key, cuts: None });
            data
        };
        let Some(core) = self.me.upgrade() else { return None };
        let path = path.to_owned();
        let spawned = std::thread::Builder::new().name("pads-slice".into()).spawn(move || {
            let cuts = slice::transients(&data, key as f32 / 100.0);
            drop(data);
            if let Some(entry) = lock(&core.transients).iter_mut().find(|t| t.path == path && t.sensitivity == key) {
                entry.cuts = Some(cuts);
            }
            core.touch();
        });
        if let Ok(handle) = spawned {
            lock(&self.workers).push(handle);
        }
        None
    }

    /// `parts` slices of `path` as even as whole frames allow (frames where they start, from 0).
    /// Cheap; None while the file is not decoded.
    pub fn grid(&self, path: &Path, parts: usize) -> Option<Vec<usize>> {
        Some(slice::grid(lock(&self.pool).data(path)?.frames(), parts))
    }

    /// The tempo of `path` if it is a loop of whole bars (see [`sample_kit::slice::guess_bpm`]).
    /// Cheap; None while the file is not decoded, or when no tempo fits.
    pub fn guess_bpm(&self, path: &Path) -> Option<f64> {
        let data = lock(&self.pool).data(path)?;
        slice::guess_bpm(&data)
    }

    // ---- audition -----------------------------------------------------------------------------

    /// Previews `path` on the main output, from its start; decodes it in the background first
    /// unless the kit already has it. A newer audition (or [`Core::stop_audition`]) replaces it.
    pub fn audition(&self, path: &Path) {
        let generation = self.audition_generation.fetch_add(1, Ordering::SeqCst) + 1;
        let in_kit = lock(&self.pool).data(path);
        let ready = in_kit.or_else(|| lock(&self.audition).as_ref().filter(|(p, _)| p == path).map(|(_, data)| Arc::clone(data)));
        if let Some(data) = ready {
            self.start_audition(path, data);
            return;
        }
        let Some(core) = self.me.upgrade() else { return };
        let path = path.to_owned();
        let spawned = std::thread::Builder::new().name("pads-audition".into()).spawn(move || {
            let Ok(data) = loader::load(&path) else { return };
            if core.audition_generation.load(Ordering::SeqCst) == generation && !core.stopping.load(Ordering::Relaxed) {
                core.start_audition(&path, Arc::new(data));
            }
        });
        if let Ok(handle) = spawned {
            let mut workers = lock(&self.workers);
            workers.retain(|h| !h.is_finished());
            workers.push(handle);
        }
    }

    fn start_audition(&self, path: &Path, data: Arc<SampleData>) {
        let previous = lock(&self.audition).replace((path.to_owned(), Arc::clone(&data)));
        if let Some((_, old)) = previous {
            // The audio thread may still be playing it.
            self.graveyard.bury(&old);
        }
        self.send(Command::Audition(Some(data)));
    }

    /// Stops the preview (it fades out over a few ms) and any decode still on its way.
    pub fn stop_audition(&self) {
        self.audition_generation.fetch_add(1, Ordering::SeqCst);
        self.send(Command::Audition(None));
    }

    // ---- playing ------------------------------------------------------------------------------

    /// Hits pad `pad` at `velocity` (0..=1), as from the editor.
    pub fn press_pad(&self, pad: usize, velocity: f32) {
        if pad < PADS {
            self.send(Command::NoteOn { pad, velocity });
        }
    }

    /// Releases pad `pad` (gated sample layers fade out).
    pub fn release_pad(&self, pad: usize) {
        if pad < PADS {
            self.send(Command::NoteOff(pad));
        }
    }

    /// Fades out every voice quickly.
    pub fn all_off(&self) {
        self.send(Command::AllOff);
    }

    /// The mouse presses pad `pad`: plays it, letting go of the pad it held before.
    pub fn press_pointer(&self, pad: usize, velocity: f32) {
        if pad >= PADS {
            return;
        }
        let previous = self.pointer.swap(pad as u16, Ordering::AcqRel);
        if previous != NO_PAD {
            self.release_pad(usize::from(previous));
        }
        self.press_pad(pad, velocity);
    }

    /// Lets go of the pad held with the mouse, if any (only that pad, never one the host holds).
    pub fn release_pointer(&self) {
        let previous = self.pointer.swap(NO_PAD, Ordering::AcqRel);
        if previous != NO_PAD {
            self.release_pad(usize::from(previous));
        }
    }

    /// The pad held down with the mouse.
    pub fn pointer_pad(&self) -> Option<usize> {
        let pad = self.pointer.load(Ordering::Relaxed);
        (pad != NO_PAD).then_some(usize::from(pad))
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

    /// A parameter change made in the editor: applies it and reports it to the host.
    pub fn param_edit(&self, index: usize, edit: plugin_kit::Edit) {
        self.edits.push(&self.params, index, edit);
        if let Some(notify) = lock(&self.host_notifier).as_ref() {
            notify();
        }
    }

    /// Sets a parameter from the editor as one complete gesture.
    pub fn param_set(&self, index: usize, plain: f64) {
        self.param_edit(index, plugin_kit::Edit::Begin);
        self.param_edit(index, plugin_kit::Edit::Value(plain));
        self.param_edit(index, plugin_kit::Edit::End);
    }

    // ---- audio thread mailbox -----------------------------------------------------------------

    fn send(&self, command: Command) {
        let mut commands = lock(&self.commands);
        // Nothing drains the mailbox while the plugin is not processing; do not let it grow
        // forever, and leave no pad held.
        if commands.len() >= MAILBOX_LIMIT {
            commands.clear();
            commands.push(Command::AllOff);
        }
        commands.push(command);
    }

    /// Audio thread: swaps the pending commands into `out` (which must be empty, with room for
    /// [`MAILBOX_LIMIT`] + 1 commands). Never waits; if the mailbox is busy the commands arrive
    /// next block.
    pub fn take_commands(&self, out: &mut Vec<Command>) {
        if let Ok(mut commands) = self.commands.try_lock() {
            if !commands.is_empty() {
                std::mem::swap(&mut *commands, out);
            }
        }
    }

    /// Audio thread: the kit to play from now on, if it changed. Never waits. The kit it
    /// replaces must simply be dropped: the core still holds it.
    pub fn take_kit(&self) -> Option<Arc<Kit>> {
        self.pending_kit.try_lock().ok()?.take()
    }

    /// The kit a freshly activated audio processor starts from. Anything still in the mailbox is
    /// already in it, or is a note for an audio processor that no longer exists.
    pub fn snapshot(&self) -> Arc<Kit> {
        lock(&self.commands).clear();
        let current = lock(&self.kit);
        lock(&self.pending_kit).take();
        Arc::clone(&current)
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

    /// Replaces the kit (its name and pads) with a kit file's, or the kit of a saved plugin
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
        self.edit(move |doc| {
            doc.kit_name = clean_name(&name);
            doc.pads = kit.pads;
        });
        Ok(())
    }

    /// Stops background work and drops every callback into the host or the window. Must be
    /// called before the plugin library can be unloaded.
    pub fn shutdown(&self) {
        self.stopping.store(true, Ordering::Relaxed);
        self.audition_generation.fetch_add(1, Ordering::SeqCst);
        self.set_waker(None);
        self.set_host_notifier(None);
        self.set_main_thread_notifier(None);
        let workers: Vec<_> = lock(&self.workers).drain(..).collect();
        for worker in workers {
            let _ = worker.join();
        }
        self.collect_garbage();
    }
}

#[cfg(test)]
mod tests;
