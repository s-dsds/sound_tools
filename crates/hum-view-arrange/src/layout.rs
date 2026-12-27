//! Where everything is: which pixels show which time and which lane, in both orientations.

use crate::edit;
use hum_screen::{Cells, Font, Rect};
use hum_song::{ClipContent, Lane, LaneId, Song};
use std::collections::HashMap;

/// Cells of the lane names beside the timeline.
pub const HEAD: i32 = 26;
/// Cells of an envelope beside its lane when time runs down.
const LINES: i32 = 12;

/// How much of the screen a lane takes: rows when time runs right, columns when it runs down.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Size {
    pub rows: i32,
    pub cols: i32,
}

impl Size {
    /// What a lane takes until someone changes it: a waveform and a curve need more room than dashes for notes.
    pub fn usual(lane: &Lane) -> Self {
        let sound = lane.clips.iter().any(|clip| matches!(clip.content, ClipContent::Audio(_)));
        Self { rows: if sound { 7 } else if shown(lane) { 6 } else { 4 }, cols: 18 }
    }
}

/// A lane on the screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Slot {
    /// Its place in the song.
    pub index: usize,
    pub id: LaneId,
    /// Its name.
    pub head: Cells,
    /// Its clips.
    pub clips: Cells,
    /// Its envelopes. When time runs right they lie over the clips.
    pub lines: Cells,
}

#[derive(Clone, Debug)]
pub struct Layout {
    font: Font,
    /// Time runs to the right; otherwise down.
    pub across: bool,
    pub title: Cells,
    /// Bars and beats, markers, the loop.
    pub ruler: Cells,
    pub heads: Cells,
    /// All that shows time.
    pub body: Cells,
    pub scroll: Cells,
    pub info: Cells,
    /// The song's patterns, if there is room for them.
    pub side: Option<Cells>,
    /// The first beat that is seen.
    pub from: f64,
    pub px_per_beat: f64,
    pub slots: Vec<Slot>,
}

/// What the view adds to the song to be laid out.
pub struct Looks<'a> {
    pub across: bool,
    pub from: f64,
    pub first_lane: usize,
    /// Beats of a row, for time running down.
    pub step: f64,
    /// Pixels of a beat, for time running right.
    pub zoom: f64,
    pub sizes: &'a HashMap<LaneId, Size>,
    pub font: Font,
}

impl Layout {
    pub fn new(song: &Song, looks: &Looks, area: Cells) -> Self {
        let font = looks.font;
        let (title, rest) = area.split_top(1);
        let (rest, info) = rest.split_bottom(1);
        let size = |lane: &Lane| looks.sizes.get(&lane.id).copied().unwrap_or(Size::usual(lane));
        let mut slots = Vec::new();
        let lanes = song.lanes.iter().enumerate().skip(looks.first_lane);
        if looks.across {
            let (rest, scroll) = rest.split_bottom(1);
            let (ruler, body) = rest.split_top(2);
            let (heads, body) = body.split_left(HEAD);
            let mut row = body.row;
            for (index, lane) in lanes {
                let rows = size(lane).rows.min(body.bottom() - row);
                if rows <= 0 {
                    break;
                }
                let clips = Cells { row, rows, ..body };
                // The names of the clips stay free of lines where there is room.
                let lines = if rows > 2 { Cells { row: row + 1, rows: rows - 1, ..body } } else { clips };
                slots.push(Slot { index, id: lane.id, head: Cells { row, rows, ..heads }, clips, lines });
                row += rows;
            }
            let ruler = Cells { col: body.col, cols: body.cols, ..ruler };
            let scroll = Cells { col: body.col, cols: body.cols, ..scroll };
            let (from, px_per_beat) = (looks.from, looks.zoom);
            return Self { font, across: true, title, ruler, heads, body, scroll, info, side: None, from, px_per_beat, slots };
        }
        let (rest, side) = if area.cols >= 120 { rest.split_right(34) } else { (rest, Cells::default()) };
        let names = if song.markers.is_empty() { 0 } else { 14 };
        let (rest, scroll) = rest.split_right(1);
        let (heads, body) = rest.split_top(2);
        let (ruler, body) = body.split_left(8 + names);
        let mut col = body.col;
        for (index, lane) in lanes {
            let room = body.right() - col;
            if room < 6 {
                break;
            }
            let cols = size(lane).cols.min(room);
            let lines = if shown(lane) { LINES.min(room - cols) } else { 0 };
            let clips = Cells { col, cols: cols - 1, ..body };
            let head = Cells { cols: cols + lines - 1, ..heads };
            let beside = Cells { col: col + cols, cols: lines, ..body };
            slots.push(Slot { index, id: lane.id, head: Cells { col, ..head }, clips, lines: beside });
            col += cols + lines;
        }
        let heads = Cells { col: body.col, cols: body.cols, ..heads };
        let scroll = Cells { row: body.row, rows: body.rows, ..scroll };
        let side = (side.cols > 0).then_some(side);
        let (from, px_per_beat) = (looks.from, f64::from(font.height()) / looks.step);
        Self { font, across: false, title, ruler, heads, body, scroll, info, side, from, px_per_beat, slots }
    }

