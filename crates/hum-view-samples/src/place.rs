//! Where one is in the sound: the cursor, the selection and what is on screen.

use crate::scale::Scale;
use std::ops::Range;

/// Selections that can be gone back to.
const EARLIER: usize = 20;

#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    pub cursor: usize,
    /// The other end of the selection; at the cursor when nothing is selected.
    pub anchor: usize,
    pub scale: Scale,
    earlier: Vec<Range<usize>>,
}

impl Default for Place {
    fn default() -> Self {
        Self { cursor: 0, anchor: 0, scale: Scale::whole(0, 1), earlier: Vec::new() }
    }
}

impl Place {
    /// At the start of a sound, with all of it on screen.
    pub fn new(frames: usize, width: i32) -> Self {
        Self { scale: Scale::whole(frames, width), ..Self::default() }
    }

    pub fn selection(&self) -> Option<Range<usize>> {
        (self.cursor != self.anchor).then(|| self.cursor.min(self.anchor)..self.cursor.max(self.anchor))
    }

    /// The song may have changed behind the view's back: everything is inside the sound afterwards.
    pub fn settle(&mut self, frames: usize) {
        self.cursor = self.cursor.min(frames);
        self.anchor = self.anchor.min(frames);
        self.scale = self.scale.settled(frames);
    }

    /// Moves the cursor; with `select` the other end stays where it is.
    pub fn go(&mut self, to: usize, select: bool, frames: usize) {
        if !select {
            self.remember();
        }
        self.cursor = to.min(frames);
        if !select {
            self.anchor = self.cursor;
        }
        self.scale = self.scale.revealed(self.cursor, frames);
    }

    /// Selects without moving the screen, unless nothing of it can be seen.
    pub fn select(&mut self, range: Range<usize>, frames: usize) {
        self.remember();
        (self.anchor, self.cursor) = (range.start.min(frames), range.end.min(frames));
        let screen = self.scale.first..self.scale.first + self.scale.span();
        if range.start as f64 >= screen.end || (range.end as f64) <= screen.start {
            self.scale = self.scale.revealed(range.start, frames);
        }
    }

    pub fn deselect(&mut self) {
        self.remember();
        self.anchor = self.cursor;
    }

    fn remember(&mut self) {
        if let Some(range) = self.selection().filter(|range| self.earlier.last() != Some(range)) {
            self.earlier.push(range);
            if self.earlier.len() > EARLIER {
                self.earlier.remove(0);
            }
        }
    }

    /// Puts a range where [`back`](Self::back) finds it, without selecting it.
    pub fn note(&mut self, range: Range<usize>) {
        if !range.is_empty() {
            self.earlier.push(range);
        }
    }

    /// The selection before this one. False if there is none.
    pub fn back(&mut self, frames: usize) -> bool {
        let now = self.selection();
        while let Some(range) = self.earlier.pop() {
            let range = range.start.min(frames)..range.end.min(frames);
            if !range.is_empty() && Some(&range) != now.as_ref() {
                (self.anchor, self.cursor) = (range.start, range.end);
                self.scale = self.scale.revealed(range.start, frames);
                return true;
            }
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn moving_lets_go_of_the_selection_and_selecting_keeps_the_other_end() {
        let mut place = Place::new(1000, 100);
        place.go(300, false, 1000);
        place.go(500, true, 1000);
        assert_eq!(place.selection(), Some(300..500));
        place.go(100, true, 1000);
        assert_eq!(place.selection(), Some(100..300));
        place.go(5000, false, 1000);
        assert_eq!((place.selection(), place.cursor), (None, 1000));
    }

    #[test]
    fn earlier_selections_come_back_one_after_the_other() {
        let mut place = Place::new(1000, 100);
        place.select(10..20, 1000);
        place.select(30..40, 1000);
        place.deselect();
        assert!(place.back(1000));
        assert_eq!(place.selection(), Some(30..40));
        assert!(place.back(1000));
        assert_eq!(place.selection(), Some(10..20));
        assert!(!place.back(1000));
        assert_eq!(place.selection(), Some(10..20), "the last one stays");
    }

    #[test]
    fn a_sound_that_became_shorter_takes_the_cursor_along() {
        let mut place = Place::new(1000, 100);
        place.select(400..900, 1000);
        place.settle(500);
        assert_eq!(place.selection(), Some(400..500));
        place.settle(0);
        assert_eq!((place.selection(), place.cursor), (None, 0));
    }
}
