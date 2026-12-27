//! Keys, their names, and shortcuts.

use hum_screen::input::{Key, KeyEvent, Mods, Physical, Shortcut};
use std::collections::HashSet;

#[test]
fn every_key_position_has_a_name_that_leads_back_to_it() {
    let names: HashSet<&str> = Physical::ALL.iter().map(|key| key.name()).collect();
    assert_eq!(names.len(), Physical::ALL.len());
    for key in Physical::ALL {
        assert_eq!(Physical::from_name(key.name()), Some(*key));
        assert_eq!(Physical::from_name(&key.name().to_lowercase()), Some(*key), "in any case");
    }
    for name in ["KeyQ", "Digit0", "IntlBackslash", "Numpad7", "NumpadEnter", "F12", "F24", "ArrowUp", "ShiftRight"] {
        assert!(names.contains(name), "{name}");
    }
    assert_eq!(Physical::from_name("Nonsense"), None);
}

#[test]
fn every_named_key_has_a_name_that_leads_back_to_it() {
    for key in Key::NAMED {
        assert_eq!(Key::from_name(&key.name()), Some(*key));
        assert!(key.name().chars().count() > 1, "one sign would be taken for a character");
    }
    assert_eq!(Key::from_name("é"), Some(Key::Char('é')));
    assert_eq!((Key::from_name("Escape"), Key::from_name("PgUp")), (Some(Key::Esc), Some(Key::PageUp)));
    assert_eq!((Key::from_name(""), Key::from_name("ab")), (None, None));
}

#[test]
fn shortcuts_are_read_and_written_the_same() {
    for text in [
        "Ctrl+Shift+S", "F5", "Ctrl+Alt+Delete", "Space", "Shift+Tab", "Ctrl++", "+", "Ctrl+-", "Alt+É", "Meta+Q", "Ctrl+[",
        "[KeyQ]", "Shift+[IntlBackslash]", "Ctrl+[NumpadAdd]", "Ctrl+Shift+Alt+Meta+F24", "PageDown", "1",
    ]
    {
        let shortcut: Shortcut = text.parse().unwrap_or_else(|e| panic!("{text}: {e}"));
        assert_eq!(shortcut.to_string(), text);
        assert_eq!(shortcut.to_string().parse(), Ok(shortcut));
    }
    for (text, same) in [("ctrl + shift + s", "Ctrl+Shift+S"), ("SHIFT+CONTROL+pgup", "Ctrl+Shift+PageUp"), ("Cmd+x", "Meta+X"),
        ("[keya]", "[KeyA]"), ("return", "Enter")]
    {
        assert_eq!(text.parse::<Shortcut>().unwrap().to_string(), same);
    }
    for text in ["", "Ctrl", "Ctrl+", "Ctrl+Foo", "S+Ctrl", "[KeyNo]", "Ctrl+Ctrl+", "a b"] {
        assert!(text.parse::<Shortcut>().is_err(), "{text:?}");
    }
}

fn hit(shortcut: &str, event: &KeyEvent) -> bool {
    shortcut.parse::<Shortcut>().unwrap().matches(event)
}

#[test]
fn a_shortcut_matches_its_keys_and_no_others() {
    let s = KeyEvent::press(Key::Char('s')).with(Mods::CTRL);
    assert!(hit("Ctrl+S", &s));
    assert!(!hit("Ctrl+Shift+S", &s) && !hit("S", &s) && !hit("Ctrl+D", &s) && !hit("Ctrl+Alt+S", &s));
    let shifted = KeyEvent::press(Key::Char('S')).with(Mods::CTRL | Mods::SHIFT);
    assert!(hit("Ctrl+Shift+S", &shifted) && !hit("Ctrl+S", &shifted));
    assert!(!hit("Ctrl+S", &KeyEvent { down: false, ..s }), "letting go is no command");
    assert!(hit("F5", &KeyEvent::press(Key::F5)));
}

#[test]
fn shortcuts_work_on_a_french_keyboard() {
    // The key left of the top row's 2: "&", and "1" with shift.
    let one = KeyEvent::press(Key::Char('&')).at(Physical::Digit1).with(Mods::CTRL);
    assert!(hit("Ctrl+1", &one));
    let shifted = KeyEvent::press(Key::Char('1')).at(Physical::Digit1).with(Mods::CTRL | Mods::SHIFT);
    assert!(hit("Ctrl+Shift+1", &shifted) && !hit("Ctrl+1", &shifted));
    assert_eq!((one.digit(), shifted.digit()), (Some(1), Some(1)));
    let home = KeyEvent::press(Key::Home).at(Physical::Numpad7);
    assert_eq!(home.digit(), None, "the numeric pad without Num Lock");
    // "?" and "/" need shift on some layouts and not on others.
    assert!(hit("?", &KeyEvent::press(Key::Char('?')).with(Mods::SHIFT)));
    assert!(hit("Ctrl+/", &KeyEvent::press(Key::Char('/')).with(Mods::CTRL | Mods::SHIFT)));
    // A position is the same key whatever is printed on it.
    let a = KeyEvent::press(Key::Char('a')).at(Physical::KeyQ);
    assert!(hit("[KeyQ]", &a) && hit("A", &a) && !hit("Q", &a) && !hit("[KeyA]", &a));
}

#[test]
fn an_event_made_from_a_shortcut_matches_it() {
    for text in ["Ctrl+Shift+S", "F5", "a", "[KeyQ]", "Ctrl+1", "Shift+Tab", "Space", "Ctrl+[Numpad4]"] {
        let shortcut: Shortcut = text.parse().unwrap();
        assert!(shortcut.matches(&shortcut.event()), "{text}");
    }
    let a = "Shift+A".parse::<Shortcut>().unwrap().event();
    assert_eq!((a.typed_text(), a.physical), (Some("A"), Physical::KeyA));
    let q = "[KeyQ]".parse::<Shortcut>().unwrap().event();
    assert_eq!((q.key, q.typed_text()), (Key::Char('q'), Some("q")));
}

#[test]
fn only_real_typing_gives_text() {
    assert_eq!(KeyEvent::typed('é').typed_text(), Some("é"));
    assert_eq!(KeyEvent::typed('x').with(Mods::CTRL).typed_text(), None);
    assert_eq!(KeyEvent::typed('x').with(Mods::ALT).typed_text(), None);
    let alt_gr = KeyEvent::typed('@').with(Mods::CTRL | Mods::ALT);
    assert_eq!(alt_gr.typed_text(), Some("@"), "some systems report AltGr like this");
    assert_eq!(KeyEvent { down: false, ..KeyEvent::typed('x') }.typed_text(), None);
    assert_eq!(KeyEvent { text: Some("\r".into()), ..KeyEvent::press(Key::Enter) }.typed_text(), None);
}
