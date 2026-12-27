//! Names side by side, of which one is open.

use super::{Place, Reply};
use crate::input::{Key, KeyEvent, Mods, MouseButton, MouseEvent, MouseKind};
use crate::{Cells, Screen, Theme};

#[derive(Clone, Debug)]
pub struct Tabs {
    labels: Vec<String>,
    selected: usize,
    place: Place,
}

impl Tabs {
    pub fn new<T: Into<String>>(labels: impl IntoIterator<Item = T>) -> Self {
        Self { labels: labels.into_iter().map(Into::into).collect(), selected: 0, place: Place::default() }
    }

    pub fn selected(&self) -> usize {
        self.selected
    }

    pub fn select(&mut self, index: usize) {
        self.selected = index.min(self.labels.len().saturating_sub(1));
    }

    pub fn key(&mut self, event: &KeyEvent) -> Reply<usize> {
        if !event.down || event.mods != Mods::NONE {
            return Reply::Ignored;
        }
        match event.key {
            Key::Left => self.go(self.selected.saturating_sub(1)),
            Key::Right => self.go(self.selected + 1),
            Key::Home => self.go(0),
            Key::End => self.go(usize::MAX),
            _ => Reply::Ignored,
        }
    }

    pub fn mouse(&mut self, event: &MouseEvent) -> Reply<usize> {
        let hit = self.place.hit(event).filter(|_| event.kind == MouseKind::Down(MouseButton::Left));
        let index = hit.and_then(|(col, _)| self.starts().rposition(|start| start <= col).filter(|i| col < self.end(*i)));
        index.map_or(Reply::Ignored, |index| self.go(index))
    }

    pub fn draw(&mut self, screen: &mut Screen, theme: &Theme, cells: Cells, focused: bool) {
        let cells = cells.line(0);
        self.place = Place::new(screen, cells);
        screen.fill_cells(cells, ' ', theme.dim, theme.panel);
        screen.clipped(screen.rect_of(cells), |screen| {
            for (i, start) in self.starts().collect::<Vec<_>>().into_iter().enumerate() {
                let (fg, bg) = match (i == self.selected, focused) {
                    (true, true) => (theme.on_accent, theme.accent),
                    (true, false) => (theme.accent, theme.raised),
                    _ => (theme.dim, theme.panel),
                };
                let after = screen.print(cells.col + start, cells.row, &format!(" {} ", self.labels[i]), fg, bg);
                if i + 1 < self.labels.len() {
                    screen.put(after, cells.row, '│', theme.grid, theme.panel);
                }
            }
        });
    }

    /// The column each begins in. One column after each is for the line between them.
    fn starts(&self) -> impl DoubleEndedIterator<Item = i32> + ExactSizeIterator + '_ {
        (0..self.labels.len()).map(|i| self.labels[..i].iter().map(|label| label.chars().count() as i32 + 3).sum())
    }

    fn end(&self, index: usize) -> i32 {
        self.labels[..=index].iter().map(|label| label.chars().count() as i32 + 3).sum::<i32>() - 1
    }

    fn go(&mut self, to: usize) -> Reply<usize> {
        let before = self.selected;
        self.select(to);
        if self.selected == before { Reply::Used } else { Reply::Changed(self.selected) }
    }
}
