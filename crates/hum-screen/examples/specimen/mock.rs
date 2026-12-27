//! A mock of the whole program: how the views that follow are meant to look.
//!
//! The rules it keeps: everything stands on the grid of 8 by 16. Areas are divided by lines one pixel
//! thick, not by boxes in boxes. Each area has one title bar, bright only where the keys go. Text is
//! in three strengths, colour is for signals, for the cursor and for what plays.

use crate::data::{ORDER, TRACKS};
use crate::{mock_lower, mock_machines};
use hum_screen::widgets::{Meter, Span, StatusLine, Tabs};
use hum_screen::{Align, Border, Cells, Color, Font, Rect, Screen, Theme};

/// Cells of a track: note, instrument, volume and effect with a space around each, and a line.
const TRACK: i32 = 16;
const CURSOR: i32 = 0x12;
const PLAYING: i32 = 0x0c;

/// `font` is for the pattern: with the small one twice as many rows are seen.
pub fn draw(s: &mut Screen, t: &Theme, font: Font) {
    s.clear(t.background);
    // Below the last whole row half a cell is left over.
    s.fill_rect(s.area(), t.panel);
    let all = s.cells();
    let (top, rest) = all.split_top(3);
    let (rest, status) = rest.split_bottom(1);
    let (upper, lower) = rest.split_top(41);
    let (left, machines) = upper.split_left(118);
    let (order, pattern) = left.split_left(17);
    let (sample, envelope) = lower.split_left(118);

    transport(s, t, top);
    order_list(s, t, order);
    pattern_editor(s, t, pattern, font);
    mock_machines::draw(s, t, machines);
    mock_lower::sample(s, t, sample);
    mock_lower::envelope(s, t, envelope);
    // The lines between the areas, last: they join where they meet.
    let line = |s: &mut Screen, at: Cells| s.rule_v(at.col, at.row, at.rows, Border::Single, t.grid, t.panel);
    line(s, Cells::new(order.right() - 1, order.row, 1, order.rows));
    line(s, Cells::new(machines.col - 1, machines.row, 1, upper.rows + lower.rows));

    StatusLine {
        left: vec![
            Span::new("Track 2 Break", t.text),
            Span::new("G-4 is slice 7 of break.wav", t.dim),
            Span::new("Ctrl+R render pattern   Ctrl+Shift+R record a cable   F1 help", t.dim),
        ],
        right: vec![Span::new("48000 Hz  5.3 ms", t.dim), Span::new("CPU 12%", t.text)],
    }
    .draw(s, t, status);
    s.hline(0, s.rect_of(status).y, s.width(), t.grid);
}

/// A title bar over an area. Gives what is below it.
pub fn title(s: &mut Screen, t: &Theme, area: Cells, name: &str, more: &str, active: bool) -> Cells {
    let (bar, below) = area.split_top(1);
    s.fill_cells(bar, ' ', t.text, t.raised);
    let after = s.print(bar.col + 1, bar.row, name, if active { t.accent } else { t.text }, t.raised);
    s.print(after + 2, bar.row, more, t.dim, t.raised);
    below
}

fn transport(s: &mut Screen, t: &Theme, area: Cells) {
    s.fill_cells(area, ' ', t.text, t.panel);
    s.fill_cells(Cells::new(0, 0, 5, 1), ' ', t.on_accent, t.accent);
    s.print(1, 0, "HUM", t.on_accent, t.accent);
    let after = s.print(6, 0, "warehouse 91", t.text, t.panel);
    s.print(after + 1, 0, "not saved", t.dim, t.panel);
    let mut tabs = Tabs::new(["F2 Pattern", "F3 Arrange", "F4 Machines", "F5 Sample", "F6 Instrument", "F7 Mixer", "F8 Files"]);
    tabs.draw(s, t, Cells::new(32, 0, 100, 1), false);

    s.print(1, 1, "▶ Play", t.live, t.panel);
    s.print(9, 1, "● Rec", t.faint, t.panel);
    let fields = [
        (18, "Position", "04:12", t.live), (34, "Pattern", "0A", t.text), (47, "Tempo", "172.00", t.text),
        (61, "Beat", "4", t.text), (69, "Octave", "4", t.text), (79, "Step", "1", t.text), (87, "Instrument", "03 Break", t.text),
        (108, "Time", "00:23.720", t.live),
    ];
    for (col, name, value, color) in fields {
        let after = s.print(col, 1, name, t.dim, t.panel);
        s.print(after + 1, 1, value, color, t.panel);
    }
    s.print(150, 1, "Master", t.dim, t.panel);
    for (row, level) in [(0, 0.62), (1, 0.55)] {
        let mut meter = Meter::new();
        meter.feed(level * 1.35, 0.0);
        meter.feed(level, 0.15);
        meter.draw(s, t, Cells::new(157, row, 34, 1));
        s.print_right(area.right() - 1, row, &format!("{:.1}", meter.level_db()), t.text, t.panel);
        s.print(191, row, ["L", "R"][row as usize], t.dim, t.panel);
    }
    s.rule_h(area.col, area.bottom() - 1, area.cols, Border::Single, t.grid, t.panel);
}

