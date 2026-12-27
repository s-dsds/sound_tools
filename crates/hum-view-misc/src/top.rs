//! The two lines that every screen shares: the song and its transport at the top, what was said last at the
//! bottom.

use crate::look::{self, fit};
use hum_link::Status;
use hum_screen::{Cells, Color, Rect, Screen, Theme};
use hum_song::Song;
use hum_ui::Session;

/// What the top line shows.
pub struct Top<'a> {
    /// The title of the screen in front.
    pub view: &'a str,
    pub song: &'a Song,
    /// What the song is called: its title, or its file where it has none.
    pub name: &'a str,
    /// The song has changes that no file holds.
    pub dirty: bool,
    pub status: &'a Status,
    pub session: &'a Session,
    /// The level at the master, left and right, linear.
    pub level: (f32, f32),
}

/// A piece of the top line that the mouse can change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TopSpot {
    Octave,
    Step,
    Instrument,
    Record,
    Follow,
}

/// Seconds a message stands in full, and then takes to grow dim.
const FRESH: f64 = 4.0;
const FADE: f64 = 1.5;

/// Cells of the level at the right end.
const LEVEL: i32 = 16;

/// A piece of the line. The label is shortened, then dropped, before the piece is.
struct Piece {
    label: &'static str,
    /// Empty where the value says by itself what it is.
    short: &'static str,
    value: String,
    color: Color,
    /// The order in which pieces go when there is no room: the highest first.
    rank: u8,
    spot: Option<TopSpot>,
}

/// The first line of every screen: the program's name, the song, where it plays, tempo, octave, step, instrument,
/// the record and follow marks, load and level. Answers where the pieces for the mouse stand.
pub fn top_line(screen: &mut Screen, theme: &Theme, cells: Cells, top: &Top) -> Vec<(Cells, TopSpot)> {
    let cells = cells.line(0);
    screen.fill_cells(cells, ' ', theme.text, theme.panel);
    let mut col = screen.print(cells.col, cells.row, " HUM ", theme.on_accent, theme.accent) + 1;
    let (left, right) = cells.split_right(LEVEL + 1);
    let level = Cells { cols: LEVEL, ..right };
    draw_level(screen, theme, screen.rect_of(level), top.level);
    let load = if top.status.running {
        (format!("{:>3.0}%", top.status.load * 100.0), if top.status.load > 0.8 { theme.record } else { theme.dim })
    } else {
        ("no sound".to_owned(), theme.accent)
    };
    let end = left.right() - 1 - load.0.chars().count() as i32;
    screen.print(end, cells.row, &load.0, load.1, theme.panel);

    let mut pieces = pieces(theme, top);
    let title = if top.name.trim().is_empty() { "Untitled" } else { top.name };
    // The title gets what the others leave, but never less than this.
    let least = (title.chars().count() as i32).min(12) + 2;
    let mut labels = Labels::Whole;
    loop {
        let all: i32 = pieces.iter().map(|piece| width(piece, labels) + 2).sum();
        if col + least + 2 + all <= end || pieces.is_empty() {
            break;
        }
        match labels {
            Labels::Whole => labels = Labels::Short,
            Labels::Short => labels = Labels::None,
            Labels::None => {
                let first = (0..pieces.len()).max_by_key(|i| pieces[*i].rank).unwrap_or(0);
                pieces.remove(first);
            }
        }
    }
    let all: i32 = pieces.iter().map(|piece| width(piece, labels) + 2).sum();
    let room = (end - 2 - all - col).max(0);
    let mark = if room > title.chars().count() as i32 + 11 { " not saved" } else { " *" };
    let mark = if top.dirty { mark } else { "" };
    let title = fit(title, room - mark.chars().count() as i32);
    let after = screen.print(col, cells.row, &title, theme.text, theme.panel);
    screen.print(after, cells.row, mark, theme.dim, theme.panel);
    // The pieces stand at the right end of what is free, so that they do not move with the title.
    col = end - all;
    let mut spots = Vec::new();
    for piece in &pieces {
        spots.extend(piece.spot.map(|spot| (Cells::new(col, cells.row, width(piece, labels), 1), spot)));
        let label = piece.label(labels);
        if !label.is_empty() {
            col = screen.print(col, cells.row, label, theme.dim, theme.panel) + 1;
        }
        col = screen.print(col, cells.row, &piece.value, piece.color, theme.panel) + 2;
    }
    spots
}

#[derive(Clone, Copy, PartialEq)]
enum Labels {
    Whole,
    Short,
    None,
}

impl Piece {
    fn label(&self, labels: Labels) -> &'static str {
        match labels {
            Labels::Whole => self.label,
            Labels::Short => self.short,
            Labels::None => "",
        }
    }
}

fn width(piece: &Piece, labels: Labels) -> i32 {
    let label = piece.label(labels).chars().count();
    (if label > 0 { label + 1 } else { 0 } + piece.value.chars().count()) as i32
}

