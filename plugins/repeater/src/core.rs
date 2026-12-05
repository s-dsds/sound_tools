//! State shared by the host-facing plugin, the audio thread and the editor window.
//!
//! [`Core`] owns the document and the mailbox to the audio thread, and carries what the audio
//! thread reports back (telemetry, the tape, the tempo). It has no lifetime ties to the host, so
//! the editor (which may run on its own thread) can hold it.

use crate::doc::{self, Document, StateError};
use crate::params;
use plugin_kit::transport::LiveTransport;
use plugin_kit::{Edits, Params};
use repeater_engine::{Layout, Scope, Source, Telemetry};
use std::sync::atomic::{AtomicBool, AtomicU16, AtomicU32, AtomicU64, Ordering};

pub use plugin_kit::transport::SongPosition;
use std::sync::{Arc, Mutex, MutexGuard};

/// Messages to the audio thread.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Command {
    Layout(Layout),
    NoteOn(u8),
    NoteOff(u8),
    AllNotesOff,
}

/// Latest engine telemetry for the editor, written once per audio block.
///
/// Each field is its own atomic, so a reader may see fields of two consecutive blocks mixed;
/// that is fine for drawing.
pub struct TelemetryCell {
    active: AtomicBool,
    head: AtomicU64,
    window_start: AtomicU64,
    window_len: AtomicU64,
    read_pos: AtomicU64,
    period: AtomicU64,
    phase: AtomicU32,
    pass: AtomicU32,
    source: AtomicU32,
    modifiers: AtomicU32,
    gain: AtomicU32,
    speed: AtomicU32,
}

const SOURCE_DIVISION: u32 = 1 << 16;
const SOURCE_TONE: u32 = 2 << 16;

fn encode_source(source: Source) -> u32 {
    match source {
        Source::None => 0,
        Source::Division(d) => SOURCE_DIVISION | (d as u32 & 0xffff),
        Source::Tone(key) => SOURCE_TONE | u32::from(key),
    }
}

fn decode_source(bits: u32) -> Source {
    match bits & !0xffff {
        SOURCE_DIVISION => Source::Division((bits & 0xffff) as usize),
        SOURCE_TONE => Source::Tone((bits & 0xff) as u8),
        _ => Source::None,
    }
}

impl Default for TelemetryCell {
    fn default() -> Self {
        let cell = Self {
            active: AtomicBool::new(false),
            head: AtomicU64::new(0),
            window_start: AtomicU64::new(0),
            window_len: AtomicU64::new(0),
            read_pos: AtomicU64::new(0),
            period: AtomicU64::new(0),
            phase: AtomicU32::new(0),
            pass: AtomicU32::new(0),
            source: AtomicU32::new(0),
            modifiers: AtomicU32::new(0),
            gain: AtomicU32::new(0),
            speed: AtomicU32::new(0),
        };
        cell.store(&Telemetry::default());
        cell
    }
}

impl TelemetryCell {
    pub fn store(&self, t: &Telemetry) {
        let r = Ordering::Relaxed;
        self.active.store(t.active, r);
        self.head.store(t.head, r);
        self.window_start.store(t.window_start.to_bits(), r);
        self.window_len.store(t.window_len.to_bits(), r);
        self.read_pos.store(t.read_pos.to_bits(), r);
        self.period.store(t.period.to_bits(), r);
        self.phase.store(t.phase.to_bits(), r);
        self.pass.store(t.pass, r);
        self.source.store(encode_source(t.source), r);
        self.modifiers.store(u32::from(t.modifiers), r);
        self.gain.store(t.gain.to_bits(), r);
        self.speed.store(t.speed.to_bits(), r);
    }

    pub fn load(&self) -> Telemetry {
        let r = Ordering::Relaxed;
        Telemetry {
            active: self.active.load(r),
            head: self.head.load(r),
            window_start: f64::from_bits(self.window_start.load(r)),
            window_len: f64::from_bits(self.window_len.load(r)),
            read_pos: f64::from_bits(self.read_pos.load(r)),
            period: f64::from_bits(self.period.load(r)),
            phase: f32::from_bits(self.phase.load(r)),
            pass: self.pass.load(r),
            source: decode_source(self.source.load(r)),
            modifiers: self.modifiers.load(r) as u8,
            gain: f32::from_bits(self.gain.load(r)),
            speed: f32::from_bits(self.speed.load(r)),
        }
    }
}

/// The tape the audio thread records into, for drawing.
#[derive(Clone)]
pub struct Tape {
    pub scope: Arc<Scope>,
    pub sample_rate: f64,
}

