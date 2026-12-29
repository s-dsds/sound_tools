//! The pictures of a cable: what passes through it, and its curve.

use super::act::transfer;
use crate::levels::knob_now;
use crate::numbers::Numbers;
use crate::signal::{self, Signal};
use crate::{text, MachinesView};
use hum_screen::{Cells, Color, Font, Rect, Screen, Theme};
use hum_song::{CableId, CableKind, ParamTarget, Song};
use hum_ui::Ctx;

/// Frames that the oscilloscope shows: about 20 thousandths of a second.
const SCOPE: usize = 1024;
/// Frames that the dot picture shows.
const DOTS: usize = 1024;

/// A heading across, as the lists have it. Of what stands at its end, parts that have no room go. Gives the cells below.
fn section(screen: &mut Screen, theme: &Theme, cells: Cells, title: &str, end: &str) -> Cells {
    let (head, body) = cells.split_top(1);
    screen.fill_cells(head, ' ', theme.dim, theme.raised);
    screen.print(head.col, head.row, title, theme.text, theme.raised);
    let room = (head.cols as usize).saturating_sub(title.chars().count() + 1);
    let mut end = end;
    while end.chars().count() > room {
        end = end.rsplit_once("   ").map_or("", |(front, _)| front);
    }
    screen.print_right(head.right(), head.row, end, theme.dim, theme.raised);
    body
}

impl MachinesView {
    pub(super) fn draw_pictures(&mut self, ctx: &mut Ctx, screen: &mut Screen, area: Cells, song: &Song, id: CableId, focused: bool) {
        let Some(cable) = song.cable(id) else { return };
        let area = Cells { cols: area.cols - 1, ..area };
        let theme = ctx.theme;
        match &cable.kind {
            CableKind::Audio { .. } => sound(screen, theme, area, &self.signal, &self.numbers),
            CableKind::Notes { rule, .. } => {
                // The curve gets a square of a third, the strip the rest.
                let (top, bottom) = area.split_top((area.rows * 2 / 5).clamp(8, 18) + 1);
                let body = section(screen, theme, top, "Velocity", "in → out");
                let last = self.strip.last().map(|(_, velocity)| (velocity, rule.velocity.at(velocity)));
                self.panel.curve.draw(screen, theme, body, &rule.velocity, last, theme.note, focused);
                let bottom = Cells { row: bottom.row + 1, rows: bottom.rows - 1, ..bottom };
                let body = section(screen, theme, bottom, "Notes that pass", &self.strip.words());
                let strip = screen.rect_of(body);
                self.strip.draw(screen, theme, strip, rule, ctx.now);
            }
            CableKind::Control { knob, .. } => {
                let Some(curve) = transfer(cable) else { return };
                let input = knob_now(song, ctx.ws.link(), ParamTarget { machine: cable.from, param: *knob }).unwrap_or(0.0) as f32;
                let out = curve.at(input);
                let words = if area.cols < 32 {
                    format!("{} is {}", text::percent(input), text::percent(out))
                } else {
                    format!("{} here is {} there", text::percent(input), text::percent(out))
                };
                let (top, rest) = area.split_top(((area.cols - 20) / 2 + 1).min(area.rows));
                let body = section(screen, theme, top, "Curve", &words);
                self.panel.curve.draw(screen, theme, body, curve, Some((input, out)), theme.control, focused);
                if rest.rows > 5 {
                    let below = Cells { row: rest.row + 1, rows: (rest.rows - 1).min(12), ..rest };
                    let body = section(screen, theme, below, "Values", &format!("last {} s", crate::trace::SPAN));
                    let place = screen.rect_of(body);
                    self.trace.draw(screen, theme, place, ctx.now);
                }
            }
        }
    }
}

fn sound(screen: &mut Screen, theme: &Theme, area: Cells, signal: &Signal, numbers: &Numbers) {
    let rows = area.rows;
    // Two pictures one can read are better than three heads without any.
    let level = if rows < 12 { rows / 2 } else { (rows / 4).clamp(5, 12) };
    let scope = if rows < 12 { rows - level } else { (rows - level) * 9 / 20 };
    let (top, rest) = area.split_top(scope);
    let (middle, bottom) = rest.split_top(rows - level - scope);

    let body = section(screen, theme, top, "Wave", &format!("{} ms", SCOPE * 1000 / signal.rate as usize));
    let place = screen.rect_of(body);
    oscilloscope(screen, theme, Rect { h: place.h - 4, ..place }, signal);

    if middle.rows > 0 {
        let loudest = signal.bands.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1)).filter(|(_, db)| **db > signal::FLOOR + 6.0);
        let words = loudest.map_or_else(String::new, |(band, _)| {
            let hertz = signal::frequency(band as f32 + 0.5);
            if hertz < 1000.0 { format!("peak {hertz:.0} Hz") } else { format!("peak {:.1} kHz", hertz / 1000.0) }
        });
        let body = section(screen, theme, middle, "Spectrum", &words);
        let place = screen.rect_of(body);
        spectrum(screen, theme, Rect { h: place.h - 4, ..place }, signal);
    }

    level_of(screen, theme, bottom, signal, numbers);
}

