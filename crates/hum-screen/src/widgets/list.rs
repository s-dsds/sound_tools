//! A list to choose from, which scrolls, and in which typing finds an item.

use super::{Place, Reply, ScrollBar};
use crate::input::{Key, KeyEvent, Mods, MouseButton, MouseEvent, MouseKind};
use crate::text::fit;
use crate::{Align, Cells, Screen, Theme};

/// Cells that a part of a detail is worth showing in.
const LEAST: i32 = 8;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ListItem {
    pub text: String,
    /// Shown at the right end, dim: a length, a number, a kind.
    pub detail: String,
}

impl ListItem {
    pub fn new(text: impl Into<String>, detail: impl Into<String>) -> Self {
        Self { text: text.into(), detail: detail.into() }
    }
}

impl<T: Into<String>> From<T> for ListItem {
    fn from(text: T) -> Self {
        Self::new(text, "")
    }
}

#[derive(Clone, Debug)]
pub struct List {
    items: Vec<ListItem>,
    selected: usize,
    typed: String,
    bar: ScrollBar,
    /// The selection moved by a key: the next drawing scrolls to it.
    reveal: bool,
    place: Place,
}

impl List {
    pub fn new<T: Into<ListItem>>(items: impl IntoIterator<Item = T>) -> Self {
        let mut list = Self {
            items: Vec::new(),
            selected: 0,
            typed: String::new(),
            bar: ScrollBar::vertical(0, 1),
            reveal: true,
            place: Place::default(),
        };
        list.set_items(items);
        list
    }

    /// Other items. The selection stays at its row, as far as there is one.
    pub fn set_items<T: Into<ListItem>>(&mut self, items: impl IntoIterator<Item = T>) {
        self.items = items.into_iter().map(Into::into).collect();
        self.typed.clear();
        self.select(self.selected);
    }

    pub fn items(&self) -> &[ListItem] {
        &self.items
    }

    /// None if the list is empty.
    pub fn selected(&self) -> Option<usize> {
        (self.selected < self.items.len()).then_some(self.selected)
    }

    pub fn select(&mut self, index: usize) {
        self.selected = index.min(self.items.len().saturating_sub(1));
        self.reveal = true;
    }

    /// What has been typed to find an item.
    pub fn typed(&self) -> &str {
        &self.typed
    }

    /// Arrows, pages, Home and End move, Enter chooses, letters find, Escape first forgets the letters.
    pub fn key(&mut self, event: &KeyEvent) -> Reply<usize> {
        if !event.down {
            return Reply::Ignored;
        }
        if let Some(text) = event.typed_text() {
            // The space bar plays the song unless a search has begun.
            return if self.typed.is_empty() && text == " " { Reply::Ignored } else { self.find(text) };
        }
        if event.mods != Mods::NONE {
            return Reply::Ignored;
        }
        let page = (self.place.cells.rows - 1).max(1) as usize;
        let to = match event.key {
            Key::Up => self.selected.saturating_sub(1),
            Key::Down => self.selected + 1,
            Key::PageUp => self.selected.saturating_sub(page),
            Key::PageDown => self.selected + page,
            Key::Home => 0,
            Key::End => usize::MAX,
            Key::Enter => return self.selected().map_or(Reply::Used, Reply::Chosen),
            Key::Backspace if !self.typed.is_empty() => {
                self.typed.pop();
                return Reply::Used;
            }
            Key::Esc if !self.typed.is_empty() => {
                self.typed.clear();
                return Reply::Used;
            }
            Key::Esc => return Reply::Cancelled,
            _ => return Reply::Ignored,
        };
        self.typed.clear();
        self.go(to)
    }

    /// A click selects, a double click chooses, the wheel scrolls.
    pub fn mouse(&mut self, event: &MouseEvent) -> Reply<usize> {
        if self.bar.is_needed() && self.bar.mouse(event) != Reply::Ignored {
            self.reveal = false;
            return Reply::Used;
        }
        let Some((_, row)) = self.place.hit(event) else {
            return Reply::Ignored;
        };
        match event.kind {
            MouseKind::Down(MouseButton::Left) => {
                let index = self.bar.position() + row as usize;
                if index >= self.items.len() {
                    return Reply::Used;
                }
                self.typed.clear();
                let reply = self.go(index);
                if event.clicks > 1 { Reply::Chosen(index) } else { reply }
            }
            MouseKind::Wheel { y, .. } => {
                let rows = (-y * super::scroll::WHEEL).round() as isize;
                self.bar.set_position(self.bar.position().saturating_add_signed(rows));
                self.reveal = false;
                Reply::Used
            }
            _ => Reply::Ignored,
        }
    }

    pub fn draw(&mut self, screen: &mut Screen, theme: &Theme, cells: Cells, focused: bool) {
        self.place = Place::new(screen, cells);
        self.bar.set_range(self.items.len(), cells.rows.max(0) as usize);
        if std::mem::take(&mut self.reveal) {
            self.bar.reveal(self.selected);
        }
        let mut rows = cells;
        if self.bar.is_needed() {
            let (left, bar) = cells.split_right(1);
            self.bar.draw(screen, theme, bar, focused);
            rows = left;
        }
        for i in 0..rows.rows {
            let line = rows.line(i);
            let index = self.bar.position() + i as usize;
            let Some(item) = self.items.get(index) else {
                screen.fill_cells(line, ' ', theme.text, theme.panel);
                continue;
            };
            let (fg, dim, bg) = match (index == self.selected, focused) {
                (true, true) => (theme.on_accent, theme.on_accent, theme.accent),
                (true, false) => (theme.text, theme.dim, theme.raised),
                _ => (theme.text, theme.dim, theme.panel),
            };
            let wanted = item.detail.chars().count() as i32;
            let left = line.cols - item.text.chars().count() as i32 - 1;
            // A short detail keeps its place. Of a long one a part is shown where the name leaves enough for it.
            let (text, detail) = if wanted <= left.max(line.cols / 3) {
                (fit(&item.text, line.cols - wanted - i32::from(wanted > 0)), item.detail.clone())
            } else if left >= LEAST {
                (item.text.clone(), fit(&item.detail, left))
            } else {
                (fit(&item.text, line.cols), String::new())
            };
            screen.print_in(line, Align::Right, &detail, dim, bg);
            screen.print(line.col, line.row, &text, fg, bg);
        }
    }

    fn go(&mut self, to: usize) -> Reply<usize> {
        let before = self.selected;
        self.select(to);
        if self.selected == before { Reply::Used } else { Reply::Changed(self.selected) }
    }

    /// Adds to what was typed if that still finds something: an item that begins with it before one
    /// that has it inside.
    fn find(&mut self, text: &str) -> Reply<usize> {
        let typed = format!("{}{}", self.typed, text.to_lowercase());
        let names: Vec<String> = self.items.iter().map(|item| item.text.to_lowercase()).collect();
        let begins = names.iter().position(|name| name.starts_with(&typed));
        match begins.or_else(|| names.iter().position(|name| name.contains(&typed))) {
            Some(index) => {
                self.typed = typed;
                self.go(index)
            }
            None => Reply::Used,
        }
    }
}