fn order_list(s: &mut Screen, t: &Theme, area: Cells) {
    let below = title(s, t, area, "Order", "14", false);
    s.fill_cells(below, ' ', t.text, t.panel);
    for (i, (pattern, name)) in (0..).zip(ORDER) {
        let line = below.line(1 + i);
        let (fg, dim, bg) = match i {
            4 => (t.live, t.live, t.play_row()),
            _ => (t.text, t.dim, t.panel),
        };
        s.fill_cells(Cells { cols: line.cols - 1, ..line }, ' ', fg, bg);
        s.print(line.col + 1, line.row, &format!("{i:02X}"), t.faint, bg);
        s.print(line.col + 4, line.row, &format!("{pattern:02X}"), fg, bg);
        s.print(line.col + 7, line.row, &name.chars().take(9).collect::<String>(), dim, bg);
    }
}

fn pattern_editor(s: &mut Screen, t: &Theme, area: Cells, font: Font) {
    let below = title(s, t, area, "Pattern 0A", "Break chop   64 rows   swing 54%", true);
    s.print_right(area.right() - 2, area.row, "6 of 9 tracks", t.dim, t.raised);
    let (head, rows) = below.split_top(2);
    let first = rows.col + 4;
    s.fill_cells(head, ' ', t.dim, t.panel);
    for (i, (name, _)) in (0..).zip(TRACKS) {
        let at = Cells::new(first + i * TRACK, head.row, TRACK - 1, 1);
        let here = i == 1;
        s.print(at.col + 1, at.row, &format!("{}", i + 1), t.dim, t.panel);
        s.print(at.col + 3, at.row, name, if here { t.accent } else { t.text }, t.panel);
        if i == 4 {
            s.print_right(at.right() - 1, at.row, "mute", t.record, t.panel);
        }
        // What the track plays now, as a line under its name.
        let level = [0.8, 0.9, 0.55, 0.35, 0.0, 0.0][i as usize];
        let bar = s.rect_of(Cells::new(at.col + 1, at.row + 1, 13, 1));
        s.fill_rect(Rect::new(bar.x, bar.y + 6, bar.w, 3), t.raised);
        s.fill_rect(Rect::new(bar.x, bar.y + 6, (f64::from(bar.w) * level) as i32, 3), t.audio);
    }
    let picture = s.rect_of(Cells { row: head.row, rows: head.rows + rows.rows, ..rows });
    s.with_font(font, |s| steps(s, t, rows.to_font(Font::Tall, font)));
    // Between the tracks, in every row: single pixels, so that the rows stay whole.
    for i in 0..TRACKS.len() as i32 {
        s.vline((first + i * TRACK) * 8 - 5, picture.y, picture.h, t.grid);
    }
}

fn steps(s: &mut Screen, t: &Theme, rows: Cells) {
    let first = rows.col + 4;
    s.fill_cells(rows, ' ', t.text, t.background);
    for i in 0..rows.rows.min(64) {
        let line = rows.line(i);
        let ground = match i {
            CURSOR => t.cursor_row(),
            PLAYING => t.play_row(),
            _ if i % 16 == 0 => t.raised,
            _ if i % 4 == 0 => t.panel,
            _ => t.background,
        };
        s.fill_cells(line, ' ', t.text, ground);
        let number = match i {
            CURSOR => t.accent,
            PLAYING => t.live,
            _ if i % 4 == 0 => t.text,
            _ => t.dim,
        };
        s.print(line.col + 1, line.row, &format!("{i:02X}"), number, ground);
        for (track, (_, notes)) in (0..).zip(TRACKS) {
            let col = first + track * TRACK;
            // The second half is the first once more.
            let entry = notes.iter().find(|note| i32::from_str_radix(&note[..2], 16) == Ok(if i < 0x28 { i } else { i - 0x20 }));
            let entry = entry.map_or("--- -- -- ---", |note| &note[3..]);
            step(s, t, col + 1, line.row, entry, ground);
        }
        if i == CURSOR {
            s.print(first + TRACK + 1, line.row, "D-4", t.on_accent, t.accent);
        }
    }
}

/// One step of a track. Empty places are dots, so that what is there stands out.
fn step(s: &mut Screen, t: &Theme, col: i32, row: i32, entry: &str, ground: Color) {
    let mut col = col;
    for (part, color) in entry.split(' ').zip([t.text, t.dim, t.note, t.audio]) {
        let empty = part.starts_with('-');
        let text = if empty { "·".repeat(part.len()) } else { part.to_string() };
        col = s.print(col, row, &text, if empty { t.faint } else { color }, ground) + 1;
    }
}

/// A label with its value to the right of it, for the lines of numbers over a picture.
pub fn value(s: &mut Screen, t: &Theme, at: Cells, name: &str, value: &str) {
    s.print_in(at, Align::Left, name, t.dim, t.panel);
    s.print_right(at.right(), at.row, value, t.text, t.panel);
}
