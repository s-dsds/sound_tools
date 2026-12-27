//! Fields for text, numbers and hex, and the slider, driven by keys and mouse.

mod common;
use common::*;
use hum_screen::input::{Key, KeyEvent, MouseEvent, Physical};
use hum_screen::widgets::{HexField, NumberField, Reply, Slider, TextField};
use hum_screen::{Cells, Screen, Theme};

const T: &Theme = &Theme::AMBER;

struct Field {
    field: TextField,
    clipboard: String,
}

impl Field {
    fn new(text: &str) -> Self {
        Self { field: TextField::new(text), clipboard: String::new() }
    }

    fn keys(&mut self, names: &str) -> Reply<()> {
        names.split(' ').map(|name| self.field.key(&key(name), &mut self.clipboard)).last().unwrap()
    }

    fn typed(&mut self, text: &str) {
        for event in typed(text) {
            assert_eq!(self.field.key(&event, &mut self.clipboard), Reply::Changed(()));
        }
    }
}

#[test]
fn text_is_typed_where_the_cursor_is() {
    let mut f = Field::new("bas");
    f.typed("s");
    f.keys("Home");
    f.typed("é ");
    assert_eq!(f.field.text(), "é bass");
    assert_eq!(f.keys("End Backspace Left Delete"), Reply::Changed(()));
    assert_eq!(f.field.text(), "é ba", "without its last two");
    assert_eq!(f.keys("Delete"), Reply::Used, "nothing to delete, but no one else's key either");
    assert_eq!((f.keys("Enter"), f.keys("Esc")), (Reply::Chosen(()), Reply::Cancelled));
    for name in ["Tab", "Up", "F5", "Ctrl+S"] {
        assert_eq!(f.keys(name), Reply::Ignored, "{name}");
    }
    assert_eq!(f.field.text(), "é ba");
}

#[test]
fn a_selection_is_replaced_copied_cut_and_pasted() {
    let mut f = Field::new("kick snare");
    f.keys("Shift+Ctrl+Left");
    assert_eq!(f.field.selected(), "snare");
    f.keys("Ctrl+C Home Ctrl+V");
    assert_eq!((f.field.text().as_str(), f.clipboard.as_str()), ("snarekick snare", "snare"));
    f.keys("Ctrl+A");
    f.typed("x");
    assert_eq!(f.field.text(), "x");
    f.clipboard = "two\nlines\t!".into();
    f.keys("Ctrl+V Shift+Left Ctrl+X");
    assert_eq!((f.field.text().as_str(), f.clipboard.as_str()), ("xtwo lines ", "!"));
    f.keys("Ctrl+Backspace");
    assert_eq!(f.field.text(), "xtwo ");
    f.keys("Ctrl+A Left");
    f.typed("<");
    assert_eq!(f.field.text(), "<xtwo ", "an arrow goes to the edge of the selection");
    f.keys("Ctrl+X");
    assert_eq!(f.clipboard, "!", "without a selection the clipboard stays");
}

#[test]
fn a_field_takes_no_more_than_its_limit() {
    let mut f = Field { field: TextField::new("").with_limit(4), clipboard: "123456".into() };
    f.keys("Ctrl+V");
    assert_eq!(f.field.text(), "1234");
    assert_eq!(f.keys("X"), Reply::Used);
    assert_eq!(f.field.text(), "1234");
}

#[test]
fn a_long_text_scrolls_with_the_cursor_and_the_mouse_finds_its_characters() {
    let mut f = Field::new("abcdefghijklmnop");
    let mut s = screen(160, 32);
    let mut draw = |f: &mut Field| {
        f.field.draw(&mut s, T, Cells::new(2, 1, 8, 1), true);
        s.text_at(2, 1, 8)
    };
    assert_eq!(draw(&mut f), "jklmnop ", "the cursor stands after the end");
    f.keys("Left Left Left Left Left Left Left Left");
    assert_eq!(draw(&mut f), "ijklmnop");
    f.field.mouse(&MouseEvent::down(2 * 8 + 8, 20));
    f.typed("*");
    assert_eq!(f.field.text(), "abcdefghi*jklmnop");
    f.field.mouse(&MouseEvent::down(2 * 8, 20));
    f.field.mouse(&MouseEvent::moved(5 * 8, 500));
    f.field.mouse(&MouseEvent::up(5 * 8, 500));
    f.field.mouse(&MouseEvent::moved(8 * 8, 20));
    assert_eq!(f.field.selected(), "i*j");
    assert_eq!(f.field.mouse(&MouseEvent::down(8, 20)), Reply::Ignored);
    f.field.set_text("kick snare");
    draw(&mut f);
    f.field.mouse(&MouseEvent::down(5 * 8, 20).clicked(2));
    assert_eq!(f.field.selected(), "snare");
}

#[test]
fn a_number_is_stepped_and_kept_in_its_range() {
    let mut n = NumberField::new(120.0, 32.0, 999.0).with_step(1.0).with_decimals(2).with_unit("BPM");
    let mut clip = String::new();
    let keys = [("Up", 121.0), ("Down", 120.0), ("PageUp", 130.0), ("Shift+Up", 130.1), ("Home", 32.0), ("End", 999.0)];
    for (name, value) in keys {
        assert_eq!(n.key(&key(name), &mut clip), Reply::Changed(value), "{name}");
        assert_eq!(n.value(), value, "{name}");
    }
    assert_eq!((n.key(&key("Up"), &mut clip), n.value()), (Reply::Used, 999.0), "it is at its end");
    let mut s = screen(160, 16);
    n.draw(&mut s, T, Cells::new(0, 0, 12, 1), false);
    assert_eq!(s.text_at(0, 0, 12), "  999.00 BPM");
    assert_eq!(n.mouse(&MouseEvent::wheel(9, 5, -2.0)), Reply::Changed(997.0));
}

