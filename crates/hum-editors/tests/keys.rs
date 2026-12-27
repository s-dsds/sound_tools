//! Which keys the program gets while a plugin's window has the keyboard. With real key events, sent by the X server.

mod common;

use common::panel::{Manners, GOOD};
use common::{desk, repeater};
use hum_editors::{Event, Mods};
use std::time::Duration;
use x11rb::protocol::xproto::*;
use x11rb::CURRENT_TIME;

const A: u32 = 0x61;
const Q: u32 = 0x71;
const Z: u32 = 0x7a;
const SPACE: u32 = 0x20;
const SHIFT: u32 = 0xffe1;
const CTRL: u32 = 0xffe3;
const F5: u32 = 0xffc2;

#[test]
fn a_key_that_the_editor_leaves_alone_comes_to_the_program() {
    let Some(mut desk) = desk(GOOD) else { return };
    let window = desk.open_panel(7, "One");
    desk.focus(window);
    for place in [(200, 150), (1500, 900)] {
        desk.point(place.0, place.1);
        desk.down(A);
        desk.rest();
        let events = desk.events();
        let [Event::Key(7, key)] = &events[..] else { panic!("{events:?} with the pointer at {place:?}") };
        assert_eq!((key.code, key.symbol, key.down, key.repeat), (desk.key(A), A, true, false));
        assert_eq!((key.mods, key.char()), (Mods::default(), Some('a')));
        desk.up(A);
        desk.rest();
        assert_eq!(desk.keys(), [(A, false)]);
        desk.strike(F5);
        assert_eq!(desk.keys(), [(F5, true), (F5, false)]);
    }
}

#[test]
fn a_key_comes_with_its_modifiers_and_with_what_shift_makes_of_it() {
    let Some(mut desk) = desk(GOOD) else { return };
    let window = desk.open_panel(7, "One");
    desk.focus(window);
    desk.down(SHIFT);
    desk.down(CTRL);
    desk.rest();
    desk.events();
    desk.down(A);
    desk.rest();
    let events = desk.events();
    desk.up(SHIFT);
    desk.up(CTRL);
    desk.up(A);
    let [Event::Key(7, key)] = &events[..] else { panic!("{events:?}") };
    assert_eq!((key.char(), key.mods), (Some('A'), Mods { shift: true, ctrl: true, ..Mods::default() }));
    desk.rest();
    let released = desk.events();
    let Some(Event::Key(7, key)) = released.last() else { panic!("{released:?}") };
    assert!(key.symbol == 0x41 && !key.down && key.mods.is_none(), "{released:?}");
}

#[test]
fn an_editor_that_listens_keeps_the_keys_only_while_the_pointer_is_over_it() {
    let Some(mut desk) = desk(Manners { takes_keys: true, ..GOOD }) else { return };
    let window = desk.open_panel(7, "One");
    desk.focus(window);
    desk.point(200, 150);
    desk.strike(A);
    assert_eq!(desk.keys(), [], "the X server gave it to the editor, and nobody tells us whether it was of use");
    desk.point(1500, 900);
    desk.strike(A);
    assert_eq!(desk.keys(), [(A, true), (A, false)]);
}

#[test]
fn a_key_that_an_editor_hands_on_counts_like_any_other() {
    let Some(mut desk) = desk(Manners { takes_keys: true, ..GOOD }) else { return };
    let window = desk.open_panel(7, "One");
    let (root, detail) = (desk.root, desk.key(A));
    let key = KeyPressEvent {
        response_type: KEY_PRESS_EVENT, detail, sequence: 0, time: 1, root, event: window, child: 0, root_x: 0, root_y: 0,
        event_x: 0, event_y: 0, state: KeyButMask::default(), same_screen: true,
    };
    desk.x.send_event(false, window, EventMask::NO_EVENT, key).unwrap().check().unwrap();
    let release = KeyReleaseEvent { response_type: KEY_RELEASE_EVENT, ..key };
    desk.x.send_event(false, window, EventMask::NO_EVENT, release).unwrap().check().unwrap();
    desk.rest();
    assert_eq!(desk.keys(), [(A, true), (A, false)]);
}

#[test]
fn a_key_held_down_repeats_and_is_let_go_of_once() {
    let Some(mut desk) = desk(GOOD) else { return };
    let window = desk.open_panel(7, "One");
    desk.focus(window);
    desk.down(A);
    desk.rest_for(Duration::from_millis(1200));
    desk.up(A);
    desk.rest();
    let events = desk.events();
    let key = |event: &Event| if let Event::Key(7, key) = event { (key.down, key.repeat) } else { panic!() };
    let keys: Vec<_> = events.iter().map(key).collect();
    assert!(keys.len() > 5, "it repeats: {keys:?}");
    assert_eq!(keys[0], (true, false));
    assert_eq!(*keys.last().unwrap(), (false, false));
    assert!(keys[1..keys.len() - 1].iter().all(|key| *key == (true, true)), "{keys:?}");
}

