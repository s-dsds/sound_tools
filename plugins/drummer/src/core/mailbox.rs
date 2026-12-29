//! Notes played in the editor, on their way to the audio thread, which takes them without
//! waiting; while it does not run, the mailbox stays bounded.

use super::{lock, Core};
use std::sync::atomic::Ordering;

/// Commands kept while nothing drains the mailbox (the plugin is not processing).
pub const MAILBOX_LIMIT: usize = 256;
/// No key is held with the mouse.
pub(super) const NO_KEY: u16 = u16::MAX;

/// Messages to the audio thread.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Command {
    /// A MIDI key at a velocity (0..=1).
    NoteOn { key: u8, velocity: f32 },
    NoteOff(u8),
    /// Silence within a few milliseconds.
    AllOff,
}

impl Core {
    fn send(&self, command: Command) {
        let mut commands = lock(&self.commands);
        if commands.len() >= MAILBOX_LIMIT {
            commands.clear();
            commands.push(Command::AllOff);
        }
        commands.push(command);
    }

    /// The mouse presses `key` on the keyboard on screen: plays it, then lets go of the key it
    /// held before, so gliding along the keyboard plays tied notes.
    pub fn press_pointer(&self, key: u8, velocity: f32) {
        if key > 127 {
            return;
        }
        let previous = self.pointer.swap(u16::from(key), Ordering::AcqRel);
        if previous == u16::from(key) {
            return;
        }
        self.send(Command::NoteOn { key, velocity });
        if let Ok(previous) = u8::try_from(previous) {
            self.send(Command::NoteOff(previous));
        }
    }

    /// Lets go of the key held with the mouse, if any.
    pub fn release_pointer(&self) {
        if let Ok(key) = u8::try_from(self.pointer.swap(NO_KEY, Ordering::AcqRel)) {
            self.send(Command::NoteOff(key));
        }
    }

    pub fn pointer_key(&self) -> Option<u8> {
        u8::try_from(self.pointer.load(Ordering::Relaxed)).ok()
    }

    pub fn all_off(&self) {
        self.send(Command::AllOff);
    }

    /// Audio thread: swaps the pending commands into `out` (which must be empty, with room for
    /// [`MAILBOX_LIMIT`] + 1). Never waits; if the mailbox is busy they arrive next block.
    pub fn take_commands(&self, out: &mut Vec<Command>) {
        if let Ok(mut commands) = self.commands.try_lock() {
            if !commands.is_empty() {
                std::mem::swap(&mut *commands, out);
            }
        }
    }

    /// Throws away notes meant for an audio thread that no longer exists.
    pub fn clear_commands(&self) {
        lock(&self.commands).clear();
    }
}
