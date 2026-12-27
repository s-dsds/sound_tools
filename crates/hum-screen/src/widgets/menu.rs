//! A menu of commands that pops up at a place, with the shortcut of each beside it.

use super::{Place, Reply};
use crate::input::{Key, KeyEvent, MouseButton, MouseEvent, MouseKind, Shortcut};
use crate::{Border, Cells, Screen, Theme};

#[derive(Clone, Debug)]
pub struct MenuItem<T> {
    label: String,
    /// None for a line between commands.
    command: Option<T>,
    shortcut: Option<Shortcut>,
    enabled: bool,
    checked: bool,
}

impl<T> MenuItem<T> {
    pub fn new(label: &str, command: T) -> Self {
        Self { label: label.to_string(), command: Some(command), shortcut: None, enabled: true, checked: false }
    }

    /// A line between groups of commands.
    pub fn separator() -> Self {
        Self { label: String::new(), command: None, shortcut: None, enabled: false, checked: false }
    }

    /// Written like `Ctrl+R`. Panics if it is no shortcut: these are written in the program.
    pub fn with_shortcut(self, shortcut: &str) -> Self {
        let shortcut = shortcut.parse().unwrap_or_else(|e| panic!("{e}"));
        self.with_key(shortcut)
    }

    pub fn with_key(self, shortcut: Shortcut) -> Self {
        Self { shortcut: Some(shortcut), ..self }
    }

    pub fn enabled(self, enabled: bool) -> Self {
        Self { enabled: enabled && self.command.is_some(), ..self }
    }

    /// With a tick in front of it.
    pub fn checked(self, checked: bool) -> Self {
        Self { checked, ..self }
    }
}

/// Where it is longer than the room there is, it shows the part around what is selected, and the wheel walks through it.
#[derive(Clone, Debug)]
pub struct Menu<T> {
    items: Vec<MenuItem<T>>,
    selected: Option<usize>,
    /// The mouse has been over an item: letting go of the button chooses. Until then it is the button
    /// that opened the menu.
    armed: bool,
    place: Place,
    /// The first item that is seen, in a menu longer than the room.
    top: usize,
}

impl<T: Clone> Menu<T> {
    pub fn new(items: impl IntoIterator<Item = MenuItem<T>>) -> Self {
        let items: Vec<_> = items.into_iter().collect();
        let selected = items.iter().position(|item| item.enabled);
        Self { items, selected, armed: false, place: Place::default(), top: 0 }
    }

    /// The item the arrows are on, if any can be chosen.
    pub fn selected(&self) -> Option<usize> {
        self.selected
    }

    /// Every key is used while a menu is open. The shortcuts it shows work.
    pub fn key(&mut self, event: &KeyEvent) -> Reply<T> {
        if !event.down {
            return Reply::Used;
        }
        let shortcut = |item: &&MenuItem<T>| item.enabled && item.shortcut.is_some_and(|s| s.matches(event));
        if let Some(command) = self.items.iter().find(shortcut).and_then(|item| item.command.clone()) {
            return Reply::Chosen(command);
        }
        let count = self.items.len();
        let at = self.selected.unwrap_or(0);
        // Every other item once, in the direction of the key.
        let after = (1..=count).map(|i| (at + i) % count);
        let enabled = |i: &usize| self.items.get(*i).is_some_and(|item| item.enabled);
        match event.key {
            Key::Esc => return Reply::Cancelled,
            Key::Enter => return self.command(self.selected),
            Key::Down => self.selected = after.clone().find(enabled),
            Key::Up => self.selected = after.clone().rev().skip(1).chain([at]).find(enabled),
            Key::Home => self.selected = (0..count).find(enabled),
            Key::End => self.selected = (0..count).rev().find(enabled),
            _ => {
                let typed = event.typed_text().map(str::to_lowercase);
                let label = |i: &usize| self.items[*i].label.to_lowercase();
                let begins = |i: &usize| typed.as_ref().is_some_and(|typed| label(i).starts_with(typed));
                self.selected = after.clone().find(|i| enabled(i) && begins(i)).or(self.selected);
            }
        }
        Reply::Used
    }

