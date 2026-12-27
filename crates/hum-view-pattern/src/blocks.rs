//! Marking a block and the commands that work on it. Without a block they work on the cell under the cursor.

use crate::block_edit as edit;
use crate::clipboard::{Clip, How};
use crate::commands::Command;
use crate::cursor::Cursor;
use crate::fields::{Field, Stop};
use crate::PatternView;
use hum_song::{Block, Pattern, Place};
use hum_ui::Ctx;

/// All rows of the columns from one to another.
fn whole(pattern: &Pattern, first: (usize, usize), last: (usize, usize)) -> Option<Block> {
    let bottom = pattern.rows.checked_sub(1)?;
    let place = |(track, column), row| Place { track, column, row };
    Some(Block { first: place(first, 0), last: place(last, bottom) })
}

impl PatternView {
    /// The cursor moved with Shift held: the block reaches from where that began to where the cursor is now.
    pub(crate) fn mark_from(&mut self, ctx: &Ctx, before: Cursor) {
        let Some((song, id)) = self.open(ctx) else { return };
        let Some(pattern) = song.pattern(id) else { return };
        let started = self.mark.filter(|mark| mark.last == before.place());
        let first = started.map_or(before.place(), |mark| mark.first);
        let exists = |place: Place| pattern.column(place.track, place.column).is_ok();
        if exists(first) && exists(self.cursor.place()) {
            self.mark = Some(Block { first, last: self.cursor.place() });
        }
    }

    pub(crate) fn mark(&mut self, ctx: &mut Ctx, command: Command) {
        let Some((song, id)) = self.open(ctx) else { return };
        let Some(pattern) = song.pattern(id) else { return };
        let here = self.cursor.place();
        let there = self.mark;
        let column = (here.track, here.column);
        self.mark = match command {
            Command::BlockStart => Some(Block { first: here, last: there.map_or(here, |mark| mark.last) }),
            Command::BlockEnd => Some(Block { first: there.map_or(here, |mark| mark.first), last: here }),
            Command::MarkAll => pattern.all(),
            Command::MarkBar => {
                let bar = u32::from(song.lpb_of(pattern)) * u32::from(song.beats_per_bar.max(1));
                // Pressed again without a move in between it takes twice as much.
                let again = there.filter(|mark| mark.first == here && (mark.last.track, mark.last.column) == column);
                let rows = again.map(|mark| mark.last.row + 1 - here.row).filter(|rows| rows % bar == 0).map_or(bar, |rows| rows * 2);
                let last = (here.row + rows - 1).min(pattern.rows.saturating_sub(1));
                Some(Block { first: here, last: Place { row: last, ..here } })
            }
            Command::MarkMore => {
                let of_column = whole(pattern, column, column);
                let columns = pattern.tracks.get(here.track).map_or(0, |track| track.columns.len());
                let of_track = whole(pattern, (here.track, 0), (here.track, columns.saturating_sub(1)));
                if there.is_some() && there == of_track {
                    pattern.all()
                } else if there.is_some() && there == of_column {
                    of_track
                } else {
                    of_column
                }
            }
            _ => None,
        };
        self.mark = self.mark.and_then(|mark| crate::settled(pattern, mark));
    }

    /// `done` is what the last line says was done.
    fn copy(&mut self, ctx: &mut Ctx, done: &str) -> bool {
        let Some((song, id)) = self.open(ctx) else { return false };
        let clip = song.pattern(id).map(|pattern| Clip::of(pattern, self.block())).filter(|clip| clip.columns() > 0);
        let Some(clip) = clip else { return false };
        let plural = |count: usize, what: &str| format!("{count} {what}{}", if count == 1 { "" } else { "s" });
        ctx.say(format!("{done} {} of {}", plural(clip.rows, "row"), plural(clip.columns(), "column")));
        self.clip = clip;
        true
    }

    pub(crate) fn paste(&mut self, ctx: &mut Ctx, how: How) {
        if self.clip.columns() == 0 {
            return ctx.say("Nothing was copied yet");
        }
        let label = match how {
            How::Over => "Paste",
            How::Insert => "Paste by inserting",
            How::Mixed => "Paste into empty fields",
        };
        let (at, clip) = (self.cursor.place(), &self.clip);
        match self.change(ctx, label, |pattern| clip.paste(pattern, at, how)) {
            Some(1) => ctx.say("One column of the block found no place here"),
            Some(missed) if missed > 1 => ctx.say(format!("{missed} columns of the block found no place here")),
            _ => {}
        }
    }

