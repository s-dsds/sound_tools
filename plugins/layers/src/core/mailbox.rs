//! What goes to the audio thread: programs, notes from the editor and previews. The audio thread
//! takes them without waiting; while it does not run, the mailbox stays bounded.

use super::{lock, Core};
use layers_engine::Program;
use sample_kit::SampleData;
use std::sync::Arc;

/// Commands kept while nothing drains the mailbox.
pub const MAILBOX_LIMIT: usize = 256;

#[derive(Clone)]
pub enum Command {
    /// Key and velocity (0 to 1).
    NoteOn(u8, f32),
    NoteOff(u8),
    /// Fades every voice out quickly.
    AllOff,
    /// Plays a sound by itself on the main output; `None` stops.
    Preview(Option<Arc<SampleData>>),
}

impl Core {
    pub(super) fn send(&self, command: Command) {
        let mut commands = lock(&self.commands);
        if commands.len() >= MAILBOX_LIMIT {
            // Nobody listens. What is in it is replaced by what leaves nothing sounding.
            commands.clear();
            commands.push(Command::AllOff);
            commands.push(Command::Preview(None));
        }
        commands.push(command);
    }

    /// The mouse presses a key: plays it, letting go of the one it held before.
    pub fn press_pointer(&self, key: u8, velocity: f32) {
        let previous = lock(&self.pointer).replace(key);
        if previous == Some(key) {
            return;
        }
        if let Some(previous) = previous {
            self.send(Command::NoteOff(previous));
        }
        self.send(Command::NoteOn(key, velocity));
    }

    /// Lets go of the key held with the mouse, if any.
    pub fn release_pointer(&self) {
        let previous = lock(&self.pointer).take();
        if let Some(previous) = previous {
            self.send(Command::NoteOff(previous));
        }
    }

    /// The key held down with the mouse.
    pub fn pointer_key(&self) -> Option<u8> {
        *lock(&self.pointer)
    }

    pub fn all_off(&self) {
        self.send(Command::AllOff);
    }

    /// Audio thread: swaps the pending commands into `out` (which must be empty, with room for
    /// [`MAILBOX_LIMIT`] + 1 commands). If the mailbox is busy they arrive next block.
    pub fn take_commands(&self, out: &mut Vec<Command>) {
        if let Ok(mut commands) = self.commands.try_lock() {
            if !commands.is_empty() {
                std::mem::swap(&mut *commands, out);
            }
        }
    }

    /// Audio thread: the program to play from now on, if it changed. The one it replaces must simply be
    /// dropped: the core still holds it.
    pub fn take_program(&self) -> Option<Arc<Program>> {
        self.pending.try_lock().ok()?.take()
    }

    /// The program a freshly activated audio processor starts from. Anything still in the mailbox is a
    /// note for one that no longer exists.
    pub fn snapshot(&self) -> Arc<Program> {
        lock(&self.commands).clear();
        let current = lock(&self.program);
        lock(&self.pending).take();
        Arc::clone(&current)
    }
}
