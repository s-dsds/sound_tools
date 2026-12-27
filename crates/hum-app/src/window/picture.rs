//! The latest frame, handed from the thread that draws it to the thread that shows it.

use hum_screen::Screen;
use std::ops::Range;

/// What the window shows, or is about to.
#[derive(Default)]
pub struct Picture {
    pub width: u32,
    pub height: u32,
    /// Window pixels for each pixel, in both directions.
    pub scale: u32,
    /// Red, green, blue, alpha, row by row from the top.
    pub pixels: Vec<u8>,
    news: News,
}

/// What of the picture is new since it was shown last.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum News {
    #[default]
    Nothing,
    /// These rows.
    Rows(Range<u32>),
    /// All of it, and perhaps its size.
    All,
}

impl Picture {
    /// Takes a frame over, as far as it is new. False if it is the same as before: then there is nothing to show.
    pub fn take(&mut self, screen: &Screen, scale: u32) -> bool {
        let (width, height, new) = (screen.width() as u32, screen.height() as u32, screen.pixels());
        if (self.width, self.height, self.scale) != (width, height, scale) {
            (self.width, self.height, self.scale) = (width, height, scale);
            self.pixels.clear();
            self.pixels.extend_from_slice(new);
            self.news = News::All;
            return true;
        }
        let stride = width.max(1) as usize * 4;
        let mut changed: Option<Range<u32>> = None;
        for (row, (old, new)) in (0..).zip(self.pixels.chunks_mut(stride).zip(new.chunks(stride))) {
            if *old != *new {
                old.copy_from_slice(new);
                changed = Some(changed.map_or(row, |rows| rows.start)..row + 1);
            }
        }
        let Some(rows) = changed else { return false };
        // Frames may follow each other faster than they are shown.
        self.news = match std::mem::take(&mut self.news) {
            News::Nothing => News::Rows(rows),
            News::Rows(before) => News::Rows(before.start.min(rows.start)..before.end.max(rows.end)),
            News::All => News::All,
        };
        true
    }

    pub fn news(&mut self) -> News {
        std::mem::take(&mut self.news)
    }

    /// The bytes of some rows.
    pub fn rows(&self, rows: Range<u32>) -> &[u8] {
        let stride = self.width as usize * 4;
        &self.pixels[rows.start as usize * stride..rows.end as usize * stride]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hum_screen::Color;

    #[test]
    fn only_the_rows_that_changed_are_new() {
        let (mut picture, mut screen) = (Picture::default(), Screen::new(40, 30));
        assert!(picture.take(&screen, 1));
        assert_eq!(picture.news(), News::All);
        assert!(!picture.take(&screen, 1), "the same again");
        assert_eq!(picture.news(), News::Nothing);
        screen.pixel(5, 10, Color::WHITE);
        screen.pixel(39, 12, Color::WHITE);
        assert!(picture.take(&screen, 1));
        assert_eq!(picture.news(), News::Rows(10..13));
        assert_eq!(picture.pixels, screen.pixels());
        assert_eq!(picture.rows(10..11)[20..24], [255; 4]);
    }

    #[test]
    fn what_was_not_shown_yet_is_still_new_after_another_frame() {
        let (mut picture, mut screen) = (Picture::default(), Screen::new(40, 30));
        picture.take(&screen, 1);
        picture.news();
        screen.pixel(0, 20, Color::WHITE);
        picture.take(&screen, 1);
        screen.pixel(0, 4, Color::WHITE);
        picture.take(&screen, 1);
        assert_eq!(picture.news(), News::Rows(4..21));
    }

    #[test]
    fn another_size_or_scale_is_a_new_picture() {
        let mut picture = Picture::default();
        picture.take(&Screen::new(40, 30), 1);
        picture.news();
        assert!(picture.take(&Screen::new(30, 40), 1));
        assert_eq!((picture.news(), picture.width, picture.height), (News::All, 30, 40));
        assert!(picture.take(&Screen::new(30, 40), 2));
        assert_eq!((picture.news(), picture.scale), (News::All, 2));
        assert!(picture.take(&Screen::new(0, 0), 2));
        assert_eq!(picture.pixels.len(), 0);
    }
}
