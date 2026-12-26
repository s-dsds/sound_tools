//! Notes played in the editor, on their way to the audio thread, which takes them without
//! waiting; while it does not run, the mailbox stays bounded.

use super::{lock, Core, NO_KEY};
use std::sync::atomic::Ordering;

/// Who holds a key down. It sounds for as long as anybody does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Holder {
    Host = 1,
    /// A key pressed in the window.
    Mouse = 2,
    /// "Listen": see [`Core::hold_keys`].
    Listen = 4,
}

/// Commands kept while nothing drains the mailbox (the plugin is not processing).
pub const MAILBOX_LIMIT: usize = 256;

/// Messages to the audio thread.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Command {
    /// A MIDI key at a velocity (0..=1), pressed in the window; on this string, 0 the lowest, if
    /// somebody pointed at one.
    NoteOn { key: u8, velocity: f32, string: Option<u8> },
    NoteOff(u8),
    /// Holds down the keys whose bits are set, and no others, for [`Core::hold_keys`]: the `turn`th
    /// time it does.
    Listen { keys: u128, turn: u32 },
    /// Lets go of them.
    LetRing,
    /// The pitch wheel, -1..=1.
    Bend(f32),
    /// The modulation wheel, 0..=1.
    Wheel(f32),
    /// Kicks the box at a place of the rig, this hard (0..=1), if it has springs.
    Kick { place: u8, strength: f32 },
    /// Silence within a few milliseconds.
    AllOff,
}

impl Core {
    /// Plays MIDI key `key` at `velocity` (0..=1).
    pub fn press_key(&self, key: u8, velocity: f32) {
        self.press(key, velocity, None);
    }

    fn press(&self, key: u8, velocity: f32, string: Option<u8>) {
        if key < 128 {
            self.send(Command::NoteOn { key, velocity, string });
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

    /// Kicks the springs of the box at `place`, 0..=1 hard. Any other box takes no notice.
    pub fn kick(&self, place: usize, strength: f32) {
        if let Ok(place) = u8::try_from(place) {
            self.send(Command::Kick { place, strength });
        }
    }

    /// Silences everything within a few milliseconds.
    pub fn all_off(&self) {
        self.send(Command::AllOff);
    }

    /// The mouse presses `key` on the keyboard on screen: plays it, then lets go of the key it
    /// held before (so gliding along the keyboard plays legato).
    pub fn press_pointer(&self, key: u8, velocity: f32) {
        self.point(key, velocity, None);
    }

    /// The same on a string of the picture, 0 the lowest: the note is played there and nowhere else,
    /// if the string has it.
    pub fn press_string(&self, key: u8, velocity: f32, string: usize) {
        self.point(key, velocity, u8::try_from(string).ok());
    }

    fn point(&self, key: u8, velocity: f32, string: Option<u8>) {
        if key >= 128 {
            return;
        }
        let previous = self.pointer.swap(u16::from(key), Ordering::AcqRel);
        if previous == u16::from(key) {
            return;
        }
        self.press(key, velocity, string);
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
    /// free. Keys held like this before come up. It also ends when the host silences everything.
    pub fn hold_keys(&self, keys: &[u8]) {
        let keys = keys.iter().filter(|key| **key < 128).fold(0, |all, key| all | 1u128 << key);
        let turn = self.listens.fetch_add(1, Ordering::Relaxed).wrapping_add(1);
        // 0 stands for nothing held.
        self.send(Command::Listen { keys, turn: turn.max(1) });
    }

    /// Lets go of what [`Core::hold_keys`] holds.
    pub fn let_ring(&self) {
        if self.listening.swap(0, Ordering::AcqRel) != 0 {
            self.send(Command::LetRing);
        }
    }

    /// Whether keys are held for the user.
    pub fn is_holding(&self) -> bool {
        self.listening.load(Ordering::Acquire) != 0
    }

    /// Audio thread: nothing is left of what the `turn`th [`Core::hold_keys`] held. One that came
    /// after it goes on.
    pub fn listen_ended(&self, turn: u32) {
        let _ = self.listening.compare_exchange(turn, 0, Ordering::AcqRel, Ordering::Relaxed);
    }

    /// The key held down with the mouse.
    pub fn pointer_key(&self) -> Option<u8> {
        let key = self.pointer.load(Ordering::Relaxed);
        (key != NO_KEY).then_some(key as u8)
    }

    /// Puts `command` in the mailbox. Nothing drains it while the plugin is not processing; it
    /// does not grow forever: when full, what is in it is replaced by silence.
    fn send(&self, command: Command) {
        let mut commands = lock(&self.commands);
        if commands.len() >= MAILBOX_LIMIT {
            commands.clear();
            commands.push(Command::AllOff);
            self.listening.store(0, Ordering::Release);
        }
        if let Command::Listen { turn, .. } = command {
            self.listening.store(turn, Ordering::Release);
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

    /// Throws away what is in the mailbox: notes for an audio thread that no longer exists.
    pub fn clear_commands(&self) {
        let mut commands = lock(&self.commands);
        commands.clear();
        self.listening.store(0, Ordering::Release);
    }
}
