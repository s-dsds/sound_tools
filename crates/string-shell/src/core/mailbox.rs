//! Notes played in the editor, on their way to the audio thread, which takes them without
//! waiting; while it does not run, the mailbox stays bounded.

use super::{lock, Core, NO_KEY};
use std::sync::atomic::Ordering;

/// Commands kept while nothing drains the mailbox (the plugin is not processing).
pub const MAILBOX_LIMIT: usize = 256;

/// Messages to the audio thread.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Command {
    /// A MIDI key at a velocity (0..=1).
    NoteOn { key: u8, velocity: f32 },
    NoteOff(u8),
    /// The pitch wheel, -1..=1.
    Bend(f32),
    /// The modulation wheel, 0..=1.
    Wheel(f32),
    /// Silence within a few milliseconds.
    AllOff,
}

/// Puts `command` in the mailbox. Nothing drains it while the plugin is not processing; it does
/// not grow forever: when full, what is in it is replaced by silence.
fn post(commands: &mut Vec<Command>, command: Command) {
    if commands.len() >= MAILBOX_LIMIT {
        commands.clear();
        commands.push(Command::AllOff);
    }
    commands.push(command);
}

impl Core {
    /// Plays MIDI key `key` at `velocity` (0..=1), as from the host.
    pub fn press_key(&self, key: u8, velocity: f32) {
        if key < 128 {
            self.send(Command::NoteOn { key, velocity });
        }
    }

    pub fn release_key(&self, key: u8) {
        if key < 128 {
            self.send(Command::NoteOff(key));
        }
    }

    /// The pitch wheel on screen, -1..=1. [`Core::release_pointer`] lets go of it.
    pub fn pitch_bend(&self, bend: f32) {
        self.pointer_bend.store(bend != 0.0, Ordering::Release);
        self.send(Command::Bend(bend));
    }

    /// The modulation wheel on screen, 0..=1.
    pub fn mod_wheel(&self, value: f32) {
        self.send(Command::Wheel(value));
    }

    /// Silences everything within a few milliseconds.
    pub fn all_off(&self) {
        self.send(Command::AllOff);
    }

    /// The mouse presses `key` on the keyboard on screen: plays it, then lets go of the key it
    /// held before (so gliding along the keyboard plays legato).
    pub fn press_pointer(&self, key: u8, velocity: f32) {
        if key >= 128 {
            return;
        }
        let previous = self.pointer.swap(u16::from(key), Ordering::AcqRel);
        if previous == u16::from(key) {
            return;
        }
        self.press_key(key, velocity);
        if previous != NO_KEY {
            self.release_key(previous as u8);
        }
    }

    /// Lets go of the key held with the mouse, if any, and of the pitch wheel, which springs back.
    pub fn release_pointer(&self) {
        let previous = self.pointer.swap(NO_KEY, Ordering::AcqRel);
        if previous != NO_KEY {
            self.release_key(previous as u8);
        }
        if self.pointer_bend.swap(false, Ordering::AcqRel) {
            self.send(Command::Bend(0.0));
        }
    }

    /// Holds `keys` down until [`Core::let_ring`], so that a pattern can be heard with both hands
    /// free. Keys held like this before come up.
    pub fn hold_keys(&self, keys: &[u8]) {
        self.let_ring();
        let mut held = lock(&self.held);
        for &key in keys {
            self.press_key(key, 0.75);
        }
        held.extend_from_slice(keys);
    }

    /// Lets go of what [`Core::hold_keys`] holds.
    pub fn let_ring(&self) {
        let held = std::mem::take(&mut *lock(&self.held));
        for key in held {
            self.release_key(key);
        }
    }

    /// Whether keys are held for the user.
    pub fn is_holding(&self) -> bool {
        !lock(&self.held).is_empty()
    }

    /// The key held down with the mouse.
    pub fn pointer_key(&self) -> Option<u8> {
        let key = self.pointer.load(Ordering::Relaxed);
        (key != NO_KEY).then_some(key as u8)
    }

    fn send(&self, command: Command) {
        post(&mut lock(&self.commands), command);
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

    /// Throws away what is in the mailbox: notes for an audio thread that no longer exists.
    pub fn clear_commands(&self) {
        lock(&self.commands).clear();
        lock(&self.held).clear();
    }
}
