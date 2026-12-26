//! What the user did since the previous frame.

use crate::geom::Pos;
use crate::keyboard::Shortcut;
use std::path::PathBuf;

/// Keys the toolkit understands. Printable text arrives in [`Input::text`] instead.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Enter,
    Escape,
    Backspace,
    Delete,
    Left,
    Right,
    Up,
    Down,
    Tab,
    Space,
    Home,
    End,
    /// A letter or digit key (lower case), for shortcuts.
    Char(char),
}

/// Some of the keys that have a name, and some letters with Ctrl. A [`Key::Char`] alone is never among
/// them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct KeySet {
    named: u16,
    /// Two for each letter of the alphabet: without Shift and with it.
    shortcuts: u64,
}

impl KeySet {
    const NAMED: [Key; 12] = [
        Key::Enter, Key::Escape, Key::Backspace, Key::Delete, Key::Left, Key::Right, Key::Up, Key::Down, Key::Tab, Key::Space,
        Key::Home, Key::End,
    ];

    pub fn add(&mut self, key: Key) {
        if let Some(place) = Self::NAMED.iter().position(|named| *named == key) {
            self.named |= 1 << place;
        }
    }

    pub fn add_shortcut(&mut self, shortcut: Shortcut) {
        if let Some(place) = ('a'..='z').position(|letter| letter == shortcut.letter) {
            self.shortcuts |= 1 << (2 * place + usize::from(shortcut.shift));
        }
    }

    #[cfg(target_os = "linux")]
    pub fn without(self, others: Self) -> Self {
        Self { named: self.named & !others.named, shortcuts: self.shortcuts & !others.shortcuts }
    }

    #[cfg(target_os = "linux")]
    pub fn iter(self) -> impl Iterator<Item = Key> {
        Self::NAMED.into_iter().enumerate().filter(move |(place, _)| self.named & (1 << place) != 0).map(|(_, key)| key)
    }

    #[cfg(target_os = "linux")]
    pub fn shortcuts(self) -> impl Iterator<Item = Shortcut> {
        let all = ('a'..='z').flat_map(|letter| [false, true].map(|shift| Shortcut { letter, shift }));
        all.enumerate().filter(move |(place, _)| self.shortcuts & (1 << place) != 0).map(|(_, shortcut)| shortcut)
    }
}

#[derive(Clone, Debug, Default)]
pub struct Input {
    /// Pointer position in logical pixels.
    pub mouse: Pos,
    /// Pointer movement since the previous frame.
    pub mouse_delta: Pos,
    /// The pointer is over the window.
    pub mouse_in: bool,
    /// Left button is held.
    pub down: bool,
    /// Left button went down / up since the previous frame.
    pub pressed: bool,
    pub released: bool,
    /// The button was taken out of the hand in this frame ([`Waker::let_go`](crate::Waker::let_go)):
    /// what it held ends where it is, and nothing is dropped or clicked.
    pub let_go: bool,
    /// The press was the second of a double click.
    pub double: bool,
    pub right_pressed: bool,
    /// Middle button is held (for panning views).
    pub middle_down: bool,
    /// Scroll since the previous frame, in lines. Positive `y` scrolls up / zooms in.
    pub wheel: Pos,
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
    /// Keys pressed since the previous frame (including auto-repeat).
    pub keys: Vec<Key>,
    /// Text typed since the previous frame.
    pub text: String,
    /// Where files are being dragged over the window right now, in logical pixels. `None` when
    /// no file drag is over the window.
    pub drag: Option<Pos>,
    /// Files released on the window since the previous frame.
    pub dropped: Vec<PathBuf>,
    /// Where the files in [`Input::dropped`] were released, in logical pixels.
    pub drop_pos: Pos,
    /// Seconds since the previous frame.
    pub dt: f32,
    /// Seconds since the window opened.
    pub time: f64,
}

impl Input {
    pub fn key(&self, key: Key) -> bool {
        self.keys.contains(&key)
    }

    /// The buttons held are up, without having been released.
    pub(crate) fn let_go(&mut self) {
        self.let_go = std::mem::take(&mut self.down);
        self.middle_down = false;
        if self.let_go {
            self.pressed = false;
            self.released = false;
            self.double = false;
        }
    }

    /// Clears everything that describes a single frame, keeping held state.
    pub(crate) fn end_frame(&mut self) {
        self.mouse_delta = Pos::default();
        self.pressed = false;
        self.released = false;
        self.let_go = false;
        self.double = false;
        self.right_pressed = false;
        self.wheel = Pos::default();
        self.keys.clear();
        self.text.clear();
        self.dropped.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[cfg(target_os = "linux")]
    fn a_set_of_keys_gives_back_what_was_put_in() {
        let mut keys = KeySet::default();
        for key in [Key::Delete, Key::Left, Key::Char('x')] {
            keys.add(key);
        }
        let (copy, redo) = (Shortcut { letter: 'c', shift: false }, Shortcut { letter: 'z', shift: true });
        for shortcut in [redo, copy, Shortcut { letter: '1', shift: false }] {
            keys.add_shortcut(shortcut);
        }
        assert_eq!((keys.iter().collect::<Vec<_>>(), keys.shortcuts().collect::<Vec<_>>()), (vec![Key::Delete, Key::Left], vec![copy, redo]));
        let mut some = KeySet::default();
        some.add(Key::Left);
        some.add_shortcut(redo);
        let rest = keys.without(some);
        assert_eq!((rest.iter().collect::<Vec<_>>(), rest.shortcuts().collect::<Vec<_>>()), (vec![Key::Delete], vec![copy]));
    }
}
