//! Plain widgets. Each is a small struct that holds its state and has three functions:
//!
//! * `draw(&mut self, screen, theme, cells, focused)` prints it into a rectangle of cells, and
//!   remembers where that was for the mouse.
//! * `key(&mut self, event)` and `mouse(&mut self, event)` change it and say what happened with a
//!   [`Reply`]. Fields that copy and paste are handed a [`Clipboard`] too.
//!
//! A view offers an event to the widget that has the focus and handles it itself if the answer is
//! [`Reply::Ignored`]. While a menu or a prompt is open it gets every event and ignores none.
//! Everything can be done with the keyboard; [`Focus`] walks through a group of widgets with Tab.

mod button;
mod field;
mod focus;
mod hex;
mod list;
mod menu;
mod meter;
mod number;
mod prompt;
mod scroll;
mod slider;
mod status;
mod tabs;

pub use button::{Button, Toggle};
pub use field::TextField;
pub use focus::Focus;
pub use hex::HexField;
pub use list::{List, ListItem};
pub use menu::{Menu, MenuItem};
pub use meter::Meter;
pub use number::NumberField;
pub use prompt::{Prompt, TextPrompt};
pub use scroll::ScrollBar;
pub use slider::Slider;
pub use status::{Span, StatusLine};
pub use tabs::Tabs;

use crate::input::MouseEvent;
use crate::{Border, Cells, Color, Font, Rect, Screen, Theme};

/// What an event did to a widget.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Reply<T> {
    /// Nothing: the event is someone else's.
    Ignored,
    /// It was meant for this widget. Draw again, no more.
    Used,
    /// The value is now this one.
    Changed(T),
    /// Enter, a double click, or a button: go on with this one.
    Chosen(T),
    /// Escape, or a click beside a menu.
    Cancelled,
}

impl<T> Reply<T> {
    pub fn is_ignored(&self) -> bool {
        matches!(self, Reply::Ignored)
    }

    /// The new value, if there is one.
    pub fn changed(self) -> Option<T> {
        match self {
            Reply::Changed(value) => Some(value),
            _ => None,
        }
    }

    /// What was chosen, if anything.
    pub fn chosen(self) -> Option<T> {
        match self {
            Reply::Chosen(value) => Some(value),
            _ => None,
        }
    }
}

/// Where copied text goes. A plain `String` will do for tests and inside the program.
pub trait Clipboard {
    fn copy(&mut self, text: &str);
    fn paste(&mut self) -> Option<String>;
}

impl Clipboard for String {
    fn copy(&mut self, text: &str) {
        *self = text.to_string();
    }

    fn paste(&mut self) -> Option<String> {
        Some(self.clone())
    }
}

/// A box with a frame and a title, filled with the colour of panels. Gives the cells inside.
pub fn panel(screen: &mut Screen, theme: &Theme, cells: Cells, title: &str, active: bool) -> Cells {
    let line = if active { theme.accent } else { theme.grid };
    screen.fill_cells(cells, ' ', theme.text, theme.panel);
    screen.frame(cells, Border::Single, None, line, theme.panel);
    if !title.is_empty() && cells.cols >= 5 {
        let title = format!(" {} ", crate::text::fit(title, cells.cols - 4));
        screen.print(cells.col + 1, cells.row, &title, if active { theme.accent } else { theme.dim }, theme.panel);
    }
    cells.inset(1)
}

/// Where a widget was drawn last.
#[derive(Clone, Copy, Debug, Default)]
struct Place {
    cells: Cells,
    font: Font,
}

impl Place {
    fn new(screen: &Screen, cells: Cells) -> Self {
        Self { cells, font: screen.font() }
    }

    fn area(&self) -> Rect {
        self.cells.pixels(self.font)
    }

    /// The column and row inside the widget, if the pointer is over it.
    fn hit(&self, event: &MouseEvent) -> Option<(i32, i32)> {
        let area = self.area();
        let (x, y) = (event.x, event.y);
        area.contains(x, y).then(|| ((x - area.x) / self.font.width(), (y - area.y) / self.font.height()))
    }
}

/// The ground and the text of something that has the focus, or has not.
fn colors(theme: &Theme, focused: bool) -> (Color, Color) {
    if focused { (theme.on_accent, theme.accent) } else { (theme.text, theme.raised) }
}

/// A sum of steps without the dust of binary fractions: 0.41 and not 0.41000000000000003.
fn tidy(value: f64) -> f64 {
    let tidied = (value * 1e9).round() / 1e9;
    if tidied.is_finite() { tidied } else { value }
}

/// So many steps for a key that changes a value: arrows one, with shift a tenth, pages ten.
fn steps(event: &crate::input::KeyEvent) -> Option<f64> {
    use crate::input::{Key, Mods};
    let fine = match event.mods {
        Mods::NONE => 1.0,
        Mods::SHIFT => 0.1,
        _ => return None,
    };
    match event.key {
        Key::Up | Key::Right => Some(fine),
        Key::Down | Key::Left => Some(-fine),
        Key::PageUp => Some(10.0 * fine),
        Key::PageDown => Some(-10.0 * fine),
        _ => None,
    }
}
