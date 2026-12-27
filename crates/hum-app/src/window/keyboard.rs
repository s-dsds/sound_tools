//! Keys, from baseview's words into Hum's.

use super::layout::{accented, code_of, meaning, Held, Layout, Meaning};
use hum_screen::input::{Key, KeyEvent, Mods, Physical};
use keyboard_types::{Code, KeyState, KeyboardEvent, Modifiers, NamedKey};

/// Translates key events, one after the other: it has to know which keys are down.
#[derive(Default)]
pub struct Keyboard {
    layout: Option<Layout>,
    down: Vec<Code>,
    /// An accent that waits for its letter.
    dead: Option<char>,
}

impl Keyboard {
    /// Without a layout it makes do with what baseview says.
    pub fn new(layout: Option<Layout>) -> Self {
        Self { layout, ..Self::default() }
    }

    /// The user has chosen another layout.
    pub fn set_layout(&mut self, layout: Layout) {
        self.layout = Some(layout);
    }

    /// Whether it matters which group of the layout is chosen.
    pub fn has_groups(&self) -> bool {
        self.layout.as_ref().is_some_and(Layout::has_groups)
    }

    /// The keyboard went elsewhere: what is down comes up without a word to us.
    pub fn let_go(&mut self) {
        self.down.clear();
        self.dead = None;
    }

    /// `group`: which of the layouts is chosen, from 0.
    pub fn event(&mut self, event: &KeyboardEvent, group: usize) -> KeyEvent {
        let (code, down) = (event.code, event.state == KeyState::Down);
        // The server is told to send no releases in between while a key repeats: see `one_release`.
        let repeat = down && (event.repeat || (code != Code::Unidentified && self.down.contains(&code)));
        self.down.retain(|held| *held != code);
        let with = |flag| event.modifiers.contains(flag);
        let held = Held {
            shift: with(Modifiers::SHIFT),
            caps: with(Modifiers::CAPS_LOCK),
            num: with(Modifiers::NUM_LOCK),
            alt_gr: self.layout.as_ref().is_some_and(|layout| self.down.iter().any(|held| layout.is_alt_gr(*held))),
            group,
        };
        if down {
            self.down.push(code);
        }
        let mut mods = Mods { ctrl: with(Modifiers::CONTROL), shift: held.shift, alt: with(Modifiers::ALT), meta: with(Modifiers::META) };
        let made = self.layout.as_ref().and_then(|layout| meaning(layout.press(code, held))).or_else(|| said(&event.key));
        let command = mods.ctrl || mods.meta;
        let (key, text) = match made {
            Some(Meaning::Char(ch)) => self.character(ch, code, down, command),
            Some(Meaning::Dead(sign)) => {
                let twice = self.dead == Some(sign);
                if down && !command {
                    // Pressed again it types the sign itself.
                    self.dead = if twice { None } else { Some(sign) };
                }
                (Key::Char(sign), (down && twice).then(|| sign.to_string()))
            }
            Some(Meaning::Named(key)) => (key, None),
            None => (Key::Unidentified, None),
        };
        // The modifiers come as they were just before the event: a modifier's own is to be as it is after it.
        match key {
            Key::Control => mods.ctrl = down,
            Key::Shift => mods.shift = down,
            Key::Alt => mods.alt = down,
            Key::Meta => mods.meta = down,
            Key::Esc | Key::Enter | Key::Backspace => self.dead = None,
            _ => {}
        }
        KeyEvent { physical: Physical::from_name(&code.to_string()).unwrap_or_default(), key, text, mods, repeat, down }
    }

