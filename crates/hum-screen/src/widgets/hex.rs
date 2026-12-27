//! A hex number of a fixed width, typed over digit by digit as in a pattern.

use super::{Place, Reply};
use crate::input::{Key, KeyEvent, Mods, MouseButton, MouseEvent, MouseKind};
use crate::{Cells, Screen, Theme};

#[derive(Clone, Debug)]
pub struct HexField {
    value: u32,
    digits: u32,
    max: u32,
    /// The digit the cursor is on, from the left.
    cursor: u32,
    place: Place,
}

impl HexField {
    /// One to eight digits.
    pub fn new(value: u32, digits: u32) -> Self {
        let digits = digits.clamp(1, 8);
        let max = u32::MAX >> (32 - 4 * digits);
        Self { value: value.min(max), digits, max, cursor: 0, place: Place::default() }
    }

    pub fn with_max(self, max: u32) -> Self {
        let max = max.min(self.max);
        Self { max, value: self.value.min(max), ..self }
    }

    pub fn value(&self) -> u32 {
        self.value
    }

    pub fn set(&mut self, value: u32) {
        self.value = value.min(self.max);
    }

    /// Up and Down change the digit under the cursor and carry over.
    pub fn key(&mut self, event: &KeyEvent) -> Reply<u32> {
        if !event.down {
            return Reply::Ignored;
        }
        let shift = 4 * (self.digits - 1 - self.cursor);
        if let Some(digit) = event.typed_text().and_then(|_| hex_digit(event)) {
            let value = self.value & !(0xf << shift) | digit << shift;
            self.right();
            return self.change(value);
        }
        if !event.mods.is_none() {
            return Reply::Ignored;
        }
        match event.key {
            Key::Left => self.cursor = self.cursor.saturating_sub(1),
            Key::Right => self.right(),
            Key::Home => self.cursor = 0,
            Key::End => self.cursor = self.digits - 1,
            Key::Up => return self.change(self.value.saturating_add(1 << shift)),
            Key::Down => return self.change(self.value.saturating_sub(1 << shift)),
            Key::Backspace | Key::Delete => return self.change(self.value & !(0xf << shift)),
            Key::Enter => return Reply::Chosen(self.value),
            Key::Esc => return Reply::Cancelled,
            _ => return Reply::Ignored,
        }
        Reply::Used
    }

    /// A click sets the cursor, the wheel changes the digit under the pointer.
    pub fn mouse(&mut self, event: &MouseEvent) -> Reply<u32> {
        let Some((col, _)) = self.place.hit(event).filter(|(col, _)| *col < self.digits as i32) else {
            return Reply::Ignored;
        };
        match event.kind {
            MouseKind::Down(MouseButton::Left) => {
                self.cursor = col as u32;
                Reply::Used
            }
            MouseKind::Wheel { y, .. } if y != 0.0 => {
                self.cursor = col as u32;
                let key = if y > 0.0 { Key::Up } else { Key::Down };
                self.key(&KeyEvent::press(key).with(Mods::NONE))
            }
            _ => Reply::Ignored,
        }
    }

    pub fn draw(&mut self, screen: &mut Screen, theme: &Theme, cells: Cells, focused: bool) {
        self.place = Place::new(screen, cells.line(0));
        screen.fill_cells(cells.line(0), ' ', theme.text, theme.raised);
        for (i, ch) in (0..).zip(format!("{:0width$X}", self.value, width = self.digits as usize).chars()) {
            let (fg, bg) = super::colors(theme, focused && i == self.cursor);
            if (i as i32) < cells.cols {
                screen.put(cells.col + i as i32, cells.row, ch, fg, bg);
            }
        }
    }

    fn right(&mut self) {
        self.cursor = (self.cursor + 1).min(self.digits - 1);
    }

    fn change(&mut self, value: u32) -> Reply<u32> {
        let before = self.value;
        self.set(value);
        if self.value == before { Reply::Used } else { Reply::Changed(self.value) }
    }
}

/// A to F as printed on the keys, digits also by their place.
fn hex_digit(event: &KeyEvent) -> Option<u32> {
    match event.key {
        Key::Char(ch) if ch.is_ascii_hexdigit() => ch.to_digit(16),
        _ => event.digit(),
    }
}
