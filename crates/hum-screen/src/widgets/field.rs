//! A text field of one line.

use super::{Clipboard, Place, Reply};
use crate::input::{Key, KeyEvent, Mods, MouseButton, MouseEvent, MouseKind};
use crate::{Cells, Color, Screen, Theme};
use std::ops::Range;

#[derive(Clone, Debug, Default)]
pub struct TextField {
    text: Vec<char>,
    cursor: usize,
    /// The other end of the selection.
    anchor: usize,
    limit: Option<usize>,
    /// The first character that is shown.
    scroll: usize,
    dragging: bool,
    place: Place,
}

impl TextField {
    /// The cursor is at the end.
    pub fn new(text: &str) -> Self {
        let mut field = Self::default();
        field.set_text(text);
        field
    }

    /// No more characters than this.
    pub fn with_limit(self, limit: usize) -> Self {
        Self { limit: Some(limit), ..self }
    }

    pub fn text(&self) -> String {
        self.text.iter().collect()
    }

    pub fn set_text(&mut self, text: &str) {
        self.text = text.chars().map(plain).collect();
        self.go(self.text.len(), false);
    }

    pub fn select_all(&mut self) {
        (self.anchor, self.cursor) = (0, self.text.len());
    }

    /// The selected text; empty if there is none.
    pub fn selected(&self) -> String {
        self.text[self.selection()].iter().collect()
    }

    fn selection(&self) -> Range<usize> {
        self.anchor.min(self.cursor)..self.anchor.max(self.cursor)
    }

    /// Enter gives `Chosen`, Escape `Cancelled`.
    pub fn key(&mut self, event: &KeyEvent, clipboard: &mut dyn Clipboard) -> Reply<()> {
        if !event.down {
            return Reply::Ignored;
        }
        if let Some(text) = event.typed_text() {
            return self.insert(text);
        }
        let Mods { ctrl, shift, alt, meta } = event.mods;
        if alt || meta {
            return Reply::Ignored;
        }
        let (at, end) = (self.cursor, self.text.len());
        match event.key {
            Key::Enter => return Reply::Chosen(()),
            Key::Esc => return Reply::Cancelled,
            Key::Left if !shift && !self.selection().is_empty() => self.go(self.selection().start, false),
            Key::Right if !shift && !self.selection().is_empty() => self.go(self.selection().end, false),
            Key::Left if ctrl => self.go(self.word_before(at), shift),
            Key::Right if ctrl => self.go(self.word_after(at), shift),
            Key::Left => self.go(at.saturating_sub(1), shift),
            Key::Right => self.go((at + 1).min(end), shift),
            Key::Home => self.go(0, shift),
            Key::End => self.go(end, shift),
            Key::Backspace if ctrl => return self.erase(self.word_before(at)..at),
            Key::Delete if ctrl => return self.erase(at..self.word_after(at)),
            Key::Backspace => return self.erase(at.saturating_sub(1)..at),
            Key::Delete => return self.erase(at..(at + 1).min(end)),
            Key::Char('a' | 'A') if ctrl => self.select_all(),
            Key::Char('c' | 'C') if ctrl => self.copy(clipboard),
            Key::Char('x' | 'X') if ctrl => {
                self.copy(clipboard);
                return self.erase(at..at);
            }
            Key::Char('v' | 'V') if ctrl => {
                let text = clipboard.paste().unwrap_or_default();
                return self.insert(&text);
            }
            _ => return Reply::Ignored,
        }
        Reply::Used
    }

    /// A click sets the cursor, dragging selects, a double click takes a word and a triple one all.
    pub fn mouse(&mut self, event: &MouseEvent) -> Reply<()> {
        let half = self.place.font.width() / 2;
        let col = (event.x - self.place.area().x + half).div_euclid(self.place.font.width());
        let at = (self.scroll as i32 + col).clamp(0, self.text.len() as i32) as usize;
        match event.kind {
            MouseKind::Down(MouseButton::Left) if self.place.hit(event).is_some() => {
                self.dragging = event.clicks < 2;
                match event.clicks {
                    0 | 1 => self.go(at, event.mods.shift),
                    2 => {
                        self.anchor = self.word_before((at + 1).min(self.text.len()));
                        self.cursor = self.word_end(self.anchor);
                    }
                    _ => self.select_all(),
                }
            }
            MouseKind::Move if self.dragging => self.go(at, true),
            MouseKind::Up(MouseButton::Left) if self.dragging => self.dragging = false,
            _ => return Reply::Ignored,
        }
        Reply::Used
    }

    pub fn draw(&mut self, screen: &mut Screen, theme: &Theme, cells: Cells, focused: bool) {
        let cells = cells.line(0);
        self.place = Place::new(screen, cells);
        let width = cells.cols.max(1) as usize;
        // One more than the text: the cursor stands behind it.
        let furthest = (self.text.len() + 1).saturating_sub(width);
        self.scroll = self.scroll.min(furthest).min(self.cursor).max((self.cursor + 1).saturating_sub(width));
        let selection = self.selection();
        for i in 0..width {
            let at = self.scroll + i;
            let (fg, bg): (Color, Color) = match focused {
                true if at == self.cursor => (theme.on_accent, theme.accent),
                true if selection.contains(&at) => (theme.text, theme.raised.mix(theme.accent, 0.35)),
                _ => (theme.text, theme.raised),
            };
            screen.put(cells.col + i as i32, cells.row, self.text.get(at).copied().unwrap_or(' '), fg, bg);
        }
    }

    fn go(&mut self, to: usize, select: bool) {
        self.cursor = to;
        if !select {
            self.anchor = to;
        }
    }

    /// Puts text in the place of the selection.
    fn insert(&mut self, text: &str) -> Reply<()> {
        let selection = self.selection();
        let room = self.limit.map_or(usize::MAX, |limit| limit.saturating_sub(self.text.len() - selection.len()));
        let new: Vec<char> = text.chars().map(plain).take(room).collect();
        if new.is_empty() {
            return Reply::Used;
        }
        let after = selection.start + new.len();
        self.text.splice(selection, new);
        self.go(after, false);
        Reply::Changed(())
    }

    /// Takes the selection out, or this range if there is none.
    fn erase(&mut self, range: Range<usize>) -> Reply<()> {
        let range = if self.selection().is_empty() { range } else { self.selection() };
        if range.is_empty() {
            return Reply::Used;
        }
        self.go(range.start, false);
        self.text.drain(range);
        Reply::Changed(())
    }

    fn copy(&self, clipboard: &mut dyn Clipboard) {
        if !self.selection().is_empty() {
            clipboard.copy(&self.selected());
        }
    }

    /// The beginning of the word that ends at or before a place.
    fn word_before(&self, at: usize) -> usize {
        let word = |i: &usize| self.text[*i].is_alphanumeric();
        let end = (0..at).rev().find(word).map_or(0, |i| i + 1);
        (0..end).rev().find(|i| !word(i)).map_or(0, |i| i + 1)
    }

    /// The beginning of the next word, or the end.
    fn word_after(&self, at: usize) -> usize {
        let end = self.word_end(at);
        (end..self.text.len()).find(|i| self.text[*i].is_alphanumeric()).unwrap_or(self.text.len())
    }

    fn word_end(&self, at: usize) -> usize {
        (at..self.text.len()).find(|i| !self.text[*i].is_alphanumeric()).unwrap_or(self.text.len())
    }
}

/// Line ends and tabs have no place in one line.
fn plain(ch: char) -> char {
    if ch.is_control() { ' ' } else { ch }
}
