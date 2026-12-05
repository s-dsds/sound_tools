//! State shared by the host-facing plugin, the audio thread and the editor window.
//!
//! [`Core`] owns the document and the mailbox to the audio thread, and carries what the audio
//! thread reports back (telemetry, the tape, the tempo). It has no lifetime ties to the host, so
//! the editor (which may run on its own thread) can hold it.

use crate::doc::{self, Document, NamedPad, StateError};
use crate::params;
use glitch_engine::{Bank, Pad, Scope, Telemetry};
use plugin_kit::transport::LiveTransport;
use plugin_kit::{Edits, Latest, Params};
use std::sync::atomic::{AtomicBool, AtomicU16, AtomicU64, AtomicU8, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

pub use plugin_kit::transport::SongPosition;

/// Messages to the audio thread.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Command {
    /// Every pad at once.
    Bank(Bank),
    /// One pad changed.
    Pad(usize, Pad),
    PadOn(usize),
    PadOff(usize),
    /// Releases every held pad.
    AllOff,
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
    /// Latest engine telemetry, written once per audio block.
    pub telemetry: Latest<Telemetry>,
    doc: Mutex<Document>,
    /// The document's first pad key, for the audio thread, which never locks the document.
    pad_base: AtomicU8,
    commands: Mutex<Vec<Command>>,
    /// Published by the audio processor when it is activated (on the main thread).
    tape: Mutex<Option<Tape>>,
    revision: AtomicU64,
    /// The pad held down with the mouse, or [`NO_PAD`].
    pointer: AtomicU16,
    /// The tempo and song position the audio thread last used.
    transport: LiveTransport,
    waker: Mutex<Option<Waker>>,
    host_notifier: Mutex<Option<Waker>>,
    /// Each pad key and its pad's name, as last worked out from the document.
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

const NO_PAD: u16 = u16::MAX;

/// Commands kept while nothing drains the mailbox (the plugin is not running).
const MAILBOX_LIMIT: usize = 256;

impl Core {
    pub fn new() -> Arc<Self> {
        let doc = Document::default();
        Arc::new(Self {
            params: Params::new(&params::DEFS),
            edits: Edits::default(),
            telemetry: Latest::default(),
            key_names: Mutex::new(doc.key_names()),
            pad_base: AtomicU8::new(doc.pad_base),
            doc: Mutex::new(doc),
            commands: Mutex::new(Vec::with_capacity(64)),
            tape: Mutex::new(None),
            revision: AtomicU64::new(0),
            pointer: AtomicU16::new(NO_PAD),
            transport: LiveTransport::new(params::DEFS[params::BPM].default),
            waker: Mutex::new(None),
            host_notifier: Mutex::new(None),
            key_names_changed: AtomicBool::new(false),
            main_thread_notifier: Mutex::new(None),
        })
    }

    // ---- document -----------------------------------------------------------------------------

    pub fn document(&self) -> Document {
        lock(&self.doc).clone()
    }

    /// Changes pad `index` (sanitised), then hands just that pad to the audio thread.
    pub fn edit_pad<R>(&self, index: usize, change: impl FnOnce(&mut NamedPad) -> R) -> R {
        let (result, doc) = {
            let mut doc = lock(&self.doc);
            let result = change(&mut doc.pads[index]);
            doc.sanitize();
            (result, doc.clone())
        };
        self.send(Command::Pad(index, doc.pads[index].pad));
        self.published(&doc);
        result
    }

    /// Changes anything in the document (sanitised), then hands every pad to the audio thread.
    pub fn edit<R>(&self, change: impl FnOnce(&mut Document) -> R) -> R {
        let (result, doc) = {
            let mut doc = lock(&self.doc);
            let result = change(&mut doc);
            doc.sanitize();
            (result, doc.clone())
        };
        self.send(Command::Bank(doc.bank()));
        self.published(&doc);
        result
    }

    /// Everything that follows a document change, once the audio thread has its part.
    fn published(&self, doc: &Document) {
        self.pad_base.store(doc.pad_base, Ordering::Relaxed);
        self.set_key_names(doc.key_names());
        self.touch();
    }

    /// The first pad key. Safe on the audio thread.
    pub fn pad_base(&self) -> u8 {
        self.pad_base.load(Ordering::Relaxed)
    }

    /// Each pad key and its pad's name, in key order.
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

    /// Audio thread: where the host's song is, or `None` when the host is not playing, does not
    /// say, or the tricks do not follow its tempo.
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
        // The pads as they are now replace every pad edit, and no pad may be left held.
        if commands.len() >= MAILBOX_LIMIT {
            commands.clear();
            commands.push(Command::AllOff);
            commands.push(Command::Bank(lock(&self.doc).bank()));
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

    /// The mouse presses pad `index`: plays it, letting go of the pad it held before.
    pub fn press_pointer(&self, index: usize) {
        if let Some(previous) = self.pointer_pad_swap(index as u16) {
            self.send(Command::PadOff(previous));
        }
        self.send(Command::PadOn(index));
    }

    /// Lets go of the pad held with the mouse, if any. Releases only that pad, never the ones
    /// the host holds.
    pub fn release_pointer(&self) {
        if let Some(pad) = self.pointer_pad_swap(NO_PAD) {
            self.send(Command::PadOff(pad));
        }
    }

    /// The pad held down with the mouse.
    pub fn pointer_pad(&self) -> Option<usize> {
        let pad = self.pointer.load(Ordering::Relaxed);
        (pad != NO_PAD).then_some(usize::from(pad))
    }

    fn pointer_pad_swap(&self, pad: u16) -> Option<usize> {
        let previous = self.pointer.swap(pad, Ordering::AcqRel);
        (previous != NO_PAD).then_some(usize::from(previous))
    }

    /// The pads a freshly activated audio processor should start from.
    pub fn snapshot(&self) -> Bank {
        // Anything still queued is already reflected in the document, and no pad is held in a
        // new processor.
        lock(&self.commands).clear();
        lock(&self.doc).bank()
    }

    // ---- saved state --------------------------------------------------------------------------

    pub fn save_state(&self) -> Vec<u8> {
        doc::save_state(&self.params, &lock(&self.doc))
    }

    pub fn load_state(&self, bytes: &[u8]) -> Result<(), StateError> {
        let (values, doc) = doc::load_state(bytes)?;
        self.params.load(&values);
        self.edit(move |d| *d = doc);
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
    use glitch_engine::Kind;

    #[test]
    fn telemetry_survives_the_cell() {
        let core = Core::new();
        assert_eq!(core.telemetry.load(), Telemetry::default());
        let mut t = Telemetry { active: 0b101, chaos: 0b100, sounding: 0b1, peak: 0.5, ..Telemetry::default() };
        t.tape.active = true;
        t.tape.head = 1 << 40;
        t.tape.window_start = 12.5;
        t.tape.read_pos = 99.25;
        core.telemetry.store(t);
        assert_eq!(core.telemetry.load(), t);
    }

    #[test]
    fn the_mailbox_stays_bounded_and_ends_with_the_pads_as_they_are() {
        let core = Core::new();
        core.edit_pad(3, |p| p.pad = p.pad.with("decay", 0.5));
        for _ in 0..3000 {
            core.send(Command::PadOn(1));
        }
        let mut out = Vec::new();
        core.take_commands(&mut out);
        assert!(out.len() <= MAILBOX_LIMIT);
        assert_eq!(out[..2], [Command::AllOff, Command::Bank(core.document().bank())]);
        let Command::Bank(bank) = out[1] else { unreachable!() };
        assert_eq!(bank[3].get("decay"), 0.5, "the pad edit is in the bank");
    }

    #[test]
    fn releasing_the_pointer_lets_go_of_its_pad_once_and_only_that_pad() {
        let core = Core::new();
        core.release_pointer();
        core.press_pointer(2);
        core.press_pointer(5);
        assert_eq!(core.pointer_pad(), Some(5));
        core.release_pointer();
        core.release_pointer();
        assert_eq!(core.pointer_pad(), None);
        let mut out = Vec::with_capacity(16);
        core.take_commands(&mut out);
        assert_eq!(out, [Command::PadOn(2), Command::PadOff(2), Command::PadOn(5), Command::PadOff(5)]);
    }

    #[test]
    fn pad_edits_send_one_pad_and_rename_the_keys() {
        let core = Core::new();
        assert!(!core.take_key_names_changed());
        let revision = core.revision();
        core.edit_pad(2, |p| p.name = "Tiny".to_owned());
        assert!(core.revision() > revision);
        assert!(core.take_key_names_changed());
        assert!(!core.take_key_names_changed(), "once");
        assert_eq!(core.key_names()[2], (38, "Tiny".to_owned()));
        let mut out = Vec::with_capacity(16);
        core.take_commands(&mut out);
        assert_eq!(out, [Command::Pad(2, core.document().pads[2].pad)]);
        // Changes that rename nothing are not announced.
        core.edit_pad(2, |p| p.pad = p.pad.with("decay", 0.25));
        assert!(!core.take_key_names_changed());
        // Edits are sanitised.
        core.edit_pad(2, |p| p.name = "a".repeat(100));
        assert_eq!(core.document().pads[2].name.len(), crate::doc::MAX_NAME);
    }

    #[test]
    fn moving_the_pads_reaches_the_audio_thread_and_renames_the_keys() {
        let core = Core::new();
        assert_eq!(core.pad_base(), 36);
        core.edit(|d| {
            d.pad_base = 60;
            d.set_kind(0, Kind::Crush);
        });
        assert_eq!(core.pad_base(), 60);
        assert!(core.take_key_names_changed());
        assert_eq!(core.key_names()[0], (60, "Crush".to_owned()));
        let mut out = Vec::new();
        core.take_commands(&mut out);
        assert_eq!(out, [Command::Bank(core.document().bank())]);
        assert_eq!(core.snapshot()[0].kind, Kind::Crush);
        core.edit(|d| d.pad_base = 255);
        assert_eq!(core.pad_base(), crate::doc::MAX_PAD_BASE);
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
