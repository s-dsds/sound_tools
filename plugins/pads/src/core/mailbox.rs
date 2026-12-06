//! Messages to the audio thread: notes from the editor and auditions. The audio thread takes
//! them without waiting; while it does not run, the mailbox stays bounded.

use super::{lock, Core, NO_PAD};
use pads_engine::{Kit, PADS};
use sample_kit::SampleData;
use std::sync::atomic::Ordering;
use std::sync::Arc;

/// Commands kept while nothing drains the mailbox (the plugin is not processing).
pub const MAILBOX_LIMIT: usize = 256;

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

/// Puts `command` in the mailbox. Nothing drains it while the plugin is not processing; it does
/// not grow forever: when full, what is in it is replaced by the commands that leave nothing
/// sounding (no pad held, no audition playing).
pub(super) fn post(commands: &mut Vec<Command>, command: Command) {
    if commands.len() >= MAILBOX_LIMIT {
        commands.clear();
        commands.push(Command::AllOff);
        commands.push(Command::Audition(None));
    }
    commands.push(command);
}

impl Core {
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

    pub(super) fn send(&self, command: Command) {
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
}
