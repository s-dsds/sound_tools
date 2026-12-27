//! The cursor: one field of one cell, and how it moves.

use crate::fields::{Fields, Stop};
use hum_song::{Column, Pattern, Place};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Cursor {
    pub track: usize,
    pub column: usize,
    pub stop: Stop,
    pub row: u32,
}

/// What a track shows of one of its columns. None if the track is folded away or has no such column.
pub fn fields(pattern: &Pattern, track: usize, column: usize) -> Option<Fields> {
    let track = pattern.tracks.get(track).filter(|track| !track.collapsed)?;
    track.columns.get(column).map(Fields::of)
}

impl Cursor {
    pub fn place(&self) -> Place {
        Place { track: self.track, column: self.column, row: self.row }
    }

    /// The column it stands in, unless that is folded away or gone.
    pub fn on<'a>(&self, pattern: &'a Pattern) -> Option<&'a Column> {
        let track = pattern.tracks.get(self.track).filter(|_| self.stop != Stop::Strip)?;
        track.columns.get(self.column)
    }

    /// Back to something that exists, as near as possible to where it was.
    pub fn settle(&mut self, pattern: &Pattern) {
        self.row = self.row.min(pattern.rows.saturating_sub(1));
        self.track = self.track.min(pattern.tracks.len().saturating_sub(1));
        let columns = pattern.tracks.get(self.track).map_or(0, |track| track.columns.len());
        self.column = self.column.min(columns.saturating_sub(1));
        match fields(pattern, self.track, self.column) {
            Some(fields) if self.stop == Stop::Strip => self.stop = fields.first(),
            Some(fields) => self.stop = fields.nearest(self.stop),
            None => (self.column, self.stop) = (0, Stop::Strip),
        }
    }

    fn enter(&mut self, pattern: &Pattern, track: usize, column: usize, at_end: bool) {
        (self.track, self.column) = (track, column);
        let ends = |fields: Fields| if at_end { fields.last() } else { fields.first() };
        self.stop = fields(pattern, track, column).map_or(Stop::Strip, ends);
    }

    fn last_column(pattern: &Pattern, track: usize) -> usize {
        pattern.tracks.get(track).filter(|track| !track.collapsed).map_or(0, |track| track.columns.len().saturating_sub(1))
    }

    /// One field to the right, on into the next column and the next track.
    pub fn right(&mut self, pattern: &Pattern) {
        if let Some(stop) = fields(pattern, self.track, self.column).and_then(|fields| fields.after(self.stop)) {
            self.stop = stop;
        } else {
            self.right_column(pattern);
        }
    }

    pub fn left(&mut self, pattern: &Pattern) {
        if let Some(stop) = fields(pattern, self.track, self.column).and_then(|fields| fields.before(self.stop)) {
            self.stop = stop;
        } else if self.left_column(pattern) {
            self.enter(pattern, self.track, self.column, true);
        }
    }

    /// To the start of the next column. False if there is none.
    pub fn right_column(&mut self, pattern: &Pattern) -> bool {
        if self.column < Self::last_column(pattern, self.track) {
            self.enter(pattern, self.track, self.column + 1, false);
        } else if self.track + 1 < pattern.tracks.len() {
            self.enter(pattern, self.track + 1, 0, false);
        } else {
            return false;
        }
        true
    }

    pub fn left_column(&mut self, pattern: &Pattern) -> bool {
        if self.column > 0 {
            self.enter(pattern, self.track, self.column - 1, false);
        } else if self.track > 0 {
            self.enter(pattern, self.track - 1, Self::last_column(pattern, self.track - 1), false);
        } else {
            return false;
        }
        true
    }

    /// To the start of a track.
    pub fn to_track(&mut self, pattern: &Pattern, track: usize) {
        self.enter(pattern, track.min(pattern.tracks.len().saturating_sub(1)), 0, false);
    }

    pub fn next_track(&mut self, pattern: &Pattern) {
        if self.track + 1 < pattern.tracks.len() {
            self.to_track(pattern, self.track + 1);
        }
    }

    /// The DOS tracker's way: first to the start of this track, then to the one before it.
    pub fn previous_track(&mut self, pattern: &Pattern) {
        let mut start = *self;
        start.to_track(pattern, self.track);
        if start == *self && self.track > 0 {
            start.to_track(pattern, self.track - 1);
        }
        *self = start;
    }

    /// The same field of the track beside this one, if it has that.
    pub fn beside(&mut self, pattern: &Pattern, by: isize) {
        let Some(track) = self.track.checked_add_signed(by).filter(|track| *track < pattern.tracks.len()) else { return };
        let stop = self.stop;
        self.enter(pattern, track, self.column.min(Self::last_column(pattern, track)), false);
        if let Some(fields) = fields(pattern, self.track, self.column).filter(|_| stop != Stop::Strip) {
            self.stop = fields.nearest(stop);
        }
    }

    /// Rows down, or up below zero. A move that would leave the pattern is not made.
    pub fn down(&mut self, pattern: &Pattern, by: i64) {
        if let Some(row) = u32::try_from(i64::from(self.row) + by).ok().filter(|row| *row < pattern.rows) {
            self.row = row;
        }
    }

    /// Rows down or up, as far as there are any.
    pub fn page(&mut self, pattern: &Pattern, by: i64) {
        let last = i64::from(pattern.rows.saturating_sub(1));
        self.row = (i64::from(self.row) + by).clamp(0, last) as u32;
    }

    /// Step by step to the start of the column, of the track, of the pattern's first track, and to the first row.
    pub fn home(&mut self, pattern: &Pattern) {
        self.stepwise(pattern, false);
    }

    /// The same way to the end.
    pub fn end(&mut self, pattern: &Pattern) {
        self.stepwise(pattern, true);
    }

    fn stepwise(&mut self, pattern: &Pattern, at_end: bool) {
        let far_track = if at_end { pattern.tracks.len().saturating_sub(1) } else { 0 };
        let far_column = |track| if at_end { Self::last_column(pattern, track) } else { 0 };
        let steps = [(self.track, self.column), (self.track, far_column(self.track)), (far_track, far_column(far_track))];
        for (track, column) in steps {
            let mut there = *self;
            there.enter(pattern, track, column, at_end);
            if there != *self {
                *self = there;
                return;
            }
        }
        self.row = if at_end { pattern.rows.saturating_sub(1) } else { 0 };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hum_song::{Builder, PatternId, Song, TrackSpec};

    /// Two tracks: two note columns and a value; one note column.
    fn song() -> (Song, PatternId) {
        let mut b = Builder::new("Cursor", 120.0);
        let bass = b.synth("Bass", &["Cutoff"]);
        let number = b.instrument(bass);
        let tracks = [TrackSpec::notes("Bass", number, 2).value(bass, 0), TrackSpec::notes("Lead", number, 1)];
        let id = b.pattern("A", 16, &tracks, "");
        (b.build(), id)
    }

    fn at(track: usize, column: usize, stop: Stop, row: u32) -> Cursor {
        Cursor { track, column, stop, row }
    }

    #[test]
    fn right_and_left_walk_through_every_field_of_every_track_and_stop_at_the_edges() {
        let (song, id) = song();
        let pattern = song.pattern(id).unwrap();
        let mut cursor = Cursor::default();
        let mut way = vec![cursor];
        loop {
            cursor.right(pattern);
            if way.last() == Some(&cursor) {
                break;
            }
            way.push(cursor);
        }
        // Note, octave, two digits each for instrument and volume, three for the effect; and two for the value.
        assert_eq!(way.len(), 9 + 9 + 2 + 9);
        assert_eq!(way.last(), Some(&at(1, 0, Stop::Effect(0, 2), 0)));
        for expected in way.iter().rev().skip(1) {
            cursor.left(pattern);
            assert_eq!(cursor, *expected);
        }
        cursor.left(pattern);
        assert_eq!(cursor, Cursor::default());
    }

    #[test]
    fn home_and_end_go_further_with_each_press() {
        let (song, id) = song();
        let pattern = song.pattern(id).unwrap();
        let mut cursor = at(1, 0, Stop::Volume(1), 9);
        cursor.home(pattern);
        assert_eq!(cursor, at(1, 0, Stop::Note, 9));
        cursor.home(pattern);
        assert_eq!(cursor, at(0, 0, Stop::Note, 9));
        cursor.home(pattern);
        assert_eq!(cursor, at(0, 0, Stop::Note, 0));
        cursor.end(pattern);
        assert_eq!(cursor, at(0, 0, Stop::Effect(0, 2), 0));
        cursor.end(pattern);
        assert_eq!(cursor, at(0, 2, Stop::Value(1), 0));
        cursor.end(pattern);
        assert_eq!(cursor, at(1, 0, Stop::Effect(0, 2), 0));
        cursor.end(pattern);
        assert_eq!(cursor, at(1, 0, Stop::Effect(0, 2), 15));
    }

    #[test]
    fn a_cursor_in_what_is_gone_settles_on_what_is_left() {
        let (mut song, id) = song();
        let mut cursor = at(1, 0, Stop::Volume(1), 12);
        song.edit_pattern(id, |pattern| {
            pattern.remove_track(1)?;
            pattern.resize(4)
        })
        .unwrap();
        cursor.settle(song.pattern(id).unwrap());
        assert_eq!(cursor, at(0, 0, Stop::Volume(1), 3));
        song.edit_pattern(id, |pattern| pattern.remove_track(0)).unwrap();
        cursor.settle(song.pattern(id).unwrap());
        assert_eq!(cursor, at(0, 0, Stop::Strip, 3));
    }

    #[test]
    fn a_folded_track_is_one_stop_on_the_way() {
        let (mut song, id) = song();
        song.edit_pattern(id, |pattern| Ok(pattern.tracks[0].collapsed = true)).unwrap();
        let pattern = song.pattern(id).unwrap();
        let mut cursor = Cursor::default();
        cursor.settle(pattern);
        assert_eq!(cursor.stop, Stop::Strip);
        cursor.right(pattern);
        assert_eq!(cursor, at(1, 0, Stop::Note, 0));
        cursor.left(pattern);
        assert_eq!(cursor, at(0, 0, Stop::Strip, 0));
    }
}
