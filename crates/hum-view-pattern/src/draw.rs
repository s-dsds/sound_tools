//! The picture as a whole: what goes where, how far it is scrolled, and which row plays.

use crate::layout::{in_font, Grid, Layout};
use crate::playing::{ahead, row_now};
use crate::rows::{Marks, RowPainter};
use crate::PatternView;
use hum_screen::widgets::ScrollBar;
use hum_screen::{Align, Cells, Color, Font, Screen};
use hum_song::{MachineId, Pattern, Song};
use hum_ui::Ctx;
use std::ops::Range;

/// Where things were drawn last, for the mouse, and what meters showed.
#[derive(Default)]
pub struct Places {
    /// The screen's own font.
    pub font: Font,
    pub header: Vec<(Cells, Spot)>,
    pub bar: Option<ScrollBar>,
    pub levels: Vec<(MachineId, f32)>,
}

/// A word of the header that can be clicked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Spot {
    Pattern,
    Rows,
    RowsPerBeat,
}

/// Lines above the rows: names of tracks, instruments, names of columns (perhaps in two lines), meters.
fn heads_of(tall: bool) -> i32 {
    if tall { 5 } else { 4 }
}

impl PatternView {
    pub(crate) fn paint(&mut self, ctx: &mut Ctx, screen: &mut Screen, area: Cells) {
        self.ring_out(ctx);
        self.follow_lane(ctx);
        self.places.font = screen.font();
        let (header, body) = area.split_top(1);
        let (body, info) = body.split_bottom(1);
        self.draw_header(ctx, screen, header);
        let song = ctx.song().clone();
        let pattern = self.pattern.and_then(|id| song.pattern(id));
        match pattern {
            Some(pattern) => self.draw_pattern(ctx, screen, body, &song, pattern),
            None => {
                self.grid = Grid::default();
                self.places.bar = None;
                let middle = body.line(body.rows / 2);
                screen.print_in(middle, Align::Center, "This song has no pattern. Enter makes the first one.", ctx.theme.dim, Color::NONE);
                if song.instruments.is_empty() {
                    let below = body.line((body.rows / 2 + 1).min(body.rows - 1));
                    let text = "Nor a machine that plays: F4 shows the machines, Insert adds one there.";
                    screen.print_in(below, Align::Center, text, ctx.theme.dim, Color::NONE);
                }
            }
        }
        self.draw_info(ctx, screen, info, pattern);
        let cursor = self.cursor_cell(screen);
        self.draw_popup(ctx, screen, cursor);
    }

    fn draw_pattern(&mut self, ctx: &mut Ctx, screen: &mut Screen, body: Cells, song: &Song, pattern: &Pattern) {
        let layout = Layout::of(song, pattern, |target| self.graphs.contains(&(pattern.id, target)));
        let (own, other) = self.split(song, pattern, &layout, body);
        let status = ctx.link().status();
        let playing = row_now(song, &status, pattern.id, self.lane.or(ctx.session.lane));
        let play_row = playing.map(|row| row as u32);

        let (left, bar) = own.split_right(1);
        // Two patterns side by side have their rows at the same height.
        let second = self.beside.and_then(|id| song.pattern(id));
        let tall = layout.tall || second.is_some_and(|second| Layout::of(song, second, |_| false).tall);
        let (heads, rows) = left.split_top(heads_of(tall));
        let font = if self.small { Font::Dense } else { screen.font() };
        let mut grid = Grid { layout, font, heads, cells: in_font(screen, rows, font), numbers: numbers(pattern), ..Grid::default() };
        (grid.top, grid.left) = (self.grid.top, self.grid.left);
        let follows = ctx.session.follow && play_row.is_some() && !self.stays(ctx);
        // What the wheel or a click has set holds until a key moves the cursor, or the playing row takes over.
        self.loose &= !follows;
        if self.loose {
            grid.keep_inside(pattern.rows);
        } else {
            match play_row.filter(|_| follows) {
                Some(row) => grid.scroll_to(i64::from(row), pattern.rows, true),
                None => grid.scroll_to(i64::from(self.cursor.row), pattern.rows, false),
            }
            grid.left = grid.layout.reveal(grid.left, grid.room(), &self.cursor);
        }

        let bar_rows = u32::from(song.lpb_of(pattern)) * u32::from(song.beats_per_bar.max(1));
        let marks = Marks {
            cursor: Some(self.cursor),
            block: self.mark.map(crate::block_edit::sorted),
            play: play_row,
            beat: u32::from(song.lpb_of(pattern)),
            bar: bar_rows,
            read_only: false,
        };
        let top = grid.top;
        let rows = pattern.rows;
        let own_row = |line: i32| u32::try_from(top + i64::from(line)).ok().filter(|row| *row < rows).map(|row| row..row + 1);
        RowPainter::new(ctx.theme, pattern, &grid, marks).paint(screen, own_row);
        self.draw_graphs(ctx.theme, screen, pattern, &grid);
        self.draw_heads(ctx, screen, song, pattern, &grid);
        draw_lines(screen, ctx.theme.grid, &grid);
        self.draw_drop(ctx.theme, screen, pattern, &grid);

        let bar_widget = self.places.bar.get_or_insert_with(|| ScrollBar::vertical(0, 1));
        bar_widget.set_range(rows as usize, grid.cells.rows.max(0) as usize);
        bar_widget.set_position(grid.top.max(0) as usize);
        if bar_widget.is_needed() {
            bar_widget.draw(screen, ctx.theme, bar.split_top(heads_of(tall)).1, false);
        }
        if let Some((other, second)) = other.and_then(|cells| Some((cells, song.pattern(self.beside?)?))) {
            self.draw_beside(ctx, screen, other, song, pattern, second, &grid);
        }
        self.grid = grid;
    }

