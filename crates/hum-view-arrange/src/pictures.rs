//! The small pictures: where the notes of a pattern are, the waveform of a sound, and the lines of envelopes.

use crate::edit;
use crate::layout::{Layout, Slot};
use hum_screen::{Color, Rect, Screen, Theme};
use hum_song::{AudioClip, Clip, Column, Envelope, Note, Pattern, PatternId, Point, Shape, Song};
use sample_kit::sample::Peaks;
use std::collections::HashMap;
use std::sync::Arc;

/// A note as a dash, in rows of its pattern.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Dash {
    pub row: f32,
    pub rows: f32,
    pub key: u8,
}

pub struct Notes {
    /// The pattern they were read from. Another one under the same id is read again.
    of: Arc<Pattern>,
    pub dashes: Vec<Dash>,
    pub low: u8,
    pub high: u8,
}

#[derive(Default)]
pub struct Pictures {
    notes: HashMap<PatternId, Notes>,
}

impl Pictures {
    pub fn notes(&mut self, song: &Song, id: PatternId) -> Option<&Notes> {
        let pattern = song.patterns.iter().find(|pattern| pattern.id == id)?;
        if !self.notes.get(&id).is_some_and(|notes| Arc::ptr_eq(&notes.of, pattern)) {
            self.notes.insert(id, read(pattern));
        }
        self.notes.get(&id)
    }
}

fn read(pattern: &Arc<Pattern>) -> Notes {
    let mut dashes: Vec<Dash> = Vec::new();
    for track in pattern.tracks.iter().filter(|track| !track.muted) {
        for column in &track.columns {
            let Column::Notes(column) = column else { continue };
            let mut sounding: Option<usize> = None;
            for (row, cell) in column.cells.iter().take(pattern.rows as usize).enumerate() {
                let at = row as f32 + f32::from(cell.delay) / 256.0;
                if cell.note != Note::Empty {
                    if let Some(before) = sounding.take() {
                        dashes[before].rows = at - dashes[before].row;
                    }
                }
                if let Note::Key(key) = cell.note {
                    sounding = Some(dashes.len());
                    dashes.push(Dash { row: at, rows: pattern.rows as f32 - at, key });
                }
            }
        }
    }
    dashes.sort_by(|a, b| a.row.total_cmp(&b.row));
    let keys = || dashes.iter().map(|dash| dash.key);
    let (low, high) = (keys().min().unwrap_or(60), keys().max().unwrap_or(60));
    Notes { of: pattern.clone(), dashes, low, high }
}

/// The notes of a pattern clip, once for every time that the pattern repeats. Time runs right.
pub fn draw_notes(screen: &mut Screen, notes: &Notes, place: Rect, first_row: u32, px_per_row: f64, color: Color) {
    let rows = f64::from(notes.of.rows.max(1));
    let seen = place.intersect(screen.clip());
    if seen.is_empty() || notes.dashes.is_empty() || rows * px_per_row < 6.0 {
        return;
    }
    let range = f64::from(notes.high - notes.low).max(11.0);
    let middle = f64::from(notes.high) + (range - f64::from(notes.high - notes.low)) / 2.0;
    let (top, height) = (f64::from(place.y + 3), f64::from((place.h - 8).max(1)));
    let thick = if place.h > 40 { 2 } else { 1 };
    let row_px = |row: f64| f64::from(place.x) + (row - f64::from(first_row)) * px_per_row;
    screen.push_clip(place);
    let mut pass = (((f64::from(seen.x) - row_px(0.0)) / (rows * px_per_row)).floor()).max(0.0) * rows;
    while row_px(pass) < f64::from(seen.right()) {
        for dash in &notes.dashes {
            let x = row_px(pass + f64::from(dash.row));
            if x >= f64::from(seen.right()) {
                break;
            }
            let w = (f64::from(dash.rows) * px_per_row - 1.0).max(1.0);
            if x + w >= f64::from(seen.x) && (pass > 0.0 || dash.row + dash.rows > first_row as f32) {
                let y = top + (middle - f64::from(dash.key)) / range * height;
                // Painted as a line and not as a rectangle: it hides no text.
                for i in 0..thick {
                    screen.hline(x as i32, y as i32 + i, w as i32, color);
                }
            }
        }
        pass += rows;
    }
    screen.pop_clip();
}

/// Which sound a clip has at each of its pixels.
pub struct Sound<'a> {
    audio: &'a AudioClip,
    peaks: &'a Peaks,
    rate: f64,
    speed: f64,
    /// Seconds of the clip, of its whole sample, and of a pixel.
    lasts: f64,
    whole: f64,
    per_px: f64,
}

impl<'a> Sound<'a> {
    pub fn new(song: &Song, clip: &Clip, audio: &'a AudioClip, peaks: &'a Peaks, px_per_beat: f64) -> Option<Self> {
        let rate = f64::from(song.sample(audio.sample)?.rate.max(1));
        let lasts = edit::lasts(song, clip);
        let (speed, whole) = (audio.speed(), edit::sample_seconds(song, audio)?);
        Some(Self { audio, peaks, rate, speed, lasts, whole, per_px: lasts / (clip.length * px_per_beat).max(1e-9) })
    }

