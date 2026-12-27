//! The mouse: placing the cursor, marking, moving a block, drawing values, scrolling, and clicks on names.

use crate::commands::Command;
use crate::cursor::Cursor;
use crate::draw::Spot;
use crate::fields::Field;
use crate::graph::{stroke, Stroke};
use crate::layout::Hit;
use crate::popup::Popup;
use crate::{PatternView, STAY};
use hum_screen::input::{MouseButton, MouseEvent, MouseKind};
use hum_screen::widgets::Reply;
use hum_song::{Block, Column, Note, ParamCell, Pattern, Place, TOP_KEY};
use hum_ui::{Ctx, Session};

/// Rows for one line of the wheel, and cells for scrolling sideways.
const WHEEL_ROWS: f32 = 4.0;
const WHEEL_CELLS: f32 = 8.0;

/// What a held left button does.
#[derive(Clone, Debug, Default)]
pub enum Drag {
    #[default]
    None,
    Mark { from: Place },
    /// Whole rows, from the numbers.
    Rows { from: u32 },
    /// The marked block: the row and the column (counted over all tracks) where it was taken, and where it is.
    Move { from: (i64, usize), to: (i64, usize) },
    Draw(Drawing),
}

/// A stroke in the graph of a column.
#[derive(Clone, Debug)]
pub struct Drawing {
    track: usize,
    column: usize,
    start: (i64, f32),
    last: (i64, f32),
    how: Stroke,
    /// The column as it was: a straight line is drawn anew on that for every move.
    before: Vec<ParamCell>,
}

impl PatternView {
    pub(crate) fn pointed(&mut self, ctx: &mut Ctx, event: &MouseEvent) -> bool {
        if self.popup.is_some() {
            self.popup_mouse(ctx, event);
            return true;
        }
        if let Some(bar) = &mut self.places.bar {
            match bar.mouse(event) {
                Reply::Ignored => {}
                reply => {
                    if let Some(top) = reply.changed() {
                        self.grid.top = top as i64;
                        self.look_away(ctx);
                    }
                    return true;
                }
            }
        }
        if !matches!(self.drag, Drag::None) {
            return self.dragged(ctx, event);
        }
        let header = self.places.header.iter().find(|(cells, _)| cells.pixels(self.places.font).contains(event.x, event.y));
        let spot = header.map(|(_, spot)| *spot);
        match event.kind {
            MouseKind::Down(MouseButton::Left) => match spot {
                Some(spot) => self.click_header(ctx, spot),
                None => return self.click(ctx, event),
            },
            MouseKind::Down(MouseButton::Right) => self.open_menu_at(ctx, event),
            MouseKind::Wheel { x, y } => match spot {
                Some(spot) => wheel_header(ctx, spot, y),
                None => self.wheel(ctx, event, x, y),
            },
            _ => return false,
        }
        true
    }

    /// The view was scrolled by hand: it stays there for a while even if a row plays.
    fn look_away(&mut self, ctx: &Ctx) {
        self.loose = true;
        self.stay = Some(ctx.now + STAY);
    }

    fn click_header(&mut self, ctx: &mut Ctx, spot: Spot) {
        let command = match spot {
            Spot::Pattern => Command::ChoosePattern,
            Spot::Rows => Command::Rows,
            Spot::RowsPerBeat => Command::RowsPerBeat,
            Spot::Instrument => Command::ChooseInstrument,
            Spot::Octave => Command::Octave(1),
            Spot::Step => Command::ChooseStep,
            Spot::Record => Command::Record,
            Spot::Follow => Command::Follow,
        };
        self.run(ctx, command);
    }

    fn rows(&self, ctx: &Ctx) -> u32 {
        self.pattern.and_then(|id| ctx.song().pattern(id)).map_or(0, |pattern| pattern.rows)
    }

    fn click(&mut self, ctx: &mut Ctx, event: &MouseEvent) -> bool {
        let Some((song, id)) = self.open(ctx) else { return false };
        let Some(pattern) = song.pattern(id) else { return false };
        let before = self.cursor;
        match self.grid.hit(self.places.font, event.x, event.y, pattern.rows) {
            None => return false,
            Some(Hit::Head { track, end }) => {
                self.cursor.to_track(pattern, track);
                self.moved(ctx, before);
                match (event.clicks, end) {
                    (_, true) if !pattern.tracks[track].collapsed => self.mute_track(ctx, track),
                    (2, _) if pattern.tracks[track].collapsed => self.run(ctx, Command::Fold),
                    (2, _) => self.run(ctx, Command::RenameTrack),
                    _ => {}
                }
            }
            Some(Hit::Number { row }) => {
                self.cursor.row = row;
                self.mark = None;
                self.drag = Drag::Rows { from: row };
                self.moved(ctx, before);
                self.loose = true;
            }
            Some(Hit::Graph { track, column, row, value }) => {
                let Column::Param(param) = &pattern.tracks[track].columns[column] else { return false };
                let how = match (event.mods.shift, event.mods.ctrl) {
                    (_, true) => Stroke::Erase,
                    (true, _) => Stroke::Straight,
                    _ => Stroke::Draw,
                };
                self.cursor = self.grid.cell_at(event.x, event.y, pattern.rows);
                self.moved(ctx, before);
                self.loose = true;
                ctx.ws.settle();
                let point = (row, value);
                let drawing = Drawing { track, column, start: point, last: point, how, before: param.cells.clone() };
                self.drag = Drag::Draw(drawing);
                self.draw_values(ctx, point);
            }
            Some(Hit::Cell(cell)) => {
                if event.mods.shift {
                    // On from the cursor, or from where the block began.
                    let first = self.mark.map_or(before.place(), |mark| mark.first);
                    self.mark = Some(Block { first, last: cell.place() });
                    self.drag = Drag::Mark { from: first };
                } else if self.is_marked(pattern, cell.place()) {
                    if let Some(at) = place_index(pattern, cell.place()).map(|index| (i64::from(cell.row), index)) {
                        self.drag = Drag::Move { from: at, to: at };
                    }
                    return true;
                } else {
                    self.mark = None;
                    self.drag = Drag::Mark { from: cell.place() };
                }
                self.cursor = cell;
                self.moved(ctx, before);
                // The rows must not run away under the mouse.
                self.loose = true;
            }
        }
        true
    }

