//! A scroll bar of box and block characters, upright or level.

use super::{Place, Reply};
use crate::input::{Key, KeyEvent, Mods, MouseButton, MouseEvent, MouseKind};
use crate::{Cells, Screen, Theme};

/// Rows for one line of the wheel.
pub(super) const WHEEL: f32 = 3.0;

#[derive(Clone, Debug)]
pub struct ScrollBar {
    upright: bool,
    total: usize,
    visible: usize,
    position: usize,
    /// How far from the start of its thumb the mouse holds it, in pixels.
    held: Option<i32>,
    place: Place,
}

impl ScrollBar {
    /// For so many rows of which so many are seen at once.
    pub fn vertical(total: usize, visible: usize) -> Self {
        Self { upright: true, total, visible, position: 0, held: None, place: Place::default() }
    }

    pub fn horizontal(total: usize, visible: usize) -> Self {
        Self { upright: false, ..Self::vertical(total, visible) }
    }

    /// The first row that is seen.
    pub fn position(&self) -> usize {
        self.position
    }

    pub fn set_position(&mut self, position: usize) {
        self.position = position.min(self.last());
    }

    pub fn set_range(&mut self, total: usize, visible: usize) {
        (self.total, self.visible) = (total, visible);
        self.set_position(self.position);
    }

    /// Scrolls just as far as it takes to see this row.
    pub fn reveal(&mut self, row: usize) {
        self.set_position(self.position.min(row).max((row + 1).saturating_sub(self.visible)));
    }

    /// There is more than can be seen.
    pub fn is_needed(&self) -> bool {
        self.total > self.visible
    }

    fn last(&self) -> usize {
        self.total.saturating_sub(self.visible)
    }

    pub fn key(&mut self, event: &KeyEvent) -> Reply<usize> {
        if !event.down || event.mods != Mods::NONE {
            return Reply::Ignored;
        }
        let page = self.visible.max(1) as isize;
        match event.key {
            Key::Up if self.upright => self.go_by(-1),
            Key::Down if self.upright => self.go_by(1),
            Key::Left if !self.upright => self.go_by(-1),
            Key::Right if !self.upright => self.go_by(1),
            Key::PageUp => self.go_by(-page),
            Key::PageDown => self.go_by(page),
            Key::Home => self.go(0),
            Key::End => self.go(self.last()),
            _ => Reply::Ignored,
        }
    }

    /// Pull the thumb, or click beside it to go on by a page.
    pub fn mouse(&mut self, event: &MouseEvent) -> Reply<usize> {
        let area = self.place.area();
        let (at, size) = match self.upright {
            true => (event.y.saturating_sub(area.y), self.place.font.height()),
            false => (event.x.saturating_sub(area.x), self.place.font.width()),
        };
        let over = area.contains(event.x, event.y);
        let (start, length) = self.thumb();
        match event.kind {
            MouseKind::Down(MouseButton::Left) if over => {
                let page = self.visible.max(1) as isize;
                if at < start * size {
                    self.go_by(-page)
                } else if at >= (start + length) * size {
                    self.go_by(page)
                } else {
                    self.held = Some(at - start * size);
                    Reply::Used
                }
            }
            MouseKind::Move => match self.held {
                Some(held) => {
                    let way = f64::from((self.cells() - length) * size).max(1.0);
                    let share = (f64::from(at.saturating_sub(held)) / way).clamp(0.0, 1.0);
                    self.go((share * self.last() as f64).round() as usize)
                }
                None => Reply::Ignored,
            },
            MouseKind::Up(MouseButton::Left) if self.held.take().is_some() => Reply::Used,
            MouseKind::Wheel { x, y } if over => {
                let lines = if self.upright || x == 0.0 { -y } else { x };
                self.go_by((lines * WHEEL).round() as isize)
            }
            _ => Reply::Ignored,
        }
    }

    /// Is one cell wide.
    pub fn draw(&mut self, screen: &mut Screen, theme: &Theme, cells: Cells, focused: bool) {
        let cells = if self.upright { Cells { cols: 1, ..cells } } else { cells.line(0) };
        self.place = Place::new(screen, cells);
        let (start, length) = self.thumb();
        for i in 0..self.cells() {
            let (col, row) = if self.upright { (cells.col, cells.row + i) } else { (cells.col + i, cells.row) };
            let thumb = i >= start && i < start + length;
            let (ch, fg) = match (thumb, self.upright) {
                (true, _) => ('█', if focused { theme.accent } else { theme.faint }),
                (_, true) => ('│', theme.grid),
                (_, false) => ('─', theme.grid),
            };
            screen.put(col, row, ch, fg, theme.panel);
        }
    }

    fn cells(&self) -> i32 {
        if self.upright { self.place.cells.rows } else { self.place.cells.cols }
    }

    /// Its first cell and how many it has.
    fn thumb(&self) -> (i32, i32) {
        let cells = self.cells().max(0);
        if !self.is_needed() {
            return (0, cells);
        }
        let length = (f64::from(cells) * self.visible as f64 / self.total as f64).round().max(1.0) as i32;
        let start = f64::from(cells - length) * self.position as f64 / self.last() as f64;
        (start.round() as i32, length)
    }

    fn go_by(&mut self, by: isize) -> Reply<usize> {
        self.go(self.position.saturating_add_signed(by))
    }

    fn go(&mut self, to: usize) -> Reply<usize> {
        let before = self.position;
        self.set_position(to);
        if self.position == before { Reply::Used } else { Reply::Changed(self.position) }
    }
}
