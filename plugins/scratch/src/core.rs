//! State shared by the host-facing plugin, the audio thread and the editor window.
//!
//! [`Core`] owns the document, the loaded sample and the mailbox to the audio thread. It has no
//! lifetime ties to the host, so the editor (which may run on its own thread) can hold it.

use crate::doc::{self, Document, StateError};
use crate::params;
use plugin_kit::{Edits, Params, Retire};
use scratch_engine::{loader, Peaks, Program, SampleData, Telemetry};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::JoinHandle;

/// A decoded sample and what is needed to draw it.
#[derive(Clone)]
pub struct Loaded {
    pub data: Arc<SampleData>,
    pub peaks: Arc<Peaks>,
    pub path: PathBuf,
}

#[derive(Clone, Debug, PartialEq)]
pub enum SampleStatus {
    Empty,
    Loading(PathBuf),
    Ready,
    /// The file could not be loaded. Any previously loaded sample keeps playing.
    Failed { path: PathBuf, message: String },
}

/// The pseudo-key of moves started with the mouse, so releasing the button can end them.
pub const AUDITION_KEY: u8 = u8::MAX;

/// Messages to the audio thread.
pub enum Command {
    Sample(Option<Arc<SampleData>>),
    Program(Arc<Program>),
    NoteOn(u8),
    NoteOff(u8),
    StartMove(usize),
    StopMove,
    SelectCue(usize),
    /// Move the needle to this position in seconds.
    Seek(f64),
    /// Move the needle to `seconds` and start move `index` from there, held until
    /// `NoteOff(AUDITION_KEY)`.
    PlayHere { index: usize, seconds: f64 },
}

/// Latest engine state for the editor, written once per audio block.
pub struct TelemetryCell {
    position: AtomicU64,
    speed: AtomicU32,
    phase: AtomicU32,
    fader: AtomicU32,
    active_move: AtomicI32,
    cue: AtomicU32,
}

impl Default for TelemetryCell {
    fn default() -> Self {
        let cell = Self {
            position: AtomicU64::new(0),
            speed: AtomicU32::new(0),
            phase: AtomicU32::new(0),
            fader: AtomicU32::new(0),
            active_move: AtomicI32::new(0),
            cue: AtomicU32::new(0),
        };
        cell.store(&Telemetry { fader: 1.0, ..Telemetry::default() });
        cell
    }
}

impl TelemetryCell {
    pub fn store(&self, t: &Telemetry) {
        self.position.store(t.position.to_bits(), Ordering::Relaxed);
        self.speed.store(t.speed.to_bits(), Ordering::Relaxed);
        self.phase.store(t.phase.to_bits(), Ordering::Relaxed);
        self.fader.store(t.fader.to_bits(), Ordering::Relaxed);
        self.active_move.store(t.active_move.map_or(-1, |i| i as i32), Ordering::Relaxed);
        self.cue.store(t.cue as u32, Ordering::Relaxed);
    }

    pub fn load(&self) -> Telemetry {
        Telemetry {
            position: f64::from_bits(self.position.load(Ordering::Relaxed)),
            speed: f32::from_bits(self.speed.load(Ordering::Relaxed)),
            phase: f32::from_bits(self.phase.load(Ordering::Relaxed)),
            fader: f32::from_bits(self.fader.load(Ordering::Relaxed)),
            active_move: usize::try_from(self.active_move.load(Ordering::Relaxed)).ok(),
            cue: self.cue.load(Ordering::Relaxed) as usize,
        }
    }
}

type Waker = Box<dyn Fn() + Send + Sync>;

