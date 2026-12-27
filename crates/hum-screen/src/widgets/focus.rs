//! Which one of a group of widgets gets the keys.

use crate::input::{Key, KeyEvent, Mods};

/// Counts from 0 to the number of widgets, with Tab and Shift+Tab.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Focus {
    at: usize,
    count: usize,
}

impl Focus {
    pub fn new(count: usize) -> Self {
        Self { at: 0, count }
    }

    pub fn at(&self) -> usize {
        self.at
    }

    pub fn is(&self, index: usize) -> bool {
        self.at == index
    }

    pub fn set(&mut self, index: usize) {
        self.at = index.min(self.count.saturating_sub(1));
    }

    pub fn set_count(&mut self, count: usize) {
        self.count = count;
        self.set(self.at);
    }

    pub fn next(&mut self) {
        self.at = if self.at + 1 < self.count { self.at + 1 } else { 0 };
    }

    pub fn previous(&mut self) {
        self.at = if self.at > 0 { self.at - 1 } else { self.count.saturating_sub(1) };
    }

    /// True if the key moved the focus. Ask it after the widget itself has ignored the key.
    pub fn key(&mut self, event: &KeyEvent) -> bool {
        match (event.down, event.key, event.mods) {
            (true, Key::Tab, Mods::NONE) => self.next(),
            (true, Key::Tab, Mods::SHIFT) => self.previous(),
            _ => return false,
        }
        true
    }
}