    pub fn px(&self, cells: Cells) -> Rect {
        cells.pixels(self.font)
    }

    /// The cell a pixel lies in.
    pub fn cell(&self, x: i32, y: i32) -> (i32, i32) {
        (x.div_euclid(self.font.width()), y.div_euclid(self.font.height()))
    }

    /// Where a lane's mute and solo are switched.
    pub fn switches(&self, slot: &Slot) -> (Cells, Cells) {
        let head = slot.head;
        let (col, row) = if self.across { (head.right() - 5, head.row) } else { (head.col, head.row + 1) };
        (Cells::new(col, row, 1, 1), Cells::new(col + 2, row, 1, 1))
    }

    /// The part of a clip's box that shows what it plays; above it is its name.
    pub fn picture_of(&self, place: Rect) -> Rect {
        let name = self.font.height();
        if place.h >= name * 2 { Rect { y: place.y + name, h: place.h - name, ..place } } else { place }
    }

    /// The part of the body that has lanes in it.
    pub fn lanes_px(&self) -> Rect {
        let body = self.body_px();
        let (last, across) = (self.slots.last(), self.across);
        match last.map(|slot| (self.px(slot.clips).bottom(), self.px(slot.head).right())) {
            Some((bottom, _)) if across => Rect { h: bottom - body.y, ..body },
            Some((_, right)) => Rect { w: right - body.x, ..body },
            None => Rect { w: 0, h: 0, ..body },
        }
    }

    pub fn body_px(&self) -> Rect {
        self.body.pixels(self.font)
    }

    /// The pixel where a beat begins: across or down.
    pub fn px_of(&self, beat: f64) -> i32 {
        let body = self.body_px();
        let start = if self.across { body.x } else { body.y };
        (f64::from(start) + (beat - self.from) * self.px_per_beat).round().clamp(-1e8, 1e8) as i32
    }

    /// The beat under a pixel, which may lie outside; never before the song.
    pub fn beat_at(&self, x: i32, y: i32) -> f64 {
        let body = self.body_px();
        let along = if self.across { x - body.x } else { y - body.y };
        (self.from + f64::from(along) / self.px_per_beat).max(0.0)
    }

    /// Beats from one edge to the other.
    pub fn span(&self) -> f64 {
        let body = self.body_px();
        f64::from(if self.across { body.w } else { body.h }) / self.px_per_beat
    }

    pub fn slot(&self, id: LaneId) -> Option<&Slot> {
        self.slots.iter().find(|slot| slot.id == id)
    }

    /// The lane under a pixel; the closest one that is seen if it lies outside.
    pub fn slot_at(&self, x: i32, y: i32) -> Option<&Slot> {
        let (col, row) = self.cell(x, y);
        let after = |slot: &&Slot| if self.across { slot.clips.bottom() > row } else { slot.head.right() >= col };
        self.slots.iter().find(after).or(self.slots.last())
    }

    /// The pixels of a stretch of time on a lane.
    pub fn box_of(&self, slot: &Slot, start: f64, length: f64) -> Rect {
        let lane = slot.clips.pixels(self.font);
        let (from, to) = (self.px_of(start), self.px_of(start + length));
        if self.across {
            Rect::new(from, lane.y, (to - from).max(2), lane.h - 1)
        } else {
            Rect::new(lane.x, from, lane.w, (to - from).max(2))
        }
    }

    /// The pixel across time where an envelope has a value.
    pub fn px_of_value(&self, slot: &Slot, value: f32) -> i32 {
        let (low, high) = self.value_range(slot);
        (f64::from(low) + f64::from(high - low) * f64::from(value)).round() as i32
    }

    pub fn value_at(&self, slot: &Slot, x: i32, y: i32) -> f32 {
        let (low, high) = self.value_range(slot);
        let at = if self.across { y } else { x };
        (f64::from(at - low) / f64::from(high - low)).clamp(0.0, 1.0) as f32
    }

    /// The pixels of 0 and of 1.
    fn value_range(&self, slot: &Slot) -> (i32, i32) {
        let lines = slot.lines.pixels(self.font);
        if self.across { (lines.bottom() - 6, lines.y + 4) } else { (lines.x + 4, (lines.right() - 5).max(lines.x + 5)) }
    }

    /// A place in time and a value as a pixel.
    pub fn point(&self, slot: &Slot, at: f64, value: f32) -> (i32, i32) {
        let (time, value) = (self.px_of(at), self.px_of_value(slot, value));
        if self.across { (time, value) } else { (value, time) }
    }
}

/// The lane has an envelope to look at.
pub fn shown(lane: &Lane) -> bool {
    lane.envelopes.iter().any(|envelope| envelope.shown)
}

/// The pixels of a beat with which the whole song is seen.
pub fn whole_song(song: &Song, body: Rect) -> f64 {
    let beats = song.length().max(song.loop_end).max(edit::bar(song) * 4.0);
    f64::from(body.w) / (beats * 1.02)
}