fn pieces(theme: &Theme, top: &Top) -> Vec<Piece> {
    let Top { view, song, status, session, .. } = top;
    let piece = |rank, label, value: String, color| Piece { label, short: "", value, color, rank, spot: None };
    let for_mouse = |spot, piece: Piece| Piece { spot: Some(spot), ..piece };
    let shorter = |short, piece: Piece| Piece { short, ..piece };
    let playing = if status.playing { ("▶", theme.live) } else { ("■", theme.dim) };
    let place = if status.playing { theme.live } else { theme.text };
    let recording = match status.recording {
        Some((_, frames)) => {
            let seconds = frames as f64 / f64::from(status.sample_rate.max(1));
            (format!("● Rec {}", look::length(seconds)), theme.record)
        }
        None if session.record => ("● Rec".into(), theme.record),
        None => ("● Rec".into(), theme.faint),
    };
    let instrument = match song.instrument(session.instrument) {
        Some(instrument) => format!("{:02X} {}", instrument.number, fixed(&instrument.name, 14)),
        None => format!("{:02X} {}", session.instrument, fixed("none", 14)),
    };
    // A pattern on its own is told apart from the song.
    let what = if status.pattern.is_some() { "Pattern" } else { "Song" };
    vec![
        piece(8, "", fixed(view, 11), theme.accent),
        piece(1, "", playing.0.into(), playing.1),
        piece(0, fixed_word(what), position(song, status), place),
        piece(2, "Tempo", format!("{:6.2}", status.tempo), theme.text),
        for_mouse(TopSpot::Octave, shorter("Oct", piece(3, "Octave", session.octave.to_string(), theme.text))),
        for_mouse(TopSpot::Step, shorter("Step", piece(5, "Step", format!("{:<2}", session.step), theme.text))),
        for_mouse(TopSpot::Instrument, piece(4, "Instrument", instrument, theme.text)),
        for_mouse(TopSpot::Record, piece(6, "", recording.0, recording.1)),
        for_mouse(TopSpot::Follow, piece(7, "", "Follow".into(), if session.follow { theme.text } else { theme.faint })),
    ]
}

/// "Song" is as wide as "Pattern", so that nothing moves.
fn fixed_word(word: &'static str) -> &'static str {
    if word == "Song" { "   Song" } else { word }
}

/// Exactly so many characters.
fn fixed(text: &str, cols: usize) -> String {
    format!("{:cols$}", fit(text, cols as i32))
}

/// Where the engine is, as bar, beat and row, each from 1.
fn position(song: &Song, status: &Status) -> String {
    let pattern = status.pattern.and_then(|(id, row)| song.pattern(id).map(|pattern| (song.lpb_of(pattern), row)));
    let (rows_per_beat, rows) = match pattern {
        Some((lpb, row)) => (u64::from(lpb.max(1)), row),
        None => (u64::from(song.lpb.max(1)), status.beat * f64::from(song.lpb.max(1))),
    };
    // A beat that is a hair short of a row by rounding is in that row.
    let row = (rows + 1e-6).max(0.0) as u64;
    let beat = row / rows_per_beat;
    let bar = u64::from(song.beats_per_bar.max(1));
    format!("{:03}.{}.{:02}", beat / bar + 1, beat % bar + 1, row % rows_per_beat + 1)
}

/// Two bars, left above right.
fn draw_level(screen: &mut Screen, theme: &Theme, area: Rect, level: (f32, f32)) {
    let thick = (area.h / 2 - 2).max(1);
    for (y, level) in [(area.y + area.h / 2 - thick - 1, level.0), (area.y + area.h / 2 + 1, level.1)] {
        let db = 20.0 * level.abs().max(1e-6).log10();
        // From -60 to 0 dB; what goes over ends in a mark.
        let at = |db: f32| ((db / 60.0 + 1.0).clamp(0.0, 1.0) * (area.w - 6) as f32) as i32;
        screen.fill_rect(Rect::new(area.x, y, area.w - 6, thick), theme.raised);
        screen.fill_rect(Rect::new(area.x, y, at(db.min(-6.0)), thick), theme.audio);
        screen.fill_rect(Rect::new(area.x + at(-6.0), y, at(db) - at(-6.0), thick), theme.accent);
        let over = if level.abs() > 1.0 { theme.record } else { theme.raised };
        screen.fill_rect(Rect::new(area.right() - 5, y, 4, thick), over);
    }
}

/// The last line of every screen: the latest message, which dims with `age` (seconds since it was said), and at
/// the right a standing hint.
pub fn status_line(screen: &mut Screen, theme: &Theme, cells: Cells, message: Option<(&str, f64)>, hint: &str) {
    let cells = cells.line(0);
    screen.fill_cells(cells, ' ', theme.text, theme.panel);
    let mut end = cells.right() - 1;
    // The message comes before the hint where there is no room for both.
    let wanted = message.map_or(0, |(text, _)| text.chars().count() as i32);
    let hint_cols = hint.chars().count() as i32;
    if cells.cols >= wanted + hint_cols + 5 || wanted == 0 {
        screen.print_right(end, cells.row, hint, theme.dim, theme.panel);
        end -= hint_cols + 3;
    }
    if let Some((text, age)) = message {
        let faded = ((age - FRESH) / FADE).clamp(0.0, 1.0) as f32;
        let line = text.lines().next().unwrap_or("");
        screen.print(cells.col + 1, cells.row, &fit(line, end - cells.col - 1), theme.text.mix(theme.dim, faded), theme.panel);
    }
}