type Waker = Box<dyn Fn() + Send + Sync>;

pub struct Core {
    pub params: Params,
    pub edits: Edits,
    pub telemetry: TelemetryCell,
    doc: Mutex<Document>,
    commands: Mutex<Vec<Command>>,
    /// Published by the audio processor when it is activated (on the main thread).
    tape: Mutex<Option<Tape>>,
    revision: AtomicU64,
    /// The key held down with the mouse on a pad, or [`NO_KEY`].
    pointer: AtomicU16,
    /// The tempo and song position the audio thread last used.
    transport: LiveTransport,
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

const NO_KEY: u16 = u16::MAX;

/// Commands kept while nothing drains the mailbox (the plugin is not running).
const MAILBOX_LIMIT: usize = 1024;

impl Core {
    pub fn new() -> Arc<Self> {
        let doc = Document::default();
        Arc::new(Self {
            params: Params::new(&params::DEFS),
            edits: Edits::default(),
            telemetry: TelemetryCell::default(),
            key_names: Mutex::new(doc.key_names()),
            doc: Mutex::new(doc),
            commands: Mutex::new(Vec::with_capacity(256)),
            tape: Mutex::new(None),
            revision: AtomicU64::new(0),
            pointer: AtomicU16::new(NO_KEY),
            transport: LiveTransport::new(params::DEFS[params::BPM].default),
            waker: Mutex::new(None),
            host_notifier: Mutex::new(None),
            key_names_changed: AtomicBool::new(false),
            main_thread_notifier: Mutex::new(None),
        })
    }

    // ---- document -----------------------------------------------------------------------------

    pub fn document(&self) -> Document {
        *lock(&self.doc)
    }

    /// Changes the document, then hands the new layout to the audio thread.
    pub fn edit<R>(&self, change: impl FnOnce(&mut Document) -> R) -> R {
        let (result, doc) = {
            let mut doc = lock(&self.doc);
            let result = change(&mut doc);
            doc.sanitize();
            (result, *doc)
        };
        self.publish(&doc);
        result
    }

