//! What a user does, free of any windowing crate. Whoever opens the window translates into these.

mod key;
mod physical;
mod shortcut;

pub use key::Key;
pub use physical::Physical;
pub use shortcut::{BadShortcut, Shortcut, ShortcutKey};

/// The modifier keys that are held.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Mods {
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
    /// The Windows or Command key.
    pub meta: bool,
}

impl Mods {
    pub const NONE: Mods = Mods { ctrl: false, shift: false, alt: false, meta: false };
    pub const CTRL: Mods = Mods { ctrl: true, ..Self::NONE };
    pub const SHIFT: Mods = Mods { shift: true, ..Self::NONE };
    pub const ALT: Mods = Mods { alt: true, ..Self::NONE };
    pub const META: Mods = Mods { meta: true, ..Self::NONE };

    pub fn is_none(self) -> bool {
        self == Self::NONE
    }
}

impl std::ops::BitOr for Mods {
    type Output = Mods;

    fn bitor(self, other: Mods) -> Mods {
        Mods {
            ctrl: self.ctrl || other.ctrl,
            shift: self.shift || other.shift,
            alt: self.alt || other.alt,
            meta: self.meta || other.meta,
        }
    }
}

/// A key went down, was repeated, or came up.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeyEvent {
    /// Which key it is by its place on the keyboard. Notes are entered by this.
    pub physical: Physical,
    /// What the layout makes of it, with shift applied and without control: `Char('s')` for Ctrl+S.
    /// Commands go by this.
    pub key: Key,
    /// What it types, if anything. Text fields go by [`KeyEvent::typed_text`].
    pub text: Option<String>,
    pub mods: Mods,
    /// It is held down and the system repeats it.
    pub repeat: bool,
    /// False when it is let go.
    pub down: bool,
}

impl KeyEvent {
    /// A key that types nothing goes down. The place is not known.
    pub fn press(key: Key) -> Self {
        Self { physical: Physical::Unknown, key, text: None, mods: Mods::NONE, repeat: false, down: true }
    }

    /// A key that types a character goes down.
    pub fn typed(ch: char) -> Self {
        Self { text: Some(ch.to_string()), ..Self::press(if ch == ' ' { Key::Space } else { Key::Char(ch) }) }
    }

    pub fn with(self, mods: Mods) -> Self {
        Self { mods, ..self }
    }

    pub fn at(self, physical: Physical) -> Self {
        Self { physical, ..self }
    }

    /// The text to put in a field: none when a key is let go, for commands and for control characters.
    pub fn typed_text(&self) -> Option<&str> {
        // Control and alt together are how some systems report AltGr, which does type.
        let command = self.mods.ctrl != self.mods.alt || self.mods.meta;
        let text = self.text.as_deref().filter(|text| !text.is_empty() && !text.contains(char::is_control));
        text.filter(|_| self.down && !command)
    }

    /// The digit a key stands for. Where the top row types signs without shift, as in France, it
    /// goes by the place of the key.
    pub fn digit(&self) -> Option<u32> {
        match self.key {
            Key::Char(ch) if ch.is_ascii_digit() => ch.to_digit(10),
            Key::Char(_) => self.physical.digit(),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MouseButton {
    Left,
    Middle,
    Right,
    Back,
    Forward,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum MouseKind {
    Down(MouseButton),
    Up(MouseButton),
    Move,
    /// In lines: `y` above zero turns the wheel away from the hand, `x` above zero to the right. Lists
    /// move by whole rows: a touch pad's small parts are best added up before they are sent.
    Wheel { x: f32, y: f32 },
    /// The pointer left the window. The position is the last one.
    Leave,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MouseEvent {
    /// In pixels of the screen, not of the window: a window that shows it larger divides first. While
    /// a button is held it may lie outside.
    pub x: i32,
    pub y: i32,
    pub kind: MouseKind,
    pub mods: Mods,
    /// 1 for a click, 2 for a double click, 3 for a triple one. 0 for what is no button.
    pub clicks: u8,
}

impl MouseEvent {
    fn new(x: i32, y: i32, kind: MouseKind, clicks: u8) -> Self {
        Self { x, y, kind, mods: Mods::NONE, clicks }
    }

    /// The left button goes down.
    pub fn down(x: i32, y: i32) -> Self {
        Self::new(x, y, MouseKind::Down(MouseButton::Left), 1)
    }

    /// The left button comes up.
    pub fn up(x: i32, y: i32) -> Self {
        Self::new(x, y, MouseKind::Up(MouseButton::Left), 1)
    }

    pub fn moved(x: i32, y: i32) -> Self {
        Self::new(x, y, MouseKind::Move, 0)
    }

    pub fn wheel(x: i32, y: i32, lines: f32) -> Self {
        Self::new(x, y, MouseKind::Wheel { x: 0.0, y: lines }, 0)
    }

    pub fn with(self, mods: Mods) -> Self {
        Self { mods, ..self }
    }

    pub fn clicked(self, clicks: u8) -> Self {
        Self { clicks, ..self }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    Key(KeyEvent),
    Mouse(MouseEvent),
}
