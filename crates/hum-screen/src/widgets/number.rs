//! A number that is stepped, pulled or typed.

use super::{steps, tidy, Clipboard, Place, Reply, TextField};
use crate::input::{Key, KeyEvent, Mods, MouseButton, MouseEvent, MouseKind};
use crate::{Align, Cells, Screen, Theme};

/// Pixels the mouse is pulled for one step.
const PULL: i32 = 4;

#[derive(Clone, Debug)]
pub struct NumberField {
    value: f64,
    min: f64,
    max: f64,
    step: f64,
    decimals: usize,
    unit: String,
    /// What is being typed. It counts with Enter.
    typing: Option<TextField>,
    /// Where the mouse took hold, and the value then.
    pull: Option<(i32, f64)>,
    place: Place,
}

impl NumberField {
    /// Whole numbers in steps of one, until told otherwise.
    pub fn new(value: f64, min: f64, max: f64) -> Self {
        let (unit, place) = (String::new(), Place::default());
        let mut field = Self { value, min, max, step: 1.0, decimals: 0, unit, typing: None, pull: None, place };
        field.set(value);
        field
    }

    pub fn with_step(self, step: f64) -> Self {
        Self { step, ..self }
    }

    /// Digits after the point.
    pub fn with_decimals(self, decimals: usize) -> Self {
        Self { decimals, ..self }
    }

    pub fn with_unit(self, unit: &str) -> Self {
        Self { unit: unit.to_string(), ..self }
    }

    pub fn value(&self) -> f64 {
        self.value
    }

    pub fn set(&mut self, value: f64) {
        if value.is_finite() {
            self.value = tidy(value).max(self.min).min(self.max);
        }
    }

    /// A number is being typed and does not count yet.
    pub fn is_editing(&self) -> bool {
        self.typing.is_some()
    }

    /// Ends typing and takes the number. Call it when the focus goes to another widget; it gives the
    /// value if something was typed.
    pub fn commit(&mut self) -> Option<f64> {
        let typed = self.typing.take()?;
        if let Ok(value) = typed.text().trim().parse::<f64>() {
            let places = 10f64.powi(self.decimals as i32);
            self.set((value * places).round() / places);
        }
        Some(self.value)
    }

    /// Up and Down step (with shift finer, with the page keys coarser), digits begin a new number,
    /// Enter takes it, Escape leaves the old one.
    pub fn key(&mut self, event: &KeyEvent, clipboard: &mut dyn Clipboard) -> Reply<f64> {
        if !event.down {
            return Reply::Ignored;
        }
        if event.typed_text().is_some() {
            return match self.number_char(event) {
                Some(ch) => {
                    let typing = self.typing.get_or_insert_default();
                    typing.key(&KeyEvent::typed(ch), clipboard);
                    Reply::Used
                }
                None => Reply::Ignored,
            };
        }
        match event.key {
            Key::Enter => {
                self.commit();
                return Reply::Chosen(self.value);
            }
            Key::Esc if self.typing.take().is_some() => return Reply::Used,
            Key::Esc => return Reply::Cancelled,
            Key::Up | Key::Down | Key::PageUp | Key::PageDown => {
                self.commit();
                return steps(event).map_or(Reply::Ignored, |steps| self.step_by(steps));
            }
            _ => {}
        }
        if let Some(typing) = &mut self.typing {
            return if typing.key(event, clipboard).is_ignored() { Reply::Ignored } else { Reply::Used };
        }
        match (event.key, event.mods) {
            (Key::Home, Mods::NONE) => self.change(self.min),
            (Key::End, Mods::NONE) => self.change(self.max),
            (Key::Backspace | Key::Delete, Mods::NONE) => {
                self.typing = Some(TextField::default());
                Reply::Used
            }
            (Key::Char('c' | 'C'), Mods::CTRL) => {
                clipboard.copy(&self.shown());
                Reply::Used
            }
            (Key::Char('v' | 'V'), Mods::CTRL) => match clipboard.paste().and_then(|text| text.trim().replace(',', ".").parse().ok()) {
                Some(value) => self.change(value),
                None => Reply::Used,
            },
            _ => Reply::Ignored,
        }
    }

    /// The wheel steps, pulling up and down changes, a double click begins to type.
    pub fn mouse(&mut self, event: &MouseEvent) -> Reply<f64> {
        let over = self.place.hit(event).is_some();
        match event.kind {
            MouseKind::Wheel { y, .. } if over => self.step_by(f64::from(y) * if event.mods.shift { 0.1 } else { 1.0 }),
            MouseKind::Down(MouseButton::Left) if over => {
                if let Some(typing) = &mut self.typing {
                    typing.mouse(event);
                } else if event.clicks > 1 {
                    let mut typing = TextField::new(&self.shown());
                    typing.select_all();
                    self.typing = Some(typing);
                } else {
                    self.pull = Some((event.y, self.value));
                }
                Reply::Used
            }
            MouseKind::Move => {
                if let Some((from, value)) = self.pull {
                    let steps = f64::from(from.saturating_sub(event.y) / PULL) * if event.mods.shift { 0.1 } else { 1.0 };
                    return self.change(value + steps * self.step);
                }
                let typed = self.typing.as_mut().is_some_and(|typing| !typing.mouse(event).is_ignored());
                if typed { Reply::Used } else { Reply::Ignored }
            }
            MouseKind::Up(MouseButton::Left) => {
                let typed = self.typing.as_mut().is_some_and(|typing| !typing.mouse(event).is_ignored());
                if self.pull.take().is_some() || typed { Reply::Used } else { Reply::Ignored }
            }
            _ => Reply::Ignored,
        }
    }

    pub fn draw(&mut self, screen: &mut Screen, theme: &Theme, cells: Cells, focused: bool) {
        self.place = Place::new(screen, cells.line(0));
        if let Some(typing) = &mut self.typing {
            return typing.draw(screen, theme, cells, focused);
        }
        let (fg, bg) = super::colors(theme, focused);
        let text = if self.unit.is_empty() { self.shown() } else { format!("{} {}", self.shown(), self.unit) };
        screen.print_in(cells.line(0), Align::Right, &text, fg, bg);
    }

    fn shown(&self) -> String {
        format!("{:.*}", self.decimals, self.value)
    }

    fn change(&mut self, value: f64) -> Reply<f64> {
        let before = self.value;
        self.set(value);
        if self.value == before { Reply::Used } else { Reply::Changed(self.value) }
    }

    fn step_by(&mut self, steps: f64) -> Reply<f64> {
        // Never less than what can be seen.
        let least = 10f64.powi(-(self.decimals as i32));
        let by = steps * self.step;
        self.change(self.value + if by.abs() < least { least.copysign(by) } else { by })
    }

    /// The character of a number that a key stands for here.
    fn number_char(&self, event: &KeyEvent) -> Option<char> {
        let begins = self.typing.as_ref().is_none_or(|typing| typing.text().is_empty());
        match event.key {
            Key::Char('-' | '\u{2212}') if begins => Some('-'),
            Key::Char('.' | ',') => Some('.'),
            _ => event.digit().and_then(|digit| char::from_digit(digit, 10)),
        }
    }
}