    pub(crate) fn edit_block(&mut self, ctx: &mut Ctx, command: Command) {
        let block = self.block();
        if self.mark.is_none() && self.cursor.stop == Stop::Strip && !matches!(command, Command::Copy) {
            return ctx.say("This track is folded: unfold it first");
        }
        let none = |ctx: &mut Ctx, count: Option<usize>| {
            if count == Some(0) {
                ctx.say("No note here");
            }
        };
        match command {
            Command::Copy => _ = self.copy(ctx, "Copied"),
            Command::Cut => {
                if self.copy(ctx, "Cut") {
                    self.change(ctx, "Cut", |pattern| pattern.clear_block(block));
                }
            }
            Command::PasteOver => self.paste(ctx, How::Over),
            Command::PasteInsert => self.paste(ctx, How::Insert),
            Command::PasteMixed => self.paste(ctx, How::Mixed),
            Command::ClearBlock => _ = self.change(ctx, "Clear block", |pattern| pattern.clear_block(block)),
            Command::Transpose(by) => _ = self.change(ctx, "Transpose", |pattern| pattern.transpose_block(block, by)),
            Command::SetInstrument => {
                let number = ctx.session.instrument;
                let count = self.change(ctx, "Set instrument", |pattern| Ok(edit::set_instrument(pattern, block, number)));
                none(ctx, count);
            }
            Command::SetVolume => {
                let Some(volume) = self.last.volume else { return ctx.say("No volume was typed yet") };
                let count = self.change(ctx, "Set volume", |pattern| Ok(edit::set_volume(pattern, block, volume)));
                none(ctx, count);
            }
            Command::Ramp => {
                let field = match self.cursor.stop.field() {
                    Field::Note | Field::Instrument | Field::Strip => Field::Volume,
                    field => field,
                };
                self.change(ctx, "Ramp", |pattern| edit::ramp(pattern, block, field));
            }
            Command::RampEffect => {
                let which = if let Field::Effect(which) = self.cursor.stop.field() { which } else { 0 };
                self.change(ctx, "Ramp effect", |pattern| edit::ramp(pattern, block, Field::Effect(which)));
            }
            Command::Scale => self.ask_scale(),
            Command::Stretch => self.resize_block(ctx, "Double block", edit::stretch),
            Command::Shrink => self.resize_block(ctx, "Halve block", edit::shrink),
            _ => {}
        }
    }

    fn resize_block(&mut self, ctx: &mut Ctx, label: &str, change: impl FnOnce(&mut Pattern, Block) -> usize) {
        let Some(block) = self.mark.map(edit::sorted) else { return ctx.say("Mark a block first") };
        if let Some(rows) = self.change(ctx, label, |pattern| Ok(change(pattern, block))) {
            let last = Place { row: block.first.row + (rows as u32).max(1) - 1, ..block.last };
            self.mark = Some(Block { last, ..block });
        }
    }

    /// The answer to the question for percents: one number, or two for a fade.
    pub(crate) fn scale(&mut self, ctx: &mut Ctx, text: &str) {
        let numbers: Option<Vec<f64>> = text.split([' ', ',', ';']).filter(|part| !part.is_empty()).map(|part| part.trim_end_matches('%').parse().ok()).collect();
        let (from, to) = match numbers.as_deref() {
            Some([all]) => (*all, *all),
            Some([from, to]) => (*from, *to),
            _ => return ctx.say("Percents are one number, or two for a fade: 100 0"),
        };
        let fine = |percent: f64| (0.0..=1000.0).contains(&percent);
        if !fine(from) || !fine(to) {
            return ctx.say("Volumes scale by 0 to 1000 percent");
        }
        let block = self.block();
        let label = if from == to { "Scale volumes" } else { "Fade volumes" };
        if self.change(ctx, label, |pattern| Ok(edit::scale(pattern, block, from / 100.0, to / 100.0))) == Some(0) {
            ctx.say("No volume here");
        }
    }

    /// Moves the marked block by rows and columns, or puts a copy of it there.
    pub(crate) fn drop_block(&mut self, ctx: &mut Ctx, rows: i64, columns: isize, keep: bool) {
        let Some((song, id)) = self.open(ctx) else { return };
        let (Some(pattern), Some(block)) = (song.pattern(id), self.mark.map(edit::sorted)) else { return };
        let Some(there) = moved(pattern, block, rows, columns) else { return };
        let clip = Clip::of(pattern, block);
        let label = if keep { "Copy block" } else { "Move block" };
        let dropped = self.change(ctx, label, |pattern| {
            if !keep {
                pattern.clear_block(block)?;
            }
            clip.paste(pattern, there.first, How::Over)
        });
        if dropped.is_some() {
            self.mark = Some(there);
            (self.cursor.track, self.cursor.column, self.cursor.row) = (there.first.track, there.first.column, there.first.row);
        }
    }
}

/// Where a block comes to lie when it is moved by rows and columns: cut off at the end of the pattern.
pub fn moved(pattern: &Pattern, block: Block, rows: i64, columns: isize) -> Option<Block> {
    let places = pattern.places();
    let end = i64::from(pattern.rows) - 1;
    let row = (i64::from(block.first.row) + rows).clamp(0, end);
    let bottom = (row + i64::from(block.last.row - block.first.row)).min(end);
    let place = |corner: Place, row: i64| {
        let index = places.iter().position(|other| *other == (corner.track, corner.column))?;
        let (track, column) = places[index.saturating_add_signed(columns).min(places.len() - 1)];
        Some(Place { track, column, row: row as u32 })
    };
    Some(Block { first: place(block.first, row)?, last: place(block.last, bottom)? })
}