    fn character(&mut self, ch: char, code: Code, down: bool, command: bool) -> (Key, Option<String>) {
        if command {
            // Ctrl+S on a keyboard with other letters than Latin ones is the key with the S on it, too.
            let foreign = ch.is_alphabetic() && u32::from(ch) > 0x24f;
            let latin = self.layout.as_ref().filter(|_| foreign).and_then(|layout| layout.latin(code));
            return (Key::Char(latin.unwrap_or(ch)), None);
        }
        let key = if ch == ' ' || ch == '\u{a0}' { Key::Space } else { Key::Char(ch) };
        if !down {
            return (key, None);
        }
        let typed = match self.dead.take() {
            Some(sign) if key == Key::Space => sign,
            Some(sign) => accented(sign, ch).unwrap_or(ch),
            None if key == Key::Space => ' ',
            None => ch,
        };
        (key, Some(typed.to_string()))
    }
}

/// A key that another window of the program got, a plugin's own, for [`App::key`](crate::App::key): the number X11 has
/// for the key and the symbol that the layout gave for it.
pub fn key_event(code: u8, symbol: u32, mods: Mods, down: bool, repeat: bool) -> KeyEvent {
    let physical = code_of(code).and_then(|code| Physical::from_name(&code.to_string())).unwrap_or_default();
    let (key, typed) = match meaning(symbol) {
        Some(Meaning::Char(' ' | '\u{a0}')) => (Key::Space, Some(' ')),
        Some(Meaning::Char(ch)) => (Key::Char(ch), Some(ch)),
        Some(Meaning::Dead(sign)) => (Key::Char(sign), None),
        Some(Meaning::Named(key)) => (key, None),
        None => (Key::Unidentified, None),
    };
    let text = typed.filter(|_| down && !mods.ctrl && !mods.meta).map(String::from);
    KeyEvent { physical, key, text, mods, repeat, down }
}

/// What baseview makes of a key, for keys our table says nothing about.
fn said(key: &keyboard_types::Key) -> Option<Meaning> {
    let named = match key {
        keyboard_types::Key::Character(text) => {
            let mut chars = text.chars();
            return chars.next().filter(|ch| !ch.is_control() && chars.next().is_none()).map(Meaning::Char);
        }
        keyboard_types::Key::Named(named) => named,
    };
    let key = match named {
        NamedKey::Unidentified => return None,
        NamedKey::ContextMenu => Key::Menu,
        NamedKey::MediaPlayPause => Key::PlayPause,
        NamedKey::MediaStop => Key::Stop,
        NamedKey::MediaTrackNext => Key::NextTrack,
        NamedKey::MediaTrackPrevious => Key::PreviousTrack,
        NamedKey::AudioVolumeUp => Key::VolumeUp,
        NamedKey::AudioVolumeDown => Key::VolumeDown,
        NamedKey::AudioVolumeMute => Key::Mute,
        named => Key::from_name(&named.to_string())?,
    };
    Some(Meaning::Named(key))
}

#[cfg(test)]
mod tests {
    use super::super::layout::tests::french;
    use super::*;

    fn event(code: Code, key: keyboard_types::Key, modifiers: Modifiers, state: KeyState) -> KeyboardEvent {
        KeyboardEvent { code, key, modifiers, state, ..KeyboardEvent::default() }
    }

    /// As baseview reports it on a French keyboard: with Ctrl it names the letter a US keyboard has there.
    fn down(keyboard: &mut Keyboard, code: Code, modifiers: Modifiers) -> KeyEvent {
        let us = Physical::from_name(&code.to_string()).unwrap().us_char().unwrap_or('?');
        keyboard.event(&event(code, keyboard_types::Key::Character(us.to_string()), modifiers, KeyState::Down), 0)
    }

    fn up(keyboard: &mut Keyboard, code: Code) -> KeyEvent {
        let key = keyboard_types::Key::Character(String::new());
        keyboard.event(&event(code, key, Modifiers::empty(), KeyState::Up), 0)
    }

    fn tap(keyboard: &mut Keyboard, code: Code, modifiers: Modifiers) -> KeyEvent {
        let event = down(keyboard, code, modifiers);
        up(keyboard, code);
        event
    }

