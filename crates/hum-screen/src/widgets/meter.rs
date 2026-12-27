//! A level meter: rises at once, falls slowly, holds the peak, remembers clipping.

use super::{Place, Reply};
use crate::input::{MouseButton, MouseEvent, MouseKind};
use crate::{Cells, Color, Rect, Screen, Theme};

/// The scale, in dB of full level.
const BOTTOM: f32 = -60.0;
const TOP: f32 = 6.0;
/// Above this it is getting loud.
const LOUD: f32 = -6.0;
/// dB a second.
const FALL: f32 = 26.0;
/// Seconds the peak stands still.
const HOLD: f32 = 1.5;

#[derive(Clone, Copy, Debug)]
pub struct Meter {
    level: f32,
    peak: f32,
    held: f32,
    clipped: bool,
    place: Place,
}

impl Default for Meter {
    fn default() -> Self {
        Self::new()
    }
}

impl Meter {
    pub fn new() -> Self {
        Self { level: BOTTOM, peak: BOTTOM, held: 0.0, clipped: false, place: Place::default() }
    }

    /// The highest sample since the last call, 1 for full level, and how many seconds ago that was.
    pub fn feed(&mut self, highest: f32, seconds: f32) {
        let db = (20.0 * highest.abs().log10()).max(BOTTOM);
        self.level = (self.level - FALL * seconds).max(db);
        self.held += seconds;
        if self.held > HOLD {
            self.peak = (self.peak - FALL * (self.held - HOLD).min(seconds)).max(BOTTOM);
        }
        if db >= self.peak {
            (self.peak, self.held) = (db, 0.0);
        }
        self.clipped |= highest.abs() > 1.0;
    }

    pub fn level_db(&self) -> f32 {
        self.level
    }

    pub fn peak_db(&self) -> f32 {
        self.peak
    }

    /// It went over full level since the last [`Meter::reset`].
    pub fn clipped(&self) -> bool {
        self.clipped
    }

    pub fn reset(&mut self) {
        self.clipped = false;
    }

    /// A click takes the mark for clipping away.
    pub fn mouse(&mut self, event: &MouseEvent) -> Reply<()> {
        if event.kind != MouseKind::Down(MouseButton::Left) || self.place.hit(event).is_none() {
            return Reply::Ignored;
        }
        self.reset();
        Reply::Used
    }

    /// Runs along the longer side of the cells.
    pub fn draw(&mut self, screen: &mut Screen, theme: &Theme, cells: Cells) {
        self.place = Place::new(screen, cells);
        let area = self.place.area();
        screen.fill_rect(area, theme.panel);
        let upright = area.h > area.w;
        // A dark edge across, so that meters side by side stay apart.
        let (length, across) = if upright { (area.h, area.w) } else { (area.w, area.h) };
        let edge = across / 4;
        let mark = 4;
        let bar = (length - mark - 1).max(0);
        let mut part = |from: i32, to: i32, color: Color| {
            let (size, thick) = (to - from, across - 2 * edge);
            screen.fill_rect(match upright {
                true => Rect::new(area.x + edge, area.bottom() - to, thick, size),
                false => Rect::new(area.x + from, area.y + edge, size, thick),
            }, color);
        };
        let at = |db: f32| ((db - BOTTOM) / (TOP - BOTTOM) * bar as f32).round().clamp(0.0, bar as f32) as i32;
        part(0, bar, theme.raised);
        let level = at(self.level);
        for (from, to, color) in [(BOTTOM, LOUD, theme.audio), (LOUD, 0.0, theme.accent), (0.0, TOP, theme.record)] {
            part(at(from), at(to).min(level).max(at(from)), color);
        }
        if self.peak > BOTTOM {
            let color = if self.peak > 0.0 { theme.record } else if self.peak > LOUD { theme.accent } else { theme.audio };
            part((at(self.peak) - 1).max(0), at(self.peak), color);
        }
        part(length - mark, length, if self.clipped { theme.record } else { theme.raised });
    }
}