pub struct Core {
    pub params: Params,
    pub edits: Edits,
    pub telemetry: TelemetryCell,
    doc: Mutex<Document>,
    sample: Mutex<Option<Loaded>>,
    status: Mutex<SampleStatus>,
    program: Mutex<Arc<Program>>,
    commands: Mutex<Vec<Command>>,
    retired_samples: Retire<SampleData>,
    retired_programs: Retire<Program>,
    load_generation: AtomicU64,
    loaders: Mutex<Vec<JoinHandle<()>>>,
    revision: AtomicU64,
    /// Tempo (f64 bits) the audio thread last passed to the engine, for the editor's previews.
    live_bpm: AtomicU64,
    motor_when_stopped: AtomicBool,
    waker: Mutex<Option<Waker>>,
    host_notifier: Mutex<Option<Waker>>,
    /// What each key does, as last worked out from the document.
    key_names: Mutex<Vec<(u8, String)>>,
    /// The host has not been told about the current `key_names` yet.
    key_names_changed: AtomicBool,
    /// Asks the host for a main-thread callback.
    main_thread_notifier: Mutex<Option<Waker>>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    // A panic elsewhere must not take the whole plugin down with it.
    m.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

impl Core {
    pub fn new() -> Arc<Self> {
        let doc = Document::default();
        let program = Arc::new(doc.compile());
        let motor_when_stopped = doc.settings.motor_when_stopped;
        let key_names = doc.key_names();
        let core = Self {
            params: Params::new(&params::DEFS),
            edits: Edits::default(),
            telemetry: TelemetryCell::default(),
            doc: Mutex::new(doc),
            sample: Mutex::new(None),
            status: Mutex::new(SampleStatus::Empty),
            program: Mutex::new(Arc::clone(&program)),
            commands: Mutex::new(Vec::with_capacity(256)),
            retired_samples: Retire::default(),
            retired_programs: Retire::default(),
            load_generation: AtomicU64::new(0),
            loaders: Mutex::new(Vec::new()),
            revision: AtomicU64::new(0),
            live_bpm: AtomicU64::new(params::DEFS[params::BPM].default.to_bits()),
            motor_when_stopped: AtomicBool::new(motor_when_stopped),
            waker: Mutex::new(None),
            host_notifier: Mutex::new(None),
            key_names: Mutex::new(key_names),
            key_names_changed: AtomicBool::new(false),
            main_thread_notifier: Mutex::new(None),
        };
        core.retired_programs.keep(&program);
        Arc::new(core)
    }

    // ---- document -----------------------------------------------------------------------------

    pub fn document(&self) -> Document {
        lock(&self.doc).clone()
    }

    /// Changes the document, then republishes it to the audio thread.
    pub fn edit<R>(&self, change: impl FnOnce(&mut Document) -> R) -> R {
        let (result, program, key_names) = {
            let mut doc = lock(&self.doc);
            let result = change(&mut doc);
            doc.sanitize();
            self.motor_when_stopped.store(doc.settings.motor_when_stopped, Ordering::Relaxed);
            (result, Arc::new(doc.compile()), doc.key_names())
        };
        self.publish(program);
        self.set_key_names(key_names);
        result
    }

    /// What each key does: `(key, name)` in key order.
    pub fn key_names(&self) -> Vec<(u8, String)> {
        lock(&self.key_names).clone()
    }

    /// True once after the key names changed; the caller then tells the host.
    pub fn take_key_names_changed(&self) -> bool {
        self.key_names_changed.swap(false, Ordering::AcqRel)
    }

    /// `notifier` asks the host to call the plugin back on its main thread.
    pub fn set_main_thread_notifier(&self, notifier: Option<Waker>) {
        *lock(&self.main_thread_notifier) = notifier;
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
        // The host may only be told on its main thread.
        if let Some(notify) = lock(&self.main_thread_notifier).as_ref() {
            notify();
        }
    }

    /// Audio thread: records the tempo in use.
    pub fn set_live_bpm(&self, bpm: f64) {
        self.live_bpm.store(bpm.to_bits(), Ordering::Relaxed);
    }

    /// The tempo the engine last ran at (the manual default until the audio thread has run).
    pub fn live_bpm(&self) -> f64 {
        f64::from_bits(self.live_bpm.load(Ordering::Relaxed))
    }

    /// Audio thread: whether the motor may run while the host transport is stopped.
    pub fn motor_when_stopped(&self) -> bool {
        self.motor_when_stopped.load(Ordering::Relaxed)
    }

    fn publish(&self, program: Arc<Program>) {
        self.retired_programs.keep(&program);
        *lock(&self.program) = Arc::clone(&program);
        self.send(Command::Program(program));
        self.touch();
    }

    /// Counter that changes whenever the document, the sample or its status changes.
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

    // ---- sample -------------------------------------------------------------------------------

    pub fn sample(&self) -> Option<Loaded> {
        lock(&self.sample).clone()
    }

    pub fn status(&self) -> SampleStatus {
        lock(&self.status).clone()
    }

    /// Starts decoding `path` in the background and returns immediately.
    pub fn load_sample(self: &Arc<Self>, path: &Path) {
        let generation = self.load_generation.fetch_add(1, Ordering::SeqCst) + 1;
        *lock(&self.status) = SampleStatus::Loading(path.to_owned());
        self.touch();

        let core = Arc::clone(self);
        let path = path.to_owned();
        let spawned = std::thread::Builder::new().name("scratch-load".into()).spawn({
            let path = path.clone();
            move || {
                let result = loader::load(&path);
                // A newer request (or shutdown) supersedes this one.
                if core.load_generation.load(Ordering::SeqCst) != generation {
                    return;
                }
                match result {
                    Ok(data) => {
                        let data = Arc::new(data);
                        let peaks = Arc::new(Peaks::build(&data));
                        core.install_sample(Some(Loaded { data, peaks, path }));
                    }
                    Err(e) => {
                        *lock(&core.status) = SampleStatus::Failed { path, message: e.to_string() };
                        core.touch();
                    }
                }
            }
        });
        match spawned {
            Ok(handle) => {
                let mut loaders = lock(&self.loaders);
                loaders.retain(|h| !h.is_finished());
                loaders.push(handle);
            }
            Err(e) => {
                *lock(&self.status) = SampleStatus::Failed { path, message: format!("cannot start loading: {e}") };
                self.touch();
            }
        }
    }