    fn is_marked(&self, pattern: &Pattern, place: Place) -> bool {
        self.mark.is_some_and(|mark| {
            let (columns, rows) = crate::block_edit::span(pattern, mark);
            columns.contains(&(place.track, place.column)) && rows.contains(&(place.row as usize))
        })
    }

    fn dragged(&mut self, ctx: &mut Ctx, event: &MouseEvent) -> bool {
        let done = matches!(event.kind, MouseKind::Up(MouseButton::Left));
        if !done && event.kind != MouseKind::Move {
            return true;
        }
        let Some((song, id)) = self.open(ctx) else {
            self.drag = Drag::None;
            return true;
        };
        let Some(pattern) = song.pattern(id) else { return true };
        if !done {
            self.scroll_at_edges(ctx, event);
        }
        let cell = self.grid.cell_at(event.x, event.y, pattern.rows);
        match &mut self.drag {
            Drag::None => {}
            Drag::Mark { from } => {
                let from = *from;
                if cell.place() != from || self.mark.is_some() {
                    self.mark = crate::settled(pattern, Block { first: from, last: cell.place() });
                }
                self.cursor = cell;
                self.stay = Some(ctx.now + STAY);
            }
            Drag::Rows { from } => {
                let from = *from;
                self.cursor.row = cell.row;
                if let Some(all) = pattern.all() {
                    let first = Place { row: from, ..all.first };
                    self.mark = Some(Block { first, last: Place { row: cell.row, ..all.last } });
                }
            }
            Drag::Move { from, to } => {
                if let Some(index) = place_index(pattern, cell.place()) {
                    *to = (self.grid.row_at(event.y), index);
                }
                let (from, to) = (*from, *to);
                if done && from == to {
                    // It was only a click: it places the cursor.
                    let before = self.cursor;
                    (self.cursor, self.mark) = (cell, None);
                    self.moved(ctx, before);
                    self.loose = true;
                } else if done {
                    self.drop_block(ctx, to.0 - from.0, to.1 as isize - from.1 as isize, event.mods.ctrl);
                }
            }
            Drag::Draw(drawing) => {
                let (track, column) = (drawing.track, drawing.column);
                let row = self.grid.row_at(event.y).clamp(0, i64::from(pattern.rows) - 1);
                if let Some(value) = self.grid.value_at(track, column, event.x).filter(|_| !done) {
                    self.draw_values(ctx, (row, value));
                }
            }
        }
        if done {
            if matches!(self.drag, Drag::Draw(_)) {
                ctx.ws.settle();
            }
            self.drag = Drag::None;
        }
        true
    }

    fn draw_values(&mut self, ctx: &mut Ctx, to: (i64, f32)) {
        let Some((_, id)) = self.open(ctx) else { return };
        let Drag::Draw(drawing) = &mut self.drag else { return };
        let label = if drawing.how == Stroke::Erase { "Erase values" } else { "Draw values" };
        let from = if drawing.how == Stroke::Straight { drawing.start } else { drawing.last };
        drawing.last = to;
        let drawing = drawing.clone();
        self.cursor.row = u32::try_from(to.0).unwrap_or(0);
        let edit = |pattern: &mut Pattern| {
            // Another column may stand there by now.
            pattern.column(drawing.track, drawing.column)?;
            if let Column::Param(param) = &mut pattern.tracks[drawing.track].columns[drawing.column] {
                if drawing.how == Stroke::Straight && param.cells.len() == drawing.before.len() {
                    param.cells.clone_from(&drawing.before);
                }
                let digits = param.digits;
                stroke(&mut param.cells, drawing.how, from, to, digits);
            }
            Ok(())
        };
        ctx.edit_more(label, |song| song.edit_pattern(id, edit).map_err(|why| why.to_string()));
    }

