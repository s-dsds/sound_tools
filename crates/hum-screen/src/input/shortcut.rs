//! A key with modifiers, as commands are bound to and as menus show it.

use super::{Key, KeyEvent, Mods, Physical};
use std::fmt;
use std::str::FromStr;

/// Written `Ctrl+Shift+S`, `F5`, or `Ctrl+[KeyQ]` for a place on the keyboard.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Shortcut {
    pub mods: Mods,
    pub key: ShortcutKey,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ShortcutKey {
    /// By what the key does. Letters are small here.
    Key(Key),
    /// By its place, whatever the layout.
    Position(Physical),
}

/// A text that is no shortcut.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BadShortcut(pub String);

impl fmt::Display for BadShortcut {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "not a shortcut: {:?}", self.0)
    }
}

impl std::error::Error for BadShortcut {}

impl Shortcut {
    pub fn new(mods: Mods, key: Key) -> Self {
        let key = match key {
            Key::Char(ch) => Key::Char(small(ch)),
            key => key,
        };
        Self { mods, key: ShortcutKey::Key(key) }
    }

    pub fn at(mods: Mods, physical: Physical) -> Self {
        Self { mods, key: ShortcutKey::Position(physical) }
    }

    /// True if this key going down is the shortcut.
    ///
    /// Digits also count by their place in the top row, for layouts that type them with shift. For
    /// other signs shift is only looked at if the shortcut names it: whether a sign needs it depends on
    /// the layout.
    pub fn matches(&self, event: &KeyEvent) -> bool {
        if !event.down {
            return false;
        }
        let same_mods = event.mods == self.mods;
        match self.key {
            ShortcutKey::Position(physical) => same_mods && event.physical == physical,
            ShortcutKey::Key(Key::Char(ch)) => {
                let same = matches!(event.key, Key::Char(typed) if small(typed) == ch);
                if ch.is_ascii_digit() {
                    same_mods && (same || event.digit() == ch.to_digit(10))
                } else if ch.is_alphabetic() {
                    same_mods && same
                } else {
                    same && (same_mods || Mods { shift: false, ..event.mods } == self.mods)
                }
            }
            ShortcutKey::Key(key) => same_mods && event.key == key,
        }
    }

    /// The key press that this shortcut stands for, on a US keyboard: for tests, and for a remote
    /// control that sends keys by name.
    pub fn event(&self) -> KeyEvent {
        let (key, physical) = match self.key {
            ShortcutKey::Position(physical) => (physical.us_char().map(Key::Char).or(Key::from_name(physical.name())), physical),
            ShortcutKey::Key(Key::Char(ch)) => (Some(Key::Char(ch)), Physical::of_us_char(ch).unwrap_or_default()),
            ShortcutKey::Key(key) => (Some(key), Physical::from_name(&key.name()).unwrap_or_default()),
        };
        let event = match key.unwrap_or(Key::Unidentified) {
            Key::Char(ch) => KeyEvent::typed(if self.mods.shift { capital(ch) } else { ch }),
            Key::Space => KeyEvent::typed(' '),
            key => KeyEvent::press(key),
        };
        event.with(self.mods).at(physical)
    }
}

impl From<Key> for Shortcut {
    fn from(key: Key) -> Self {
        Self::new(Mods::NONE, key)
    }
}

impl fmt::Display for Shortcut {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let Mods { ctrl, shift, alt, meta } = self.mods;
        for (held, name) in [(ctrl, "Ctrl+"), (shift, "Shift+"), (alt, "Alt+"), (meta, "Meta+")] {
            f.write_str(if held { name } else { "" })?;
        }
        match self.key {
            ShortcutKey::Position(physical) => write!(f, "[{}]", physical.name()),
            ShortcutKey::Key(Key::Char(ch)) => write!(f, "{}", capital(ch)),
            ShortcutKey::Key(key) => f.write_str(&key.name()),
        }
    }
}

impl FromStr for Shortcut {
    type Err = BadShortcut;

    fn from_str(text: &str) -> Result<Self, BadShortcut> {
        let bad = || BadShortcut(text.to_string());
        let mut rest = text.trim();
        let mut mods = Mods::NONE;
        // A plus that is the key itself has nothing after it.
        while let Some((word, after)) = rest.split_once('+').filter(|(word, after)| !word.is_empty() && !after.is_empty()) {
            let held = match word.trim().to_ascii_lowercase().as_str() {
                "ctrl" | "control" => Mods::CTRL,
                "shift" => Mods::SHIFT,
                "alt" => Mods::ALT,
                "meta" | "super" | "win" | "cmd" => Mods::META,
                _ => return Err(bad()),
            };
            mods = mods | held;
            rest = after.trim_start();
        }
        if let Some(name) = rest.strip_prefix('[').and_then(|rest| rest.strip_suffix(']')) {
            return Physical::from_name(name).map(|physical| Self::at(mods, physical)).ok_or_else(bad);
        }
        match Key::from_name(rest).ok_or_else(bad)? {
            Key::Control | Key::Shift | Key::Alt | Key::Meta => Err(bad()),
            key => Ok(Self::new(mods, key)),
        }
    }
}

/// Only where it is one letter for one: a sharp s stays.
fn small(ch: char) -> char {
    let mut all = ch.to_lowercase();
    all.next().filter(|_| all.next().is_none()).unwrap_or(ch)
}

fn capital(ch: char) -> char {
    let mut all = ch.to_uppercase();
    all.next().filter(|_| all.next().is_none()).unwrap_or(ch)
}
