//! The line about the pattern, and the names over the tracks and columns.

use crate::draw::Spot;
use crate::fields::Field;
use crate::layout::{name_lines, param_name, ColumnBox, Grid, TrackBox};
use crate::shape::track_name;
use crate::PatternView;
use hum_link::Point;
use hum_screen::{Align, Cells, Color, Rect, Screen, Theme};
use hum_song::{Column, MachineId, Pattern, Song};
use hum_ui::Ctx;

/// In a window with fewer columns the program's top line has no room for all that typing depends on.
const TOP_SAYS_IT: i32 = 110;
/// The quietest level that a meter shows, in dB.
const FLOOR: f32 = -48.0;
/// How much of a level is left after a frame.
const FALL: f32 = 0.86;

impl PatternView {
    pub(crate) fn draw_header(&mut self, ctx: &mut Ctx, screen: &mut Screen, line: Cells) {
        let theme = ctx.theme;
        screen.fill_cells(line, ' ', theme.text, theme.panel);
        self.places.header.clear();
        let session = ctx.session.clone();
        let song = ctx.song().clone();
        let mut col = line.col + 1;
        let mut item = |screen: &mut Screen, spot: Spot, label: &str, value: &str, color: Color| {
            let start = col;
            col = screen.print(col, line.row, label, theme.dim, theme.panel);
            col = screen.print(col + 1, line.row, value, color, theme.panel);
            self.places.header.push((Cells::new(start, line.row, col - start, 1), spot));
            col += 3;
        };
        if let Some(pattern) = self.pattern.and_then(|id| song.pattern(id)) {
            let index = song.patterns.iter().position(|other| other.id == pattern.id).unwrap_or(0);
            // A new one is called "Pattern 01": the word and the number are there already.
            let name = Some(pattern.name.as_str()).filter(|name| *name != format!("Pattern {index:02X}"));
            item(screen, Spot::Pattern, "Pattern", format!("{index:02X} {}", name.unwrap_or("")).trim_end(), theme.accent);
            item(screen, Spot::Rows, "Rows", &pattern.rows.to_string(), theme.text);
            item(screen, Spot::RowsPerBeat, "Beat", &song.lpb_of(pattern).to_string(), theme.text);
        }
        if line.cols >= TOP_SAYS_IT {
            return;
        }
        // In the order of what typing depends on most. What does not fit whole is left out.
        let on = |is_on: bool, color: Color| if is_on { color } else { theme.faint };
        col = screen.print(col, line.row, "● Rec", on(session.record, theme.record), theme.panel) + 2;
        let instrument = format!("{:02X}", session.instrument);
        for (label, value) in [("In", instrument), ("Oct", session.octave.to_string()), ("Step", session.step.to_string())] {
            if col + (label.len() + 1 + value.len()) as i32 > line.right() {
                break;
            }
            col = screen.print(col, line.row, label, theme.dim, theme.panel) + 1;
            col = screen.print(col, line.row, &value, theme.text, theme.panel) + 2;
        }
    }

    /// At the right end of the header: which tracks are seen, if not all are.
    fn draw_seen(&self, theme: &Theme, screen: &mut Screen, pattern: &Pattern, grid: &Grid) {
        let (left, right) = (grid.left, grid.left + grid.room());
        let seen = || grid.layout.tracks.iter().filter(|track| track.at >= left && track.at + track.width <= right);
        let (Some(first), Some(last)) = (seen().next(), seen().last()) else { return };
        if seen().count() == pattern.tracks.len() {
            return;
        }
        let text = format!("{} Tracks {} to {} of {} {}", '◂', first.track + 1, last.track + 1, pattern.tracks.len(), '▸');
        if grid.heads.right() - text.chars().count() as i32 >= self.header_end() {
            screen.print_right(grid.heads.right(), grid.heads.row - 1, &text, theme.dim, theme.panel);
        }
    }

