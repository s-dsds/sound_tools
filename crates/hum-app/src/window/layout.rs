//! What is printed on the keys, as X11 tells it, and what they make of it with the modifiers that are held.
//!
//! baseview has an idea of this too, but it follows only the keys its own window sees. A Ctrl that came up in
//! another window stays down for it, and from then on every letter is a control character. The modifiers that come
//! with each event are the server's and always right, so we go by them and by the server's table of the layout.

use hum_screen::input::Key;
use keyboard_types::Code;

/// The table of the layout, as the server gives it: for each key so many symbols.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Layout {
    first: u8,
    per_key: usize,
    symbols: Vec<u32>,
}

/// What else is held or switched on while a key goes down.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Held {
    pub shift: bool,
    pub caps: bool,
    pub num: bool,
    pub alt_gr: bool,
    /// Which of several layouts is chosen, from 0.
    pub group: usize,
}

/// What a symbol stands for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Meaning {
    Char(char),
    /// An accent that waits for its letter.
    Dead(char),
    Named(Key),
}

const ALT_GR: u32 = 0xfe03;

impl Layout {
    pub fn new(first: u8, per_key: usize, symbols: Vec<u32>) -> Self {
        Self { first, per_key, symbols }
    }

    /// More than one layout is loaded, and the user switches between them.
    pub fn has_groups(&self) -> bool {
        self.per_key >= 4 && self.symbols.chunks(self.per_key).any(|key| key[2] != 0 && (key[2] != key[0] || key[3] != key[1]))
    }

    /// Levels are: alone, with Shift, with AltGr, with both. The server puts the first two of each group first.
    fn symbol(&self, key: u8, group: usize, level: usize) -> u32 {
        let at = if level < 2 { group * 2 + level } else { 2 + group * 2 + level };
        let key = usize::from(key.wrapping_sub(self.first));
        if at < self.per_key { self.symbols.get(key * self.per_key + at).copied().unwrap_or(0) } else { 0 }
    }

    /// The symbol a key gives, 0 for none.
    pub fn press(&self, code: Code, held: Held) -> u32 {
        let Some(key) = keycode(code) else { return 0 };
        let group = if held.group < 2 && (0..4).any(|level| self.symbol(key, held.group, level) != 0) { held.group } else { 0 };
        let at = |level| self.symbol(key, group, level);
        // The numeric pad: a digit with Num Lock or with Shift, but not with both.
        if (0xff80..=0xffbd).contains(&at(1)) {
            return if held.num != held.shift { at(1) } else { at(0) };
        }
        let mut level = usize::from(held.shift) + if held.alt_gr && (at(2) != 0 || at(3) != 0) { 2 } else { 0 };
        if held.caps && is_pair(at(level & !1), at(level | 1)) {
            level ^= 1;
        }
        // A key that has nothing more there gives what it gives without.
        [level, level & !1, level & 1, 0].into_iter().map(at).find(|symbol| *symbol != 0).unwrap_or(0)
    }

    pub fn is_alt_gr(&self, code: Code) -> bool {
        keycode(code).is_some_and(|key| self.symbol(key, 0, 0) == ALT_GR)
    }

    /// The Latin letter on a key whose layout is of another script, for commands: from the other layout, if it has one.
    pub fn latin(&self, code: Code) -> Option<char> {
        let key = keycode(code)?;
        [0, 1].into_iter().filter_map(|group| char::from_u32(self.symbol(key, group, 0))).find(char::is_ascii_lowercase)
    }
}

/// A small letter and its capital.
fn is_pair(small: u32, large: u32) -> bool {
    match (char_of(small), char_of(large)) {
        (Some(small), Some(large)) => small != large && small.to_uppercase().eq([large]),
        _ => false,
    }
}

fn char_of(symbol: u32) -> Option<char> {
    match symbol {
        0x20..=0x7e | 0xa0..=0xff => char::from_u32(symbol),
        // The Euro sign has its own number, which happens to be its place in Unicode; so do most newer ones.
        0x20ac => Some('€'),
        0x0100_0100..=0x0110_ffff => char::from_u32(symbol - 0x0100_0000),
        0x13bc => Some('Œ'),
        0x13bd => Some('œ'),
        0x13be => Some('Ÿ'),
        // The numeric pad.
        0xffaa..=0xffb9 => char::from_u32(symbol - 0xff80),
        0xffbd => Some('='),
        _ => None,
    }
}