    /// A drag beyond the edge takes the view along.
    fn scroll_at_edges(&mut self, ctx: &Ctx, event: &MouseEvent) {
        let rows = self.rows(ctx);
        let rect = self.grid.tracks_rect();
        let line = self.grid.font.height();
        let over = |below: i32, above: i32| if below < 0 { -1 } else { i64::from(above > 0) };
        self.grid.top += over(event.y - rect.y, event.y - rect.bottom() + 1) * 2;
        self.grid.keep_inside(rows);
        if !matches!(self.drag, Drag::Draw(_)) {
            let side = over(event.x - rect.x + 3 * line, event.x - rect.right() + 1) as i32 * 4;
            self.scroll_sideways(side);
        }
        self.look_away(ctx);
    }

    fn scroll_sideways(&mut self, cells: i32) {
        let most = (self.grid.layout.width - self.grid.room()).max(0);
        self.grid.left = (self.grid.left + cells).clamp(0, most);
    }

    fn wheel(&mut self, ctx: &mut Ctx, event: &MouseEvent, x: f32, y: f32) {
        if event.mods.ctrl {
            return self.nudge(ctx, event, y);
        }
        let (x, y) = if event.mods.shift { (x - y, 0.0) } else { (x, y) };
        self.scroll_sideways((x * WHEEL_CELLS).round() as i32);
        self.grid.top -= (y * WHEEL_ROWS).round() as i64;
        let rows = self.rows(ctx);
        self.grid.keep_inside(rows);
        self.look_away(ctx);
    }

    fn open_menu_at(&mut self, ctx: &mut Ctx, event: &MouseEvent) {
        let song = ctx.song().clone();
        if let Some(pattern) = self.pattern.and_then(|id| song.pattern(id)) {
            let hit = self.grid.hit(self.places.font, event.x, event.y, pattern.rows);
            let before = self.cursor;
            match hit {
                // The menu's commands are for what was clicked, or for the block if that was it.
                Some(Hit::Cell(cell)) if !self.is_marked(pattern, cell.place()) => self.cursor = cell,
                Some(Hit::Head { track, .. }) => self.cursor.to_track(pattern, track),
                _ => {}
            }
            self.moved(ctx, before);
            self.loose = true;
        }
        let font = self.places.font;
        self.popup = Some(Popup::menu(Some((event.x.div_euclid(font.width()), event.y.div_euclid(font.height())))));
    }

    /// The wheel with Ctrl: the number under the pointer goes up and down.
    fn nudge(&mut self, ctx: &mut Ctx, event: &MouseEvent, y: f32) {
        let by = if y == 0.0 { return } else { y.signum() as i32 };
        let Some((_, id)) = self.open(ctx) else { return };
        let Some((cursor, field)) = self.grid.field_at(event.x, event.y, self.rows(ctx)) else { return };
        let edit = |pattern: &mut Pattern| nudged(pattern, cursor, field, by);
        ctx.edit_more("Change number", |song| song.edit_pattern(id, edit).map_err(|why| why.to_string()));
    }
}

fn wheel_header(ctx: &mut Ctx, spot: Spot, y: f32) {
    let by = y.signum() as i8;
    match spot {
        Spot::Octave => ctx.session.octave = ctx.session.octave.saturating_add_signed(by).min(Session::MAX_OCTAVE),
        Spot::Step => ctx.session.step = ctx.session.step.saturating_add_signed(by).min(64),
        _ => {}
    }
}

/// The how-manieth column of the whole pattern a place is in.
fn place_index(pattern: &Pattern, place: Place) -> Option<usize> {
    pattern.places().iter().position(|other| *other == (place.track, place.column))
}

/// One up or down, only where a number is written.
fn nudged(pattern: &mut Pattern, cursor: Cursor, field: Field, by: i32) -> hum_song::Edit {
    let at = cursor.place();
    let add = |value: u8, top: u8| (i32::from(value) + by).clamp(0, i32::from(top)) as u8;
    if field == Field::Value {
        let step = match pattern.column(at.track, at.column)? {
            Column::Param(param) if param.digits == 4 => 0x10,
            _ => 0x101,
        };
        let cell = pattern.value(at)?;
        let value = cell.value.map(|value| (i32::from(value) + by * step).clamp(0, 0xFFFF) as u16);
        return pattern.set_value(at, ParamCell { value, ..cell });
    }
    let mut cell = pattern.note(at)?;
    match field {
        Field::Note => {
            if let Note::Key(key) = cell.note {
                cell.note = Note::Key(add(key, TOP_KEY));
            }
        }
        Field::Instrument if cell.instrument != 0 => cell.instrument = add(cell.instrument, 0xFF).max(1),
        Field::Volume => cell.volume = cell.volume.map(|volume| add(volume, 0x7F)),
        Field::Pan => cell.pan = cell.pan.map(|pan| add(pan, 0x80)),
        Field::Delay if cell.delay != 0 => cell.delay = add(cell.delay, 0xFF).max(1),
        Field::Effect(which) if cell.fx[usize::from(which)].command != 0 => {
            let fx = &mut cell.fx[usize::from(which)];
            fx.value = add(fx.value, 0xFF);
        }
        _ => {}
    }
    pattern.set_note(at, cell)
}