#[test]
fn no_note_hangs_when_the_window_closes_or_the_keyboard_goes_elsewhere() {
    let Some(mut desk) = desk(GOOD) else { return };
    let (first, second) = (desk.open_panel(1, "One"), desk.open_panel(2, "Two"));
    desk.focus(first);
    desk.down(A);
    desk.rest();
    desk.focus(second);
    desk.rest();
    assert_eq!(desk.keys(), [(A, true), (A, false)]);
    desk.up(A);
    desk.rest();
    assert_eq!(desk.keys(), [], "a release without its press is of no use");

    desk.down(Q);
    desk.rest();
    desk.events();
    desk.press_close_button(second);
    desk.rest();
    let events = desk.events();
    desk.up(Q);
    assert!(matches!(&events[..], [Event::Key(2, key), Event::Closed(2)] if key.symbol == Q && !key.down), "{events:?}");
}

#[test]
fn no_note_hangs_when_the_pointer_moves_to_an_editor_that_takes_the_release() {
    let Some(mut desk) = desk(Manners { takes_keys: true, ..GOOD }) else { return };
    let window = desk.open_panel(7, "One");
    desk.focus(window);
    desk.down(A);
    desk.rest();
    desk.point(200, 150);
    desk.up(A);
    desk.rest_for(Duration::from_millis(200));
    assert_eq!(desk.keys(), [(A, true), (A, false)]);
}

#[test]
fn a_note_goes_on_while_the_editor_itself_takes_the_keyboard_and_ends_with_the_key() {
    let Some(mut desk) = desk(Manners { takes_keys: true, ..GOOD }) else { return };
    let window = desk.open_panel(7, "One");
    desk.focus(window);
    desk.down(A);
    desk.rest();
    // As for a text field.
    desk.focus(desk.children(window)[0]);
    desk.rest_for(Duration::from_millis(200));
    assert_eq!(desk.keys(), [(A, true)]);
    desk.up(A);
    desk.rest_for(Duration::from_millis(200));
    assert_eq!(desk.keys(), [(A, false)]);
}

#[test]
fn a_note_goes_on_while_somebody_else_takes_the_keyboard_for_a_moment() {
    let Some(mut desk) = desk(GOOD) else { return };
    let window = desk.open_panel(7, "One");
    desk.focus(window);
    desk.down(A);
    desk.rest();
    // As the desktop does for its own shortcuts.
    let grab = desk.x.grab_keyboard(false, desk.root, CURRENT_TIME, GrabMode::ASYNC, GrabMode::ASYNC);
    assert_eq!(grab.unwrap().reply().unwrap().status, GrabStatus::SUCCESS);
    desk.rest_for(Duration::from_millis(200));
    assert_eq!(desk.keys(), [(A, true)]);
    desk.up(A);
    desk.rest_for(Duration::from_millis(200));
    desk.x.ungrab_keyboard(CURRENT_TIME).unwrap().check().unwrap();
    assert_eq!(desk.keys(), [(A, false)]);
}

#[test]
fn a_changed_layout_is_followed() {
    let Some(mut desk) = desk(GOOD) else { return };
    let window = desk.open_panel(7, "One");
    desk.focus(window);
    let key = desk.key(A);
    let before = desk.x.get_keyboard_mapping(key, 1).unwrap().reply().unwrap();
    let mut french = before.keysyms.clone();
    french[..2].copy_from_slice(&[0x40, 0x23]);
    desk.x.change_keyboard_mapping(1, key, before.keysyms_per_keycode, &french).unwrap().check().unwrap();
    desk.rest();
    desk.strike(0x40);
    let keys = desk.keys();
    desk.x.change_keyboard_mapping(1, key, before.keysyms_per_keycode, &before.keysyms).unwrap().check().unwrap();
    assert_eq!(keys, [(0x40, true), (0x40, false)]);
}

/// Our own plugins do not listen while no text field is open.
#[test]
fn over_an_editor_of_ours_the_notes_and_the_transport_come_to_the_program() {
    let Some(mut desk) = desk(GOOD) else { return };
    desk.plugins.insert(3, repeater());
    let window = desk.open(3, "Repeater");
    desk.focus(window);
    desk.point(470, 300);
    desk.rest_for(Duration::from_millis(500));
    for symbol in [A, SPACE, F5] {
        desk.strike(symbol);
        assert_eq!(desk.keys(), [(symbol, true), (symbol, false)]);
    }
}

#[test]
fn a_shortcut_that_an_editor_reserves_stays_there_and_cuts_no_note_short() {
    let Some(mut desk) = desk(Manners { reserves_undo: true, ..GOOD }) else { return };
    let window = desk.open_panel(4, "One");
    desk.focus(window);
    desk.point(200, 150);
    desk.strike(Z);
    assert_eq!(desk.keys(), [(Z, true), (Z, false)], "without Ctrl it is a note");
    desk.down(A);
    desk.down(CTRL);
    desk.strike(Z);
    let keys = desk.keys();
    desk.up(CTRL);
    desk.up(A);
    desk.rest();
    assert_eq!(keys, [(A, true), (CTRL, true)]);
    assert_eq!(desk.keys(), [(CTRL, false), (A, false)]);
}