#[test]
fn a_number_is_typed_and_only_counts_with_enter() {
    let mut n = NumberField::new(-6.0, -60.0, 12.0).with_step(0.5).with_decimals(1);
    let mut clip = String::new();
    let mut send = |n: &mut NumberField, events: &str| -> Reply<f64> {
        // A single sign is typed as it is, anything else is the name of a key.
        let event = |name: &str| typed(name).next().filter(|_| name.len() == 1).unwrap_or_else(|| key(name));
        events.split(' ').map(|name| n.key(&event(name), &mut clip)).last().unwrap()
    };
    assert_eq!(send(&mut n, "- 3 , 2 5"), Reply::Used, "a comma does as a point");
    assert!(n.is_editing());
    assert_eq!(n.value(), -6.0);
    assert_eq!(send(&mut n, "Enter"), Reply::Chosen(-3.3), "rounded to what is shown");
    assert_eq!(send(&mut n, "5 0 Enter"), Reply::Chosen(12.0));
    assert_eq!((send(&mut n, "7 Esc"), n.value()), (Reply::Used, 12.0));
    assert_eq!(send(&mut n, "Esc"), Reply::Cancelled);
    assert_eq!((send(&mut n, "- Enter"), n.value()), (Reply::Chosen(12.0), 12.0), "no number: the old one stays");
    assert_eq!(send(&mut n, "x"), Reply::Ignored);
    // The digits of a French keyboard, without shift.
    n.key(&KeyEvent::typed('(').at(Physical::Digit5), &mut String::new());
    assert_eq!(send(&mut n, "Enter"), Reply::Chosen(5.0));
    send(&mut n, "8");
    assert_eq!(n.commit(), Some(8.0), "for when the focus goes elsewhere");
    assert_eq!(n.commit(), None);
}

#[test]
fn hex_is_typed_over_digit_by_digit() {
    let mut h = HexField::new(0x40, 2);
    assert_eq!(h.key(&KeyEvent::typed('A')), Reply::Changed(0xa0));
    assert_eq!(h.key(&KeyEvent::typed('f')), Reply::Changed(0xaf));
    assert_eq!(h.key(&KeyEvent::typed('1')), Reply::Changed(0xa1), "it stays on the last digit");
    assert_eq!(h.key(&key("Left")), Reply::Used);
    assert_eq!(h.key(&key("Up")), Reply::Changed(0xb1));
    assert_eq!(h.key(&KeyEvent::typed('é').at(Physical::Digit2)), Reply::Changed(0x21));
    assert_eq!(h.key(&KeyEvent::typed('g')), Reply::Ignored);
    assert_eq!(h.key(&key("Ctrl+C")), Reply::Ignored);
    let mut s = screen(80, 16);
    h.draw(&mut s, T, Cells::new(3, 0, 2, 1), true);
    assert_eq!(s.text_at(3, 0, 2), "21");
    assert_eq!((s.cell(3, 0).unwrap().bg, s.cell(4, 0).unwrap().bg), (T.raised, T.accent), "the cursor is on the second digit");
    h.mouse(&MouseEvent::down(3 * 8 + 1, 3));
    assert_eq!(h.key(&key("Down")), Reply::Changed(0x11));

    let mut h = HexField::new(0x3f, 2).with_max(0x40);
    assert_eq!(h.key(&KeyEvent::typed('7')), Reply::Changed(0x40), "no more than the largest");
    assert_eq!(h.key(&key("Up")), Reply::Used);
}

#[test]
fn a_slider_is_moved_by_keys_and_by_pointing_at_it() {
    let mut v = Slider::new(0.5, 0.0, 1.0).with_step(0.01).with_decimals(2);
    assert_eq!(v.key(&key("Right")), Reply::Changed(0.51));
    assert_eq!(v.key(&key("PageDown")), Reply::Changed(0.41));
    assert_eq!(v.key(&key("End")), Reply::Changed(1.0));
    assert_eq!(v.key(&key("Right")), Reply::Used);
    assert_eq!(v.key(&key("Backspace")), Reply::Changed(0.5), "back to where it was made");
    assert_eq!(v.key(&key("Space")), Reply::Ignored);
    let mut s = Screen::new(240, 16);
    // 16 cells of bar, one apart, the value.
    v.draw(&mut s, T, Cells::new(0, 0, 21, 1), true);
    assert_eq!(s.text_at(0, 0, 21), "████████         0.50");
    assert_eq!(v.mouse(&MouseEvent::down(32, 5)), Reply::Changed(0.25));
    assert_eq!(v.mouse(&MouseEvent::moved(900, 500)), Reply::Changed(1.0));
    v.mouse(&MouseEvent::up(900, 500));
    assert_eq!(v.mouse(&MouseEvent::moved(10, 5)), Reply::Ignored);
    v.set(0.53125);
    v.draw(&mut s, T, Cells::new(0, 0, 21, 1), true);
    assert_eq!(s.text_at(0, 0, 21), "████████▌        0.53", "half a cell");
    assert_eq!(v.mouse(&MouseEvent::down(32, 5).clicked(2)), Reply::Changed(0.5));
    assert_eq!(v.key(&KeyEvent::press(Key::Enter)), Reply::Ignored);
}