    #[test]
    fn a_french_z_undoes_and_a_french_w_does_not() {
        let mut keyboard = Keyboard::new(Some(french()));
        let undo = tap(&mut keyboard, Code::KeyW, Modifiers::CONTROL);
        assert_eq!((undo.key, undo.mods, undo.typed_text()), (Key::Char('z'), Mods::CTRL, None));
        let redo = tap(&mut keyboard, Code::KeyW, Modifiers::CONTROL | Modifiers::SHIFT);
        assert_eq!((redo.key, redo.mods), (Key::Char('Z'), Mods::CTRL | Mods::SHIFT));
        assert_eq!(tap(&mut keyboard, Code::KeyZ, Modifiers::CONTROL).key, Key::Char('w'));
        assert_eq!(tap(&mut keyboard, Code::KeyS, Modifiers::CONTROL).key, Key::Char('s'));
        assert_eq!(tap(&mut keyboard, Code::KeyA, Modifiers::CONTROL).key, Key::Char('q'));
    }

    #[test]
    fn notes_go_by_place_whatever_is_printed_there() {
        let mut keyboard = Keyboard::new(Some(french()));
        let first = tap(&mut keyboard, Code::KeyZ, Modifiers::empty());
        assert_eq!((first.physical, first.key), (Physical::KeyZ, Key::Char('w')));
        // The top row's black keys are digits; the key next to P has an accent that types nothing by itself.
        let sharp = tap(&mut keyboard, Code::Digit2, Modifiers::empty());
        assert_eq!((sharp.physical, sharp.key, sharp.digit()), (Physical::Digit2, Key::Char('é'), Some(2)));
        let accent = tap(&mut keyboard, Code::BracketLeft, Modifiers::empty());
        assert_eq!((accent.physical, accent.key, accent.text), (Physical::BracketLeft, Key::Char('^'), None));
    }

    #[test]
    fn text_is_what_the_layout_types_with_shift_alt_gr_and_accents() {
        let mut keyboard = Keyboard::new(Some(french()));
        let text = |event: KeyEvent| event.typed_text().map(str::to_owned).unwrap_or_default();
        assert_eq!(text(tap(&mut keyboard, Code::Digit2, Modifiers::SHIFT)), "2");
        tap(&mut keyboard, Code::BracketLeft, Modifiers::empty());
        assert_eq!(text(tap(&mut keyboard, Code::KeyE, Modifiers::empty())), "ê");
        assert_eq!(text(tap(&mut keyboard, Code::KeyE, Modifiers::empty())), "e", "the accent is used up");
        tap(&mut keyboard, Code::BracketLeft, Modifiers::SHIFT);
        assert_eq!(text(tap(&mut keyboard, Code::Space, Modifiers::empty())), "¨");
        tap(&mut keyboard, Code::BracketLeft, Modifiers::empty());
        assert_eq!(text(tap(&mut keyboard, Code::BracketLeft, Modifiers::empty())), "^");
        assert_eq!(text(tap(&mut keyboard, Code::KeyE, Modifiers::empty())), "e");
        // AltGr is no modifier for Hum: what it makes is typed like any other sign.
        let alt_gr = down(&mut keyboard, Code::AltRight, Modifiers::empty());
        assert_eq!((alt_gr.key, alt_gr.mods), (Key::AltGr, Mods::NONE));
        assert_eq!(text(tap(&mut keyboard, Code::Digit3, Modifiers::empty())), "#");
        up(&mut keyboard, Code::AltRight);
        assert_eq!(text(tap(&mut keyboard, Code::Digit3, Modifiers::empty())), "\"");
    }

    #[test]
    fn a_key_that_goes_down_again_without_coming_up_repeats() {
        let mut keyboard = Keyboard::new(Some(french()));
        let repeats = [(); 3].map(|()| down(&mut keyboard, Code::KeyQ, Modifiers::empty()).repeat);
        assert_eq!(repeats, [false, true, true]);
        let released = up(&mut keyboard, Code::KeyQ);
        assert_eq!((released.down, released.repeat, released.text), (false, false, None));
        assert!(!down(&mut keyboard, Code::KeyQ, Modifiers::empty()).repeat);
        keyboard.let_go();
        assert!(!down(&mut keyboard, Code::KeyQ, Modifiers::empty()).repeat, "it came up while we did not look");
    }