/// How loud it is: a line of numbers, and pictures as far as there is room.
pub(super) fn level_of(screen: &mut Screen, theme: &Theme, area: Cells, signal: &Signal, numbers: &Numbers) {
    let now = signal.history().next_back().unwrap_or(signal::FLOOR);
    let db = |db: f32| if db <= signal::FLOOR { "silent".to_owned() } else { format!("{db:.1} dB") };
    let body = section(screen, theme, area, "Level", &format!("now {}   held {}", db(now), db(signal.held())));
    let (line, body) = body.split_top(1);
    let ground = theme.panel;
    let mut col = line.col;
    for (n, (label, value)) in numbers.words(line.cols as usize).iter().enumerate() {
        col += if n > 0 { 2 } else { 0 };
        screen.print(col, line.row, label, theme.dim, ground);
        col += label.chars().count() as i32 + 1;
        screen.print(col, line.row, value, theme.text, ground);
        col += value.chars().count() as i32;
    }
    if body.rows < 1 {
        return;
    }
    let place = screen.rect_of(body);
    let side = place.h.min(place.w / 3);
    history(screen, theme, Rect { w: place.w - side - 8, ..place }, signal);
    dots(screen, theme, Rect::new(place.right() - side, place.y, side, place.h), signal);
}

fn oscilloscope(screen: &mut Screen, theme: &Theme, area: Rect, signal: &Signal) {
    screen.fill_rect(area, theme.background);
    let (middle, half) = (area.y + area.h / 2, (area.h / 2 - 1) as f32);
    for i in 1..8 {
        screen.vline(area.x + area.w * i / 8, area.y, area.h, theme.raised);
    }
    screen.hline(area.x, middle, area.w, theme.grid);
    let frames = signal.frames();
    if frames.len() < 2 {
        return;
    }
    let start = signal.trigger(SCOPE);
    let y = |value: f32| middle - (value.clamp(-1.0, 1.0) * half) as i32;
    // Each column goes from the lowest to the highest value it covers, and joins the one before.
    let mut last = y((frames[start][0] + frames[start][1]) / 2.0);
    for x in 0..area.w {
        let from = start + x as usize * SCOPE / area.w as usize;
        let to = (start + (x as usize + 1) * SCOPE / area.w as usize).max(from + 1);
        let Some(part) = frames.get(from..to.min(frames.len())).filter(|part| !part.is_empty()) else { break };
        let (mut top, mut bottom) = (last, last);
        for frame in part {
            last = y((frame[0] + frame[1]) / 2.0);
            (top, bottom) = (top.min(last), bottom.max(last));
        }
        screen.vline(area.x + x, top, bottom - top + 1, theme.audio);
    }
}

fn spectrum(screen: &mut Screen, theme: &Theme, area: Rect, signal: &Signal) {
    screen.fill_rect(area, theme.background);
    let floor = area.bottom() - 10;
    let height = area.h - 11;
    for db in [-12, -24, -36, -48, -60] {
        screen.hline(area.x, floor - ((db as f32 / signal::FLOOR * -1.0 + 1.0) * height as f32) as i32, area.w, theme.raised);
    }
    let edge = |band: f32| area.x + (band / signal::BANDS as f32 * area.w as f32).round() as i32;
    for (band, db) in signal.bands.iter().enumerate() {
        let (from, to) = (edge(band as f32), edge(band as f32 + 1.0));
        let size = ((1.0 - db / signal::FLOOR).clamp(0.0, 1.0) * height as f32) as i32;
        screen.fill_rect(Rect::new(from, floor - size, to - from - 1, size), theme.audio);
    }
    screen.hline(area.x, floor, area.w, theme.grid);
    screen.with_font(Font::Dense, |screen| {
        for (hertz, name) in [(100.0, "100"), (1000.0, "1k"), (10_000.0, "10k")] {
            let x = edge(signal::band_of(hertz));
            screen.vline(x, floor, 4, theme.dim);
            if x + 3 + name.len() as i32 * 8 <= area.right() {
                screen.print_px(x + 3, floor + 2, name, theme.dim, Color::NONE);
            }
        }
    });
}

fn history(screen: &mut Screen, theme: &Theme, area: Rect, signal: &Signal) {
    screen.fill_rect(area, theme.background);
    let y = |db: f32| area.y + ((db / signal::FLOOR).clamp(0.0, 1.0) * (area.h - 1) as f32) as i32;
    for db in [-12.0, -24.0, -36.0, -48.0, -60.0] {
        screen.hline(area.x, y(db), area.w, theme.raised);
    }
    // One pixel for each step, the newest at the right. Neighbours of one height are one rectangle: many thin lines
    // cost much more.
    let mut steps = signal.history().rev().take(area.w.max(0) as usize).map(y).peekable();
    let mut right = area.right();
    while let Some(top) = steps.next() {
        let mut wide = 1;
        while steps.next_if_eq(&top).is_some() {
            wide += 1;
        }
        right -= wide;
        screen.fill_rect(Rect::new(right, top, wide, area.bottom() - top), theme.audio);
    }
    let held = signal.held();
    if held > signal::FLOOR {
        screen.hline(area.x, y(held), area.w, if held > 0.0 { theme.record } else { theme.live });
    }
}

/// Left against right: a line straight up is the same on both sides, one that lies down is opposite.
fn dots(screen: &mut Screen, theme: &Theme, area: Rect, signal: &Signal) {
    screen.fill_rect(area, theme.background);
    let (x, y) = area.center();
    screen.vline(x, area.y, area.h, theme.raised);
    screen.hline(area.x, y, area.w, theme.raised);
    let half = (area.w.min(area.h) / 2 - 1) as f32;
    screen.push_clip(area);
    let ink = theme.live.alpha(150);
    for frame in signal.frames().iter().rev().take(DOTS) {
        let (side, mid) = ((frame[1] - frame[0]) * 0.5, (frame[0] + frame[1]) * 0.5);
        screen.pixel(x + (side * half) as i32, y - (mid * half) as i32, ink);
    }
    screen.pop_clip();
}
