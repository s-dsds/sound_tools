//! Reads a screen back as rows of signs.
#![allow(dead_code)]

use hum_screen::{Color, Screen};

pub const BG: Color = Color::hex(0x000000);
pub const INK: Color = Color::hex(0xffffff);
pub const RED: Color = Color::hex(0xff0000);

pub fn screen(w: i32, h: i32) -> Screen {
    let mut screen = Screen::new(w, h);
    screen.clear(BG);
    screen
}

/// `#` where a pixel is not the background.
pub fn picture(screen: &Screen) -> Vec<String> {
    let row = |y| (0..screen.width()).map(|x| if screen.get(x, y) == Some(BG) { '.' } else { '#' }).collect();
    (0..screen.height()).map(row).collect()
}

pub fn lit(screen: &Screen) -> Vec<(i32, i32)> {
    let all = (0..screen.height()).flat_map(|y| (0..screen.width()).map(move |x| (x, y)));
    all.filter(|(x, y)| screen.get(*x, *y) != Some(BG)).collect()
}

use hum_screen::input::{KeyEvent, Shortcut};

/// `key("Ctrl+A")`: the key press of a shortcut.
pub fn key(name: &str) -> KeyEvent {
    name.parse::<Shortcut>().unwrap().event()
}

/// The key press of every character in turn.
pub fn typed(text: &str) -> impl Iterator<Item = KeyEvent> + '_ {
    text.chars().map(KeyEvent::typed)
}