    #[test]
    fn modifiers_are_as_they_are_after_the_event() {
        let mut keyboard = Keyboard::new(Some(french()));
        let held = down(&mut keyboard, Code::ShiftLeft, Modifiers::empty());
        assert_eq!((held.key, held.mods), (Key::Shift, Mods::SHIFT));
        let shift = event(Code::ShiftLeft, keyboard_types::Key::Character(String::new()), Modifiers::SHIFT, KeyState::Up);
        assert_eq!(keyboard.event(&shift, 0).mods, Mods::NONE);
    }

    #[test]
    fn a_control_key_that_hangs_in_baseview_does_not_spoil_the_letters() {
        // After a trip to another window with Ctrl held, baseview gives control characters for letters.
        let mut keyboard = Keyboard::new(Some(french()));
        let spoiled = event(Code::KeyQ, keyboard_types::Key::Character("\u{1}".into()), Modifiers::empty(), KeyState::Down);
        assert_eq!(keyboard.event(&spoiled, 0).typed_text(), Some("a"));
        let mut without_table = Keyboard::new(None);
        assert_eq!(without_table.event(&spoiled, 0).key, Key::Unidentified);
    }

    #[test]
    fn without_a_table_baseviews_word_is_taken() {
        let mut keyboard = Keyboard::new(None);
        let mut named = |code, key| keyboard.event(&event(code, keyboard_types::Key::Named(key), Modifiers::empty(), KeyState::Down), 0).key;
        assert_eq!(named(Code::F5, NamedKey::F5), Key::F5);
        assert_eq!(named(Code::ArrowUp, NamedKey::ArrowUp), Key::Up);
        assert_eq!(named(Code::Escape, NamedKey::Escape), Key::Esc);
        assert_eq!(named(Code::MediaPlayPause, NamedKey::MediaPlayPause), Key::PlayPause);
        assert_eq!(named(Code::Unidentified, NamedKey::Unidentified), Key::Unidentified);
        assert_eq!(down(&mut keyboard, Code::KeyA, Modifiers::empty()).typed_text(), Some("a"));
    }

    #[test]
    fn a_key_from_a_plugins_window_is_what_it_would_be_in_ours() {
        // The key next to Tab on a French keyboard, Space with Ctrl, F5, and one that nobody knows.
        let note = key_event(24, 0x61, Mods::NONE, true, false);
        assert_eq!(note, KeyEvent { text: Some("a".into()), ..KeyEvent::press(Key::Char('a')).at(Physical::KeyQ) });
        let space = key_event(65, 0x20, Mods::CTRL, true, false);
        assert_eq!((space.key, space.physical, space.text), (Key::Space, Physical::Space, None));
        let play = key_event(71, 0xffc2, Mods::NONE, false, false);
        assert_eq!((play.key, play.physical, play.down), (Key::F5, Physical::F5, false));
        let unknown = key_event(250, 0, Mods::NONE, true, true);
        assert_eq!((unknown.key, unknown.physical, unknown.text), (Key::Unidentified, Physical::Unknown, None));
    }

    #[test]
    fn commands_find_the_latin_letter_of_a_key_with_another_script() {
        let mut symbols = vec![0; 248 * 4];
        symbols[(39 - 8) * 4..][..4].copy_from_slice(&[0x73, 0x53, 0x0100_044b, 0x0100_042b]);
        let mut keyboard = Keyboard::new(Some(Layout::new(8, 4, symbols)));
        let key = |character: &str, modifiers| event(Code::KeyS, keyboard_types::Key::Character(character.into()), modifiers, KeyState::Down);
        assert_eq!(keyboard.event(&key("s", Modifiers::CONTROL), 1).key, Key::Char('s'));
        assert_eq!(keyboard.event(&key("s", Modifiers::empty()), 1).key, Key::Char('ы'));
    }
}
