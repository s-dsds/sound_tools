//! A button, and a switch that is on or off.

use super::{colors, Place, Reply};
use crate::input::{Key, KeyEvent, Mods, MouseButton, MouseEvent, MouseKind};
use crate::{Align, Cells, Screen, Theme};

#[derive(Clone, Debug)]
pub struct Button {
    label: String,
    held: bool,
    place: Place,
}

impl Button {
    pub fn new(label: &str) -> Self {
        Self { label: label.to_string(), held: false, place: Place::default() }
    }

    pub fn label(&self) -> &str {
        &self.label
    }

    pub fn set_label(&mut self, label: &str) {
        self.label = label.to_string();
    }

    pub fn key(&mut self, event: &KeyEvent) -> Reply<()> {
        if is_press(event) { Reply::Chosen(()) } else { Reply::Ignored }
    }

    /// It counts when the mouse button comes up over it.
    pub fn mouse(&mut self, event: &MouseEvent) -> Reply<()> {
        let over = self.place.hit(event).is_some();
        match event.kind {
            MouseKind::Down(MouseButton::Left) if over => self.held = true,
            MouseKind::Up(MouseButton::Left) if self.held => {
                self.held = false;
                return if over { Reply::Chosen(()) } else { Reply::Used };
            }
            _ => return Reply::Ignored,
        }
        Reply::Used
    }

    pub fn draw(&mut self, screen: &mut Screen, theme: &Theme, cells: Cells, focused: bool) {
        self.place = Place::new(screen, cells.line(0));
        let (fg, bg) = colors(theme, focused || self.held);
        screen.print_in(cells, Align::Center, &self.label, fg, bg);
    }
}

#[derive(Clone, Debug)]
pub struct Toggle {
    label: String,
    on: bool,
    place: Place,
}

impl Toggle {
    pub fn new(label: &str, on: bool) -> Self {
        Self { label: label.to_string(), on, place: Place::default() }
    }

    pub fn is_on(&self) -> bool {
        self.on
    }

    pub fn set(&mut self, on: bool) {
        self.on = on;
    }

    pub fn key(&mut self, event: &KeyEvent) -> Reply<bool> {
        if is_press(event) { self.turn() } else { Reply::Ignored }
    }

    pub fn mouse(&mut self, event: &MouseEvent) -> Reply<bool> {
        let pressed = event.kind == MouseKind::Down(MouseButton::Left) && self.place.hit(event).is_some();
        if pressed { self.turn() } else { Reply::Ignored }
    }

    pub fn draw(&mut self, screen: &mut Screen, theme: &Theme, cells: Cells, focused: bool) {
        self.place = Place::new(screen, cells.line(0));
        let (fg, bg) = if focused { (theme.on_accent, theme.accent) } else { (theme.text, theme.panel) };
        let mark = match (focused, self.on) {
            (true, _) => fg,
            (_, true) => theme.accent,
            _ => theme.dim,
        };
        screen.print_in(cells, Align::Left, &format!("  {}", self.label), fg, bg);
        if !cells.is_empty() {
            screen.put(cells.col, cells.row, if self.on { '■' } else { '□' }, mark, bg);
        }
    }

    fn turn(&mut self) -> Reply<bool> {
        self.on = !self.on;
        Reply::Changed(self.on)
    }
}

/// Held down it presses once.
fn is_press(event: &KeyEvent) -> bool {
    event.down && !event.repeat && event.mods == Mods::NONE && matches!(event.key, Key::Enter | Key::Space)
}