/// None for symbols we do not know.
pub fn meaning(symbol: u32) -> Option<Meaning> {
    const DEAD: [(u32, char); 8] = [
        (0xfe50, '`'), (0xfe51, '´'), (0xfe52, '^'), (0xfe53, '~'), (0xfe54, '¯'), (0xfe57, '¨'), (0xfe58, '°'), (0xfe5b, '¸'),
    ];
    const NAMED: [(u32, Key); 43] = [
        (0xff08, Key::Backspace), (0xff09, Key::Tab), (0xfe20, Key::Tab), (0xff0d, Key::Enter), (0xff8d, Key::Enter),
        (0xff1b, Key::Esc), (0xffff, Key::Delete), (0xff63, Key::Insert), (0xff50, Key::Home), (0xff51, Key::Left),
        (0xff52, Key::Up), (0xff53, Key::Right), (0xff54, Key::Down), (0xff55, Key::PageUp), (0xff56, Key::PageDown),
        (0xff57, Key::End), (0xff95, Key::Home), (0xff96, Key::Left), (0xff97, Key::Up), (0xff98, Key::Right),
        (0xff99, Key::Down), (0xff9a, Key::PageUp), (0xff9b, Key::PageDown), (0xff9c, Key::End), (0xff9e, Key::Insert),
        (0xff9f, Key::Delete), (0xffe1, Key::Shift), (0xffe2, Key::Shift), (0xffe3, Key::Control), (0xffe4, Key::Control),
        (0xffe9, Key::Alt), (0xffea, Key::Alt), (0xffe7, Key::Meta), (0xffe8, Key::Meta), (0xffeb, Key::Meta),
        (0xffec, Key::Meta), (ALT_GR, Key::AltGr), (0xffe5, Key::CapsLock), (0xff7f, Key::NumLock), (0xff14, Key::ScrollLock),
        (0xff61, Key::PrintScreen), (0xff13, Key::Pause), (0xff67, Key::Menu),
    ];
    if let Some(ch) = char_of(symbol) {
        return Some(Meaning::Char(ch));
    }
    if let Some((_, sign)) = DEAD.iter().find(|(dead, _)| *dead == symbol) {
        return Some(Meaning::Dead(*sign));
    }
    // F1 to F24 follow each other.
    let function = symbol.checked_sub(0xffbe).filter(|nth| *nth < 24).and_then(|nth| Key::from_name(&format!("F{}", nth + 1)));
    function.or_else(|| NAMED.iter().find(|(named, _)| *named == symbol).map(|(_, key)| *key)).map(Meaning::Named)
}

/// A letter with the accent that was typed before it.
pub fn accented(sign: char, letter: char) -> Option<char> {
    const ACCENTED: [(char, &str, &str); 6] = [
        ('^', "aeiouAEIOU", "âêîôûÂÊÎÔÛ"),
        ('¨', "aeiouyAEIOU", "äëïöüÿÄËÏÖÜ"),
        ('`', "aeiouAEIOU", "àèìòùÀÈÌÒÙ"),
        ('´', "aeiouyAEIOUY", "áéíóúýÁÉÍÓÚÝ"),
        ('~', "anoANO", "ãñõÃÑÕ"),
        ('¸', "cC", "çÇ"),
    ];
    let (_, plain, with) = ACCENTED.iter().find(|(there, ..)| *there == sign)?;
    plain.chars().position(|there| there == letter).and_then(|at| with.chars().nth(at))
}

/// The numbers X11 has for the keys, by the names baseview gives them by their places: runs of them, with the first one's.
const KEYS: [(u8, &[Code]); 6] = {
    use Code::*;
    [
        (9, &[
            Escape, Digit1, Digit2, Digit3, Digit4, Digit5, Digit6, Digit7, Digit8, Digit9, Digit0, Minus, Equal, Backspace,
            Tab, KeyQ, KeyW, KeyE, KeyR, KeyT, KeyY, KeyU, KeyI, KeyO, KeyP, BracketLeft, BracketRight, Enter,
            ControlLeft, KeyA, KeyS, KeyD, KeyF, KeyG, KeyH, KeyJ, KeyK, KeyL, Semicolon, Quote, Backquote,
            ShiftLeft, Backslash, KeyZ, KeyX, KeyC, KeyV, KeyB, KeyN, KeyM, Comma, Period, Slash, ShiftRight,
            NumpadMultiply, AltLeft, Space, CapsLock, F1, F2, F3, F4, F5, F6, F7, F8, F9, F10, NumLock, ScrollLock,
            Numpad7, Numpad8, Numpad9, NumpadSubtract, Numpad4, Numpad5, Numpad6, NumpadAdd, Numpad1, Numpad2, Numpad3,
            Numpad0, NumpadDecimal,
        ]),
        (94, &[IntlBackslash, F11, F12, IntlRo]),
        (104, &[NumpadEnter, ControlRight, NumpadDivide, PrintScreen, AltRight]),
        (110, &[Home, ArrowUp, PageUp, ArrowLeft, ArrowRight, End, ArrowDown, PageDown, Insert, Delete]),
        (127, &[Pause]),
        (133, &[MetaLeft, MetaRight, ContextMenu]),
    ]
};