    pub(crate) fn draw_heads(&mut self, ctx: &mut Ctx, screen: &mut Screen, song: &Song, pattern: &Pattern, grid: &Grid) {
        let theme = ctx.theme;
        self.draw_seen(theme, screen, pattern, grid);
        self.measure(ctx, song, pattern);
        let heads = tracks_part(grid);
        let clip = screen.rect_of(heads);
        screen.clipped(clip, |screen| {
            for track in in_sight(grid) {
                let content = &pattern.tracks[track.track];
                let is_here = self.cursor.track == track.track;
                let (number, name) = match (is_here, content.muted) {
                    (true, _) => (theme.accent, theme.accent),
                    (_, true) => (theme.faint, theme.faint),
                    _ => (theme.dim, theme.text),
                };
                head(screen, theme, song, pattern, grid, track, (number, name));
                if let Some(level) = self.level_of(song, content.instrument) {
                    let bar = screen.rect_of(Cells::new(grid.col(track.at), heads.bottom() - 1, track.width, 1));
                    meter(screen, theme, Rect { y: bar.y + 6, h: 2, ..bar }, if content.muted { 0.0 } else { level });
                }
            }
            for column in grid.layout.columns.iter() {
                let is_here = (column.track, column.column) == (self.cursor.track, self.cursor.column);
                self.draw_column_head(theme, screen, song, pattern, grid, column, is_here);
            }
        });
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_column_head(
        &self, theme: &Theme, screen: &mut Screen, song: &Song, pattern: &Pattern, grid: &Grid, column: &ColumnBox, is_here: bool,
    ) {
        let written = |field: Field| match field {
            Field::Volume => self.mask.volume && self.last.loudness().is_some(),
            Field::Pan => self.mask.pan && self.last.pan.is_some(),
            Field::Effect(0) => self.mask.effect && self.last.fx.command != 0,
            _ => false,
        };
        let color = |field: Field| match () {
            _ if is_here && self.cursor.stop.field() == field => theme.accent,
            // What goes along with the next note is lit.
            _ if is_here && written(field) => theme.text,
            _ if is_here => theme.dim,
            _ => theme.faint,
        };
        column_head(screen, song, pattern, grid, column, color);
    }

    /// Asks the engine for the levels of the machines that the tracks play, once for each.
    fn measure(&mut self, ctx: &mut Ctx, song: &Song, pattern: &Pattern) {
        let levels = &mut self.places.levels;
        levels.iter_mut().for_each(|(_, level)| *level *= FALL);
        for instrument in pattern.tracks.iter().filter_map(|track| song.instrument(track.instrument)) {
            let machine = instrument.machine;
            if !levels.iter().any(|(id, _)| *id == machine) {
                levels.push((machine, 0.0));
            }
        }
        let silenced = song.silenced_by_solo();
        for (machine, level) in levels.iter_mut() {
            let (left, right) = ctx.ws.link().level(Point::Machine { machine: *machine, port: 0 });
            // One that a solo cuts off runs on, but nothing of it is heard.
            if !silenced.contains(machine) {
                *level = level.max(left).max(right);
            }
        }
        levels.retain(|(id, _)| song.machine(*id).is_some());
    }

    /// A meter still shows something: it has to be drawn until it has fallen.
    pub(crate) fn meters_move(&self) -> bool {
        let floor = 10f32.powf(FLOOR / 20.0);
        self.places.levels.iter().any(|(_, level)| *level > floor)
    }

    fn level_of(&self, song: &Song, number: u8) -> Option<f32> {
        let machine: MachineId = song.instrument(number)?.machine;
        self.places.levels.iter().find(|(id, _)| *id == machine).map(|(_, level)| *level)
    }
}

/// The part of the heads that lies over the tracks.
fn tracks_part(grid: &Grid) -> Cells {
    grid.heads.split_left(grid.numbers).1
}

fn in_sight(grid: &Grid) -> impl Iterator<Item = &TrackBox> {
    let (left, right) = (grid.left, grid.left + grid.room());
    grid.layout.tracks.iter().filter(move |track| track.at + track.width > left && track.at < right)
}

/// The number and name of a track, and the instrument below them.
fn head(screen: &mut Screen, theme: &Theme, song: &Song, pattern: &Pattern, grid: &Grid, track: &TrackBox, colors: (Color, Color)) {
    let content = &pattern.tracks[track.track];
    let line = |row: i32| Cells::new(grid.col(track.at), grid.heads.row + row, track.width, 1);
    let (number, name) = colors;
    let mut digits = [0u8; 4];
    let digits = decimal(track.track + 1, &mut digits);
    if track.strip {
        // Folded: the number, and the name from top to bottom would be too much.
        screen.print_in(line(0), Align::Left, digits, name, Color::NONE);
        return;
    }
    screen.print(line(0).col, line(0).row, digits, number, Color::NONE);
    let after = digits.len() as i32 + 1;
    let mute = if content.muted { 5 } else { 0 };
    let room = line(0).split_left(after).1.split_right(mute).0;
    screen.print_in(room, Align::Left, &content.name, name, Color::NONE);
    if content.muted {
        screen.print_right(line(0).right(), line(0).row, "mute", theme.accent, Color::NONE);
    }
    // Values of another machine than the track's have its name above them.
    let own = song.instrument(content.instrument).map(|instrument| instrument.machine);
    let mut end = line(1).right();
    let mut last = own;
    for column in grid.layout.columns.iter().filter(|column| column.track == track.track) {
        let Column::Param(param) = &content.columns[column.column] else { continue };
        if last == Some(param.target.machine) {
            continue;
        }
        last = Some(param.target.machine);
        let col = grid.col(column.at);
        end = end.min(col - 1);
        let machine = song.machine(param.target.machine).map_or("gone", |machine| &machine.name);
        screen.print_in(Cells::new(col, line(1).row, line(1).right() - col, 1), Align::Left, machine, theme.dim, Color::NONE);
    }
    if song.instrument(content.instrument).is_some() {
        let room = Cells { cols: end - line(1).col, ..line(1) };
        let instrument = track_name(song, content.instrument);
        // The number alone says enough where the track is called like its instrument.
        let text = if instrument == content.name { String::new() } else { instrument };
        screen.print_in(room, Align::Left, &format!("{:02X} {text}", content.instrument), theme.dim, Color::NONE);
    }
}

fn column_head(screen: &mut Screen, song: &Song, pattern: &Pattern, grid: &Grid, column: &ColumnBox, color: impl Fn(Field) -> Color) {
    // Over the meters.
    let row = grid.heads.bottom() - 2;
    let col = grid.col(column.at);
    match &pattern.tracks[column.track].columns[column.column] {
        Column::Param(param) => {
            let (above, name) = name_lines(param_name(song, param.target), column.width);
            for (row, text) in [(row - 1, above), (row, name)].into_iter().filter(|(_, text)| !text.is_empty()) {
                screen.print_in(Cells::new(col, row, column.width, 1), Align::Left, text, color(Field::Value), Color::NONE);
            }
        }
        Column::Notes(_) => {
            for (field, at, width) in column.fields.iter() {
                let text = match field {
                    Field::Note => "not",
                    Field::Instrument => "in",
                    Field::Volume => "vo",
                    Field::Pan => "pa",
                    Field::Delay => "de",
                    Field::Effect(0) => "fx",
                    Field::Effect(_) => "fx2",
                    _ => "",
                };
                screen.print(col + at, row, &text[..text.len().min(width as usize)], color(field), Color::NONE);
            }
        }
    }
}

/// The heads of the pattern that is shown beside: names only, dimmed.
pub fn draw_quiet_heads(theme: &Theme, screen: &mut Screen, song: &Song, pattern: &Pattern, grid: &Grid) {
    let clip = screen.rect_of(tracks_part(grid));
    screen.clipped(clip, |screen| {
        in_sight(grid).for_each(|track| head(screen, theme, song, pattern, grid, track, (theme.faint, theme.dim)));
        grid.layout.columns.iter().for_each(|column| column_head(screen, song, pattern, grid, column, |_| theme.faint));
    });
}

fn meter(screen: &mut Screen, theme: &Theme, bar: Rect, level: f32) {
    screen.fill_rect(bar, theme.raised);
    let db = 20.0 * level.max(1e-6).log10();
    let share = ((db - FLOOR) / -FLOOR).clamp(0.0, 1.0);
    screen.fill_rect(Rect { w: (share * bar.w as f32) as i32, ..bar }, theme.live);
}

fn decimal(mut number: usize, digits: &mut [u8; 4]) -> &str {
    let mut start = digits.len();
    loop {
        start -= 1;
        digits[start] = b'0' + (number % 10) as u8;
        number /= 10;
        if number == 0 || start == 0 {
            return std::str::from_utf8(&digits[start..]).unwrap_or("");
        }
    }
}