    /// The lowest and the highest level between two pixels of the clip, with its gain and its fades.
    pub fn level(&self, px: i32) -> [f32; 2] {
        let (from, to) = (f64::from(px) * self.per_px, f64::from(px + 1) * self.per_px);
        let place = |time: f64| {
            let at = self.audio.offset + time * self.speed;
            (if self.audio.reverse { self.whole - at } else { at }) * self.rate
        };
        let (a, b) = (place(from), place(to));
        let [low, high] = self.peaks.range(a.min(b), a.max(b), (b - a).abs());
        let into = if self.audio.fade_in > 0.0 { (from / self.audio.fade_in).min(1.0) } else { 1.0 };
        let out = if self.audio.fade_out > 0.0 { ((self.lasts - from) / self.audio.fade_out).clamp(0.0, 1.0) } else { 1.0 };
        let gain = self.audio.gain * (into * out) as f32;
        [low * gain, high * gain]
    }
}

/// A waveform along the longer way of time: `across` to the right, else down.
pub fn draw_wave(screen: &mut Screen, sound: &Sound, place: Rect, across: bool, color: Color) {
    let seen = place.intersect(screen.clip());
    if seen.is_empty() {
        return;
    }
    let (start, from, to) = if across { (place.x, seen.x, seen.right()) } else { (place.y, seen.y, seen.bottom()) };
    let (middle, half) = if across { (place.y + place.h / 2, place.h / 2 - 2) } else { (place.x + place.w / 2, place.w / 2 - 2) };
    let px = |level: f32| (level.clamp(-1.0, 1.0) * half as f32).round() as i32;
    for at in from..to {
        let [low, high] = sound.level(at - start);
        let (low, high) = (px(low), px(high));
        if across {
            screen.vline(at, middle - high, high - low + 1, color);
        } else {
            screen.hline(middle + low, at, high - low + 1, color);
        }
    }
}

/// A piece of an envelope's line as it is drawn, and the point it comes from, or none before the first one.
pub struct Piece {
    pub from: Option<usize>,
    pub ends: ((i32, i32), (i32, i32)),
}

/// The pieces of an envelope's line that can be seen: what is drawn is what the mouse takes hold of.
pub fn pieces(layout: &Layout, slot: &Slot, points: &[Point]) -> Vec<Piece> {
    let mut pieces = Vec::new();
    let (Some(first), Some(last)) = (points.first(), points.last()) else { return pieces };
    let (from, to) = (layout.from, layout.from + layout.span());
    let at = |beat: f64, value: f32| layout.point(slot, beat, value);
    if first.at > from {
        pieces.push(Piece { from: None, ends: (at(from, first.value), at(first.at, first.value)) });
    }
    for (index, pair) in points.windows(2).enumerate().filter(|(_, pair)| pair[1].at >= from && pair[0].at <= to) {
        let (a, b) = (pair[0], pair[1]);
        let mut line = |start, end| pieces.push(Piece { from: Some(index), ends: (start, end) });
        match a.shape {
            Shape::Line => line(at(a.at, a.value), at(b.at, b.value)),
            Shape::Hold => {
                line(at(a.at, a.value), at(b.at, a.value));
                line(at(b.at, a.value), at(b.at, b.value));
            }
            Shape::Smooth => {
                let (start, end) = (a.at.max(from), b.at.min(to));
                let parts = (((end - start) * layout.px_per_beat / 4.0) as i32).clamp(1, 600);
                let place = |i: i32| start + (end - start) * f64::from(i) / f64::from(parts);
                let value = |beat: f64| if beat >= b.at { b.value } else { edit::value_at(pair, beat).unwrap_or(a.value) };
                for i in 0..parts {
                    line(at(place(i), value(place(i))), at(place(i + 1), value(place(i + 1))));
                }
            }
        }
    }
    if last.at < to {
        pieces.push(Piece { from: Some(points.len() - 1), ends: (at(last.at.max(from), last.value), at(to, last.value)) });
    }
    pieces
}

/// An envelope as a line with a handle at each point. The one that is edited stands out.
pub fn draw_envelope(
    screen: &mut Screen, theme: &Theme, layout: &Layout, slot: &Slot, envelope: &Envelope, edited: bool, here: Option<usize>,
) {
    let area = layout.px(slot.lines);
    let points = &envelope.points;
    let color = if edited { theme.control } else { theme.background.mix(theme.control, 0.6) };
    let thick = if edited { 2 } else { 1 };
    let (from, to) = (layout.from, layout.from + layout.span());
    for Piece { ends: (a, b), .. } in pieces(layout, slot, points) {
        screen.thick_line(a.0, a.1, b.0, b.1, thick, color);
    }
    let size = if edited { 7 } else { 5 };
    for (index, point) in points.iter().enumerate().filter(|(_, point)| point.at >= from - 1.0 && point.at <= to + 1.0) {
        let (x, y) = layout.point(slot, point.at, point.value);
        let handle = Rect::new(x - size / 2, y - size / 2, size, size);
        if handle.intersect(area).is_empty() {
            continue;
        }
        let chosen = edited && here == Some(index);
        screen.fill_rect(handle, if chosen { theme.accent } else { theme.background });
        screen.rect(handle, if chosen { theme.accent } else if edited { theme.text } else { color });
    }
}
