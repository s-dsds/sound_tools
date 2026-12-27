//! A line of short texts at the edge of the screen.

use crate::text::fit;
use crate::{Cells, Color, Screen, Theme};

/// A piece of text in one colour.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Span {
    pub text: String,
    pub color: Color,
}

impl Span {
    pub fn new(text: impl Into<String>, color: Color) -> Self {
        Self { text: text.into(), color }
    }
}

/// Has no state of its own to be asked for: fill it anew for every drawing.
#[derive(Clone, Debug, Default)]
pub struct StatusLine {
    pub left: Vec<Span>,
    pub right: Vec<Span>,
}

impl StatusLine {
    /// The right side is always whole; the left one is cut before it.
    pub fn draw(&self, screen: &mut Screen, theme: &Theme, cells: Cells) {
        screen.fill_cells(cells, ' ', theme.text, theme.panel);
        let width: i32 = self.right.iter().map(|span| span.text.chars().count() as i32 + 3).sum();
        let right = (cells.right() - 1 - (width - 3).max(0)).max(cells.col);
        print(screen, theme, right, cells.right(), cells.row, &self.right);
        print(screen, theme, cells.col + 1, right - 1, cells.row, &self.left);
    }
}

fn print(screen: &mut Screen, theme: &Theme, from: i32, end: i32, row: i32, spans: &[Span]) {
    let mut col = from;
    for (i, span) in spans.iter().enumerate() {
        if i > 0 && col + 3 < end {
            screen.put(col + 1, row, '│', theme.grid, theme.panel);
        }
        col += if i > 0 { 3 } else { 0 };
        if col >= end {
            return;
        }
        col = screen.print(col, row, &fit(&span.text, end - col), span.color, theme.panel);
    }
}