    fn publish(&self, doc: &Document) {
        self.send(Command::Layout(doc.layout));
        self.set_key_names(doc.key_names());
        self.touch();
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

    // ---- what the audio thread reports --------------------------------------------------------

    /// Audio thread: records the tempo in use, and whether it is the host's.
    pub fn set_live_bpm(&self, bpm: f64, from_host: bool) {
        self.transport.set_bpm(bpm, from_host);
    }

    /// The tempo the engine last ran at (the manual default until the audio thread has run).
    pub fn live_bpm(&self) -> f64 {
        self.transport.bpm()
    }

    /// The tempo in use is the host's (Tempo Sync is on and the host reports one).
    pub fn tempo_from_host(&self) -> bool {
        self.transport.from_host()
    }

    /// Audio thread: where the host's song is, or `None` when the host is not playing or does
    /// not say.
    pub fn set_song_position(&self, position: Option<SongPosition>) {
        self.transport.set_song_position(position);
    }

    pub fn song_position(&self) -> Option<SongPosition> {
        self.transport.song_position()
    }

    /// Main thread: the tape of the audio processor just activated.
    pub fn set_tape(&self, tape: Option<Tape>) {
        *lock(&self.tape) = tape;
        self.touch();
    }

    /// The tape being recorded, once audio has been activated.
    pub fn tape(&self) -> Option<Tape> {
        lock(&self.tape).clone()
    }

    // ---- editor -------------------------------------------------------------------------------

    /// Counter that changes whenever the document or the tape changes.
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

    pub fn send(&self, command: Command) {
        let mut commands = lock(&self.commands);
        // Nothing drains the mailbox while the plugin is not running; do not let it grow forever.
        // Only the newest layout matters, and no key may be left held.
        if commands.len() >= MAILBOX_LIMIT {
            let layout = commands.iter().rev().find_map(|c| if let Command::Layout(l) = c { Some(*l) } else { None });
            commands.clear();
            commands.push(Command::AllNotesOff);
            commands.extend(layout.map(Command::Layout));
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

    /// The mouse presses the pad for `key`: plays it, letting go of the pad it held before.
    pub fn press_pointer(&self, key: u8) {
        if let Some(previous) = self.pointer_key_swap(u16::from(key)) {
            self.send(Command::NoteOff(previous));
        }
        self.send(Command::NoteOn(key));
    }

    /// Lets go of the pad held with the mouse, if any. Releases only that key, never the ones
    /// the host holds.
    pub fn release_pointer(&self) {
        if let Some(key) = self.pointer_key_swap(NO_KEY) {
            self.send(Command::NoteOff(key));
        }
    }

    /// The key held down with the mouse on a pad.
    pub fn pointer_key(&self) -> Option<u8> {
        u8::try_from(self.pointer.load(Ordering::Relaxed)).ok()
    }

    fn pointer_key_swap(&self, key: u16) -> Option<u8> {
        u8::try_from(self.pointer.swap(key, Ordering::AcqRel)).ok()
    }

    /// The layout a freshly activated audio processor should start from.
    pub fn snapshot(&self) -> Layout {
        // Anything still queued is already reflected in the document, and no key is held in a
        // new processor.
        lock(&self.commands).clear();
        lock(&self.doc).layout
    }

    // ---- saved state --------------------------------------------------------------------------

    pub fn save_state(&self) -> Vec<u8> {
        doc::save_state(&self.params, &lock(&self.doc))
    }

    pub fn load_state(&self, bytes: &[u8]) -> Result<(), StateError> {
        let (values, doc) = doc::load_state(bytes)?;
        self.params.load(&values);
        *lock(&self.doc) = doc;
        self.publish(&doc);
        Ok(())
    }

    /// Drops every callback into the host or the window. Must be called before the plugin
    /// library can be unloaded.
    pub fn shutdown(&self) {
        self.set_waker(None);
        self.set_host_notifier(None);
        self.set_main_thread_notifier(None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn telemetry_survives_the_cell() {
        let cell = TelemetryCell::default();
        assert_eq!(cell.load(), Telemetry::default());
        for source in [Source::None, Source::Division(20), Source::Tone(127), Source::Tone(0), Source::Division(0)] {
            let t = Telemetry {
                active: true,
                head: 1 << 40,
                window_start: 12.5,
                window_len: 6000.0,
                read_pos: 99.25,
                period: 6000.0,
                phase: 0.5,
                pass: 3,
                source,
                modifiers: 0b10_0001,
                gain: 0.75,
                speed: -0.5,
            };
            cell.store(&t);
            assert_eq!(cell.load(), t);
        }
    }

    #[test]
    fn the_mailbox_stays_bounded_and_keeps_the_newest_layout() {
        let core = Core::new();
        let layout = Layout { mod_base: 0, ..Layout::default() };
        core.send(Command::Layout(layout));
        for _ in 0..3000 {
            core.send(Command::NoteOn(40));
        }
        let mut out = Vec::new();
        core.take_commands(&mut out);
        assert!(out.len() <= MAILBOX_LIMIT);
        assert_eq!(out[..2], [Command::AllNotesOff, Command::Layout(layout)]);
    }

    #[test]
    fn edits_reach_the_audio_thread_and_rename_the_keys() {
        let core = Core::new();
        assert!(!core.take_key_names_changed());
        let revision = core.revision();
        core.edit(|d| d.layout.rates[0] = 12);
        assert!(core.revision() > revision);
        assert!(core.take_key_names_changed());
        assert!(!core.take_key_names_changed(), "once");
        assert_eq!(core.key_names()[6], (36, "1/16".to_owned()));
        let mut out = Vec::with_capacity(16);
        core.take_commands(&mut out);
        assert_eq!(out, [Command::Layout(core.document().layout)]);
        // Changes that rename nothing are not announced.
        core.edit(|d| d.layout.tone_base = 60);
        assert!(!core.take_key_names_changed());
    }

    #[test]
    fn releasing_the_pointer_lets_go_of_its_key_once_and_only_that_key() {
        let core = Core::new();
        core.release_pointer();
        core.press_pointer(37);
        core.press_pointer(40);
        assert_eq!(core.pointer_key(), Some(40));
        core.release_pointer();
        core.release_pointer();
        assert_eq!(core.pointer_key(), None);
        let mut out = Vec::with_capacity(16);
        core.take_commands(&mut out);
        assert_eq!(out, [Command::NoteOn(37), Command::NoteOff(37), Command::NoteOn(40), Command::NoteOff(40)]);
    }

    #[test]
    fn song_position_is_absent_until_reported() {
        let core = Core::new();
        assert_eq!(core.song_position(), None);
        core.set_song_position(Some(SongPosition { head: 480, beat: 3.5 }));
        assert_eq!(core.song_position(), Some(SongPosition { head: 480, beat: 3.5 }));
        core.set_song_position(None);
        assert_eq!(core.song_position(), None);
    }
}
