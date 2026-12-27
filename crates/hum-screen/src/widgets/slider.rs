//! A value shown as a bar of block characters with the number beside it.

use super::{steps, tidy, Place, Reply};
use crate::input::{Key, KeyEvent, Mods, MouseButton, MouseEvent, MouseKind};
use crate::{Align, Cells, Screen, Theme};

/// Parts of a cell, in eighths.
const PARTS: [char; 9] = [' ', '▏', '▎', '▍', '▌', '▋', '▊', '▉', '█'];

#[derive(Clone, Debug)]
pub struct Slider {
    value: f64,
    /// Where Delete and a double click lead.
    default: f64,
    min: f64,
    max: f64,
    step: f64,
    decimals: usize,
    unit: String,
    dragging: bool,
    /// Cells of the bar, of all that was drawn.
    bar: i32,
    place: Place,
}

impl Slider {
    /// The value it starts with is also its default. A step is a hundredth of the range.
    pub fn new(value: f64, min: f64, max: f64) -> Self {
        let (step, unit, place) = ((max - min) / 100.0, String::new(), Place::default());
        Self { value, default: value, min, max, step, decimals: 2, unit, dragging: false, bar: 1, place }
    }

    pub fn with_default(self, default: f64) -> Self {
        Self { default, ..self }
    }

    pub fn with_step(self, step: f64) -> Self {
        Self { step, ..self }
    }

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

    /// Left and Right step (with shift finer, the page keys coarser), Delete goes back to the default.
    /// Up and Down are left to the view, which has other sliders above and below.
    pub fn key(&mut self, event: &KeyEvent) -> Reply<f64> {
        if !event.down || matches!(event.key, Key::Up | Key::Down) {
            return Reply::Ignored;
        }
        if let Some(steps) = steps(event) {
            return self.change(self.value + steps * self.step);
        }
        match (event.key, event.mods) {
            (Key::Home, Mods::NONE) => self.change(self.min),
            (Key::End, Mods::NONE) => self.change(self.max),
            (Key::Backspace | Key::Delete, Mods::NONE) => self.change(self.default),
            _ => Reply::Ignored,
        }
    }

    pub fn mouse(&mut self, event: &MouseEvent) -> Reply<f64> {
        let over = self.place.hit(event).is_some();
        match event.kind {
            MouseKind::Down(MouseButton::Left) if over && event.clicks > 1 => self.change(self.default),
            MouseKind::Down(MouseButton::Left) if over => {
                self.dragging = true;
                self.point_at(event.x)
            }
            MouseKind::Move if self.dragging => self.point_at(event.x),
            MouseKind::Up(MouseButton::Left) if self.dragging => {
                self.dragging = false;
                Reply::Used
            }
            MouseKind::Wheel { y, .. } if over => {
                self.change(self.value + f64::from(y) * self.step * if event.mods.shift { 0.1 } else { 1.0 })
            }
            _ => Reply::Ignored,
        }
    }

    pub fn draw(&mut self, screen: &mut Screen, theme: &Theme, cells: Cells, focused: bool) {
        let cells = cells.line(0);
        self.place = Place::new(screen, cells);
        let widest = self.shown(self.min).chars().count().max(self.shown(self.max).chars().count());
        let (bar, number) = cells.split_right(widest as i32 + 1);
        self.bar = bar.cols.max(1);
        let share = if self.max > self.min { (self.value - self.min) / (self.max - self.min) } else { 0.0 };
        let eighths = (share * f64::from(bar.cols) * 8.0).round() as i32;
        let ink = if focused { theme.accent } else { theme.dim };
        for i in 0..bar.cols {
            screen.put(bar.col + i, bar.row, PARTS[(eighths - 8 * i).clamp(0, 8) as usize], ink, theme.raised);
        }
        let fg = if focused { theme.accent } else { theme.text };
        screen.print_in(number, Align::Right, &self.shown(self.value), fg, theme.panel);
    }

    fn shown(&self, value: f64) -> String {
        let space = if self.unit.is_empty() { "" } else { " " };
        format!("{:.*}{space}{}", self.decimals, value, self.unit)
    }

    fn point_at(&mut self, x: i32) -> Reply<f64> {
        let area = self.place.area();
        let share = f64::from(x.saturating_sub(area.x)) / f64::from(self.bar * self.place.font.width());
        let value = self.min + share.clamp(0.0, 1.0) * (self.max - self.min);
        // On a step, except at the end of a range that is no whole number of them.
        let stepped = if share >= 1.0 { value } else { self.min + ((value - self.min) / self.step).round() * self.step };
        self.change(if stepped.is_finite() { stepped } else { value })
    }

    fn change(&mut self, value: f64) -> Reply<f64> {
        let before = self.value;
        self.set(value);
        if self.value == before { Reply::Used } else { Reply::Changed(self.value) }
    }
}