fn keycode(code: Code) -> Option<u8> {
    KEYS.iter().find_map(|(first, run)| run.iter().position(|there| *there == code).map(|at| first + at as u8))
}

/// The other way round.
pub fn code_of(keycode: u8) -> Option<Code> {
    KEYS.iter().find_map(|(first, run)| run.get(usize::from(keycode.checked_sub(*first)?)).copied())
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// A French keyboard as the server lists it, as far as the tests need it: number of the key, then its symbols
    /// alone, with Shift, the same again for a second layout it does not have, with AltGr, and with both.
    pub fn french() -> Layout {
        let keys: [(u8, [u32; 6]); 25] = [
            (10, [0x26, 0x31, 0x26, 0x31, 0xb9, 0xa1]),
            (11, [0xe9, 0x32, 0xe9, 0x32, 0x7e, 0xc9]),
            (12, [0x22, 0x33, 0x22, 0x33, 0x23, 0]),
            (24, [0x61, 0x41, 0x61, 0x41, 0xe6, 0xc6]),
            (25, [0x7a, 0x5a, 0x7a, 0x5a, 0xe2, 0xc2]),
            (26, [0x65, 0x45, 0x65, 0x45, 0x20ac, 0xa2]),
            (34, [0xfe52, 0xfe57, 0xfe52, 0xfe57, 0xfe5b, 0]),
            (37, [0xffe3, 0, 0xffe3, 0, 0, 0]),
            (38, [0x71, 0x51, 0x71, 0x51, 0, 0]),
            (39, [0x73, 0x53, 0x73, 0x53, 0, 0]),
            (47, [0x6d, 0x4d, 0x6d, 0x4d, 0xb5, 0xba]),
            (50, [0xffe1, 0, 0xffe1, 0, 0, 0]),
            (52, [0x77, 0x57, 0x77, 0x57, 0, 0]),
            (58, [0x2c, 0x3f, 0x2c, 0x3f, 0, 0]),
            (65, [0x20, 0xa0, 0x20, 0xa0, 0, 0]),
            (66, [0xffe5, 0, 0xffe5, 0, 0, 0]),
            (67, [0xffbe, 0, 0xffbe, 0, 0, 0]),
            (79, [0xff95, 0xffb7, 0xff95, 0xffb7, 0, 0]),
            (91, [0xff9f, 0xffae, 0xff9f, 0xffae, 0, 0]),
            (94, [0x3c, 0x3e, 0x3c, 0x3e, 0x7c, 0]),
            (96, [0xffc9, 0, 0xffc9, 0, 0, 0]),
            (108, [0xfe03, 0, 0xfe03, 0, 0, 0]),
            (23, [0xff09, 0xfe20, 0xff09, 0xfe20, 0, 0]),
            (104, [0xff8d, 0, 0xff8d, 0, 0, 0]),
            (113, [0xff51, 0, 0xff51, 0, 0, 0]),
        ];
        let mut symbols = vec![0; 248 * 6];
        for (key, printed) in keys {
            symbols[(usize::from(key) - 8) * 6..][..6].copy_from_slice(&printed);
        }
        Layout::new(8, 6, symbols)
    }

    const NOTHING: Held = Held { shift: false, caps: false, num: false, alt_gr: false, group: 0 };

    fn typed(layout: &Layout, code: Code, held: Held) -> Option<char> {
        match meaning(layout.press(code, held)) {
            Some(Meaning::Char(ch)) => Some(ch),
            _ => None,
        }
    }

    #[test]
    fn digits_come_with_shift_in_france_and_signs_with_alt_gr() {
        let (layout, shift, alt_gr) = (french(), Held { shift: true, ..NOTHING }, Held { alt_gr: true, ..NOTHING });
        let of = |held| [Code::Digit1, Code::Digit2, Code::Digit3, Code::IntlBackslash].map(|code| typed(&layout, code, held));
        assert_eq!(of(NOTHING), [Some('&'), Some('é'), Some('"'), Some('<')]);
        assert_eq!(of(shift), [Some('1'), Some('2'), Some('3'), Some('>')]);
        assert_eq!(of(alt_gr), [Some('¹'), Some('~'), Some('#'), Some('|')]);
        assert_eq!(typed(&layout, Code::KeyE, alt_gr), Some('€'));
    }

    #[test]
    fn letters_are_where_they_are_printed() {
        let layout = french();
        let of = |held| [Code::KeyQ, Code::KeyW, Code::KeyA, Code::KeyZ, Code::Semicolon, Code::KeyM].map(|code| typed(&layout, code, held));
        assert_eq!(of(NOTHING), ['a', 'z', 'q', 'w', 'm', ','].map(Some));
        assert_eq!(of(Held { shift: true, ..NOTHING }), ['A', 'Z', 'Q', 'W', 'M', '?'].map(Some));
    }

    #[test]
    fn caps_lock_makes_capitals_and_with_shift_small_letters_but_no_digits() {
        let (layout, caps) = (french(), Held { caps: true, ..NOTHING });
        assert_eq!(typed(&layout, Code::KeyQ, caps), Some('A'));
        assert_eq!(typed(&layout, Code::KeyQ, Held { shift: true, ..caps }), Some('a'));
        assert_eq!(typed(&layout, Code::Digit1, caps), Some('&'));
    }

    #[test]
    fn the_numeric_pad_goes_by_num_lock_and_shift_turns_it_round() {
        let (layout, num) = (french(), Held { num: true, ..NOTHING });
        assert_eq!(meaning(layout.press(Code::Numpad7, num)), Some(Meaning::Char('7')));
        assert_eq!(meaning(layout.press(Code::Numpad7, NOTHING)), Some(Meaning::Named(Key::Home)));
        assert_eq!(meaning(layout.press(Code::Numpad7, Held { shift: true, ..num })), Some(Meaning::Named(Key::Home)));
        assert_eq!(meaning(layout.press(Code::NumpadDecimal, num)), Some(Meaning::Char('.')));
    }

    #[test]
    fn keys_without_a_second_symbol_do_the_same_with_shift_and_alt_gr() {
        let (layout, both) = (french(), Held { shift: true, alt_gr: true, ..NOTHING });
        assert_eq!(meaning(layout.press(Code::F1, both)), Some(Meaning::Named(Key::F1)));
        assert_eq!(meaning(layout.press(Code::ArrowLeft, both)), Some(Meaning::Named(Key::Left)));
        assert_eq!(meaning(layout.press(Code::F12, NOTHING)), Some(Meaning::Named(Key::F12)));
        assert_eq!(meaning(layout.press(Code::KeyZ, both)), Some(Meaning::Char('W')));
        assert_eq!(meaning(layout.press(Code::Tab, both)), Some(Meaning::Named(Key::Tab)));
    }

    #[test]
    fn of_two_layouts_the_chosen_one_counts() {
        // A US keyboard with a Russian layout beside it, on the first letter key; then one that has nothing there.
        let mut symbols = vec![0; 248 * 4];
        symbols[(24 - 8) * 4..][..4].copy_from_slice(&[0x71, 0x51, 0x0100_0439, 0x0100_0419]);
        symbols[(9 - 8) * 4] = 0xff1b;
        let layout = Layout::new(8, 4, symbols);
        assert!(layout.has_groups() && !french().has_groups());
        let second = Held { group: 1, ..NOTHING };
        assert_eq!(typed(&layout, Code::KeyQ, NOTHING), Some('q'));
        assert_eq!(typed(&layout, Code::KeyQ, second), Some('й'));
        assert_eq!(layout.latin(Code::KeyQ), Some('q'));
        assert_eq!(meaning(layout.press(Code::Escape, second)), Some(Meaning::Named(Key::Esc)));
    }

    #[test]
    fn keys_have_the_numbers_baseview_reads_them_from() {
        let codes = [
            Code::Escape, Code::Tab, Code::KeyZ, Code::ShiftRight, Code::F10, Code::NumpadDecimal, Code::F12, Code::AltRight,
            Code::Delete, Code::ContextMenu,
        ];
        assert_eq!(codes.map(keycode), [9, 23, 52, 62, 76, 91, 96, 108, 119, 135].map(Some));
        assert_eq!(keycode(Code::BrowserHome), None);
        assert_eq!([9, 52, 96, 108, 135].map(code_of), [Code::Escape, Code::KeyZ, Code::F12, Code::AltRight, Code::ContextMenu].map(Some));
        assert_eq!([0, 8, 93, 120, 255].map(code_of), [None; 5]);
    }

    #[test]
    fn an_empty_table_gives_nothing() {
        assert_eq!(Layout::default().press(Code::KeyA, NOTHING), 0);
        assert!(!Layout::default().has_groups());
        assert_eq!(Layout::new(200, 1, vec![1, 2]).press(Code::KeyA, Held { group: 7, ..NOTHING }), 0);
    }

    #[test]
    fn accents_join_their_letters() {
        assert_eq!((accented('^', 'e'), accented('¨', 'I'), accented('^', 't')), (Some('ê'), Some('Ï'), None));
        for sign in ['^', '¨', '`', '´', '~', '¸'] {
            assert!(('A'..='z').filter_map(|letter| accented(sign, letter)).all(|ch| !ch.is_ascii()), "{sign}");
        }
    }
}