    pub fn clear_sample(&self) {
        self.load_generation.fetch_add(1, Ordering::SeqCst);
        self.install_sample(None);
    }

    fn install_sample(&self, loaded: Option<Loaded>) {
        if let Some(l) = &loaded {
            self.retired_samples.keep(&l.data);
        }
        // Cues past the end of the new sample could not be reached in the waveform to delete them.
        // The pruned program goes out first, then the cue selection, then the sample, which parks
        // the needle on the (already valid) selected cue.
        match &loaded {
            Some(l) => {
                let current = self.params.get(params::CUE) as usize;
                let (duration, path) = (l.data.duration(), l.path.clone());
                let next = self.edit(|d| {
                    d.sample_path = Some(path);
                    d.drop_cues_beyond(duration, current)
                });
                if next != current {
                    self.param_set(params::CUE, next as f64);
                    self.send(Command::SelectCue(next));
                }
            }
            None => lock(&self.doc).sample_path = None,
        }
        *lock(&self.status) = if loaded.is_some() { SampleStatus::Ready } else { SampleStatus::Empty };
        let data = loaded.as_ref().map(|l| Arc::clone(&l.data));
        *lock(&self.sample) = loaded;
        self.send(Command::Sample(data));
        self.touch();
    }

    // ---- audio thread mailbox -----------------------------------------------------------------

    pub fn send(&self, command: Command) {
        let mut commands = lock(&self.commands);
        // Nothing drains the mailbox while the plugin is not running; do not let it grow forever.
        if commands.len() >= 1024 {
            commands.retain(|c| matches!(c, Command::Sample(_) | Command::Program(_)));
        }
        commands.push(command);
    }

    /// Audio thread: swaps the pending commands into `out` (which must be empty and
    /// pre-allocated). Never waits; if the mailbox is busy the commands arrive next block.
    pub fn take_commands(&self, out: &mut Vec<Command>) {
        if let Ok(mut commands) = self.commands.try_lock() {
            if !commands.is_empty() {
                std::mem::swap(&mut *commands, out);
            }
        }
    }

    /// What a freshly activated audio processor should start from.
    pub fn snapshot(&self) -> (Arc<Program>, Option<Arc<SampleData>>) {
        // Anything still queued is already reflected in the snapshot.
        lock(&self.commands).clear();
        (Arc::clone(&lock(&self.program)), lock(&self.sample).as_ref().map(|l| Arc::clone(&l.data)))
    }

    // ---- saved state --------------------------------------------------------------------------

    pub fn save_state(&self) -> Vec<u8> {
        doc::save_state(&self.params, &lock(&self.doc))
    }

    /// Restores a saved state and starts reloading its sample.
    pub fn load_state(self: &Arc<Self>, bytes: &[u8]) -> Result<(), StateError> {
        let (values, doc) = doc::load_state(bytes)?;
        self.params.reset();
        for (key, value) in values {
            if let Some(i) = self.params.index_of_key(&key) {
                self.params.set(i, value);
            }
        }
        let path = doc.sample_path.clone();
        let program = Arc::new(doc.compile());
        let key_names = doc.key_names();
        self.motor_when_stopped.store(doc.settings.motor_when_stopped, Ordering::Relaxed);
        *lock(&self.doc) = doc;
        self.publish(program);
        self.set_key_names(key_names);
        self.send(Command::SelectCue(self.params.get(params::CUE) as usize));
        // The previous project's sample must not keep playing, even if the new one fails to load.
        self.clear_sample();
        if let Some(path) = path {
            lock(&self.doc).sample_path = Some(path.clone());
            self.load_sample(&path);
        }
        Ok(())
    }

    /// Stops background work. Must be called before the plugin library can be unloaded.
    pub fn shutdown(&self) {
        self.load_generation.fetch_add(1, Ordering::SeqCst);
        self.set_waker(None);
        self.set_host_notifier(None);
        self.set_main_thread_notifier(None);
        let handles: Vec<_> = lock(&self.loaders).drain(..).collect();
        for handle in handles {
            let _ = handle.join();
        }
        self.retired_samples.collect();
        self.retired_programs.collect();
    }
}