    /// Works both by click and click, and by press, pull and let go.
    pub fn mouse(&mut self, event: &MouseEvent) -> Reply<T> {
        let hit = self.place.hit(event);
        let inside = |(col, _): &(i32, i32)| *col > 0 && *col < self.place.cells.cols - 1;
        let last = self.place.cells.rows - 1;
        let item = hit.filter(inside).filter(|(_, row)| (1..last).contains(row)).map(|(_, row)| self.top + row as usize - 1);
        let item = item.filter(|i| self.items.get(*i).is_some_and(|item| item.enabled));
        match event.kind {
            MouseKind::Down(_) if hit.is_none() => return Reply::Cancelled,
            MouseKind::Down(_) | MouseKind::Move if item.is_some() => (self.selected, self.armed) = (item, true),
            MouseKind::Wheel { y, .. } if y != 0.0 && self.place.cells.rows < self.items.len() as i32 + 2 => {
                let count = self.items.len() as i32;
                let steps = (1..=count).map(|step| self.selected.map_or(0, |at| at as i32) - step * y.signum() as i32);
                let next = steps.take_while(|at| (0..count).contains(at)).find(|at| self.items[*at as usize].enabled);
                self.selected = next.map(|at| at as usize).or(self.selected);
            }
            MouseKind::Up(MouseButton::Left | MouseButton::Right) if self.armed => return self.command(item),
            _ => {}
        }
        Reply::Used
    }

    /// With its top left corner at a cell, or as close to it as the clip allows.
    pub fn draw(&mut self, screen: &mut Screen, theme: &Theme, col: i32, row: i32) {
        let widest = |text: &dyn Fn(&MenuItem<T>) -> usize| self.items.iter().map(text).max().unwrap_or(0) as i32;
        let label = widest(&|item| item.label.chars().count());
        let shortcut = widest(&|item| item.shortcut.map_or(0, |s| s.to_string().chars().count()));
        let gap = if shortcut > 0 { 2 } else { 0 };
        let (cols, rows) = (2 + 3 + label + gap + shortcut + 1, 2 + self.items.len() as i32);
        let seen = screen.clip_cells();
        let rows = rows.min(seen.rows.max(3));
        let (col, row) = (col.min(seen.right() - cols).max(seen.col), row.min(seen.bottom() - rows).max(seen.row));
        let lines = (rows - 2).max(0) as usize;
        let at = self.selected.unwrap_or(0);
        self.top = self.top.min(at).max((at + 1).saturating_sub(lines)).min(self.items.len().saturating_sub(lines));
        let cells = Cells::new(col, row, cols, rows);
        self.place = Place::new(screen, cells);
        screen.fill_cells(cells, ' ', theme.text, theme.panel);
        screen.frame(cells, Border::Single, None, theme.dim, theme.panel);
        if self.top > 0 {
            screen.put(cells.right() - 3, cells.row, '↑', theme.text, theme.panel);
        }
        if self.top + lines < self.items.len() {
            screen.put(cells.right() - 3, cells.bottom() - 1, '↓', theme.text, theme.panel);
        }
        for (i, item) in self.items.iter().enumerate().skip(self.top).take(lines) {
            let row = cells.row + 1 + (i - self.top) as i32;
            if item.command.is_none() {
                screen.rule_h(cells.col, row, cells.cols, Border::Single, theme.dim, theme.panel);
                continue;
            }
            let (fg, dim, bg) = match (self.selected == Some(i), item.enabled) {
                (true, _) => (theme.on_accent, theme.on_accent, theme.accent),
                (_, true) => (theme.text, theme.dim, theme.panel),
                _ => (theme.faint, theme.faint, theme.panel),
            };
            screen.fill_cells(Cells::new(cells.col + 1, row, cells.cols - 2, 1), ' ', fg, bg);
            if item.checked {
                screen.put(cells.col + 2, row, '✓', fg, bg);
            }
            screen.print(cells.col + 4, row, &item.label, fg, bg);
            if let Some(shortcut) = item.shortcut {
                screen.print_right(cells.right() - 2, row, &shortcut.to_string(), dim, bg);
            }
        }
    }

    fn command(&self, index: Option<usize>) -> Reply<T> {
        let command = index.and_then(|i| self.items.get(i)).filter(|item| item.enabled).and_then(|item| item.command.clone());
        command.map_or(Reply::Used, Reply::Chosen)
    }
}