    /// The room for this pattern, and for the one beside it.
    fn split(&self, song: &Song, pattern: &Pattern, layout: &Layout, body: Cells) -> (Cells, Option<Cells>) {
        let Some(second) = self.beside.and_then(|id| song.pattern(id)) else { return (body, None) };
        let wants = layout.width + numbers(pattern) + 1;
        let other_wants = Layout::of(song, second, |_| false).width + numbers(second) + 1;
        // The second one gets what it needs if both fit, else no more than two fifths unless the first leaves it.
        let least = other_wants.min(body.cols * 2 / 5);
        let own = wants.min(body.cols - least);
        let (own, other) = body.split_left(own);
        (own, Some(other.split_left(other_wants).0))
    }

    /// The second pattern, row for row with this one as they are heard together. It repeats if it is shorter.
    fn draw_beside(
        &mut self, ctx: &mut Ctx, screen: &mut Screen, cells: Cells, song: &Song, first: &Pattern, second: &Pattern, own: &Grid,
    ) {
        let theme = ctx.theme;
        let (heads, rows) = cells.split_top(own.heads.rows);
        let layout = Layout::of(song, second, |_| false);
        let grid =
            Grid { layout, font: own.font, heads, cells: in_font(screen, rows, own.font), numbers: numbers(second), ..Grid::default() };
        let lpb = (f64::from(song.lpb_of(first)), f64::from(song.lpb_of(second)));
        let shift = self.shift(ctx, first, second);
        // The rows of the second pattern that sound during a row of the first one.
        let during = |line: i32| -> Option<Range<u32>> {
            let row = own.top + i64::from(line);
            if row < 0 || row >= i64::from(first.rows) {
                return None;
            }
            let start = (row as f64 / lpb.0 + shift) * lpb.1;
            let end = ((row + 1) as f64 / lpb.0 + shift) * lpb.1;
            let (start, end) = ((start - 1e-6).ceil() as i64, (end - 1e-6).ceil() as i64);
            let row = start.rem_euclid(i64::from(second.rows.max(1))) as u32;
            (start < end).then(|| row..(row + (end - start) as u32).min(second.rows))
        };
        let beat = u32::from(song.lpb_of(second));
        let bar = beat * u32::from(song.beats_per_bar.max(1));
        let marks = Marks { cursor: None, block: None, play: None, beat, bar, read_only: true };
        RowPainter::new(theme, second, &grid, marks).paint(screen, during);
        crate::heads::draw_quiet_heads(theme, screen, song, second, &grid);
        draw_lines(screen, theme.grid, &grid);
        let index = song.patterns.iter().position(|pattern| pattern.id == second.id).unwrap_or(0);
        screen.print(cells.col + 1, cells.row, &format!("{index:02X}"), theme.dim, Color::NONE);
        // Its name stands in the header above it, if that has room there.
        if cells.col > self.header_end() {
            let room = Cells::new(cells.col + 1, cells.row - 1, cells.cols - 1, 1);
            screen.print_in(room, Align::Left, &format!("Beside {}", second.name), theme.dim, theme.panel);
        }
        let edge = screen.rect_of(cells);
        screen.vline(edge.x - 1, edge.y, edge.h, theme.dim);
    }

    /// The first free column of the header.
    pub(crate) fn header_end(&self) -> i32 {
        self.places.header.last().map_or(0, |(cells, _)| cells.right() + 2)
    }

    /// `ahead`, worked out again only when the song or the choice changed.
    fn shift(&mut self, ctx: &Ctx, first: &Pattern, second: &Pattern) -> f64 {
        let song = ctx.song();
        if let Some((of, a, b, shift)) = &self.beside_ahead {
            if std::sync::Arc::ptr_eq(of, song) && (*a, *b) == (first.id, second.id) {
                return *shift;
            }
        }
        let shift = ahead(song, first.id, second.id).unwrap_or(0.0);
        self.beside_ahead = Some((song.clone(), first.id, second.id, shift));
        shift
    }

    /// The cell of the screen's font that the cursor is drawn in.
    fn cursor_cell(&self, screen: &Screen) -> (i32, i32) {
        let grid = &self.grid;
        let at = grid.layout.column(self.cursor.track, self.cursor.column).map(|column| column.at);
        let at = at.or(grid.layout.tracks.get(self.cursor.track).map(|track| track.at)).unwrap_or(0);
        let line = (i64::from(self.cursor.row) - grid.top).clamp(0, i64::from(grid.cells.rows.max(1)) - 1) as i32;
        let pixels = Cells::new(grid.col(at), grid.cells.row + line, 1, 1).pixels(grid.font);
        screen.cell_under(pixels.x, pixels.y)
    }
}

/// Columns for row numbers, with a blank on both sides.
fn numbers(pattern: &Pattern) -> i32 {
    let last = pattern.rows.max(1) - 1;
    let digits = (32 - last.leading_zeros()).div_ceil(4).max(2);
    digits as i32 + 2
}

/// The upright lines between tracks.
fn draw_lines(screen: &mut Screen, color: Color, grid: &Grid) {
    let (rows, heads) = (grid.cells.pixels(grid.font), screen.rect_of(grid.heads));
    let height = rows.bottom() - heads.y;
    let last = grid.layout.tracks.last().map(|track| track.at + track.width + 1);
    let mut line = |at: i32| {
        if at >= grid.left && at <= grid.left + grid.room() {
            screen.vline(grid.col(at) * grid.font.width() + 3, heads.y, height, color);
        }
    };
    grid.layout.tracks.iter().for_each(|track| line(track.at - 2));
    last.into_iter().for_each(&mut line);
}
