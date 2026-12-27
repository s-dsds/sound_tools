//! What the instrument list looks like.

use super::edit;
use super::roster::{feed, sounds, Asking, Roster};
use crate::look::{self, count, fit, part};
use hum_screen::widgets::panel;
use hum_screen::{Cells, Color, Screen, Theme};
use hum_song::{Instrument, MachineKind, Song};
use hum_ui::Ctx;

/// Cells of the level mark.
const LEVEL: i32 = 12;

/// Where the columns begin and how wide they are.
struct Columns {
    name: (i32, i32),
    machine: (i32, i32),
    kind: (i32, i32),
    transpose: (i32, i32),
    level: (i32, i32),
}

impl Columns {
    /// In a narrow place the kind goes first, then the level.
    fn new(cells: Cells) -> Self {
        let level = if cells.cols >= 56 { LEVEL + 2 } else { 0 };
        let free = (cells.cols - 4 - 5 - level).max(3);
        let (name, machine) = if free >= 48 { (free * 2 / 5, free * 3 / 10) } else { (free / 2, free - free / 2) };
        let kind = free - name - machine;
        let start = [cells.col + 4, cells.col + 4 + name, cells.col + 4 + name + machine];
        let transpose = start[2] + kind;
        // Two cells between the columns.
        let wide = |cols: i32| (cols - 2).max(0);
        Self {
            name: (start[0], wide(name)),
            machine: (start[1], wide(machine)),
            kind: (start[2], wide(kind)),
            transpose: (transpose, 4),
            level: (transpose + 6, (level - 1).max(0)),
        }
    }
}

impl Roster {
    /// The list with the bar above it.
    pub fn draw(&mut self, ctx: &mut Ctx, screen: &mut Screen, cells: Cells, active: bool) {
        feed(self, ctx);
        let song = ctx.song().clone();
        let theme = ctx.theme;
        let info = count(song.instruments.len(), "instrument", "instruments");
        let inside = part(screen, theme, cells, "Instruments", &info, active).inset_xy(1, 0);
        let (head, mut rows) = inside.split_top(1);
        self.place = screen.rect_of(rows);
        self.row_height = screen.font().height();
        self.bar.set_range(song.instruments.len(), rows.rows.max(0) as usize);
        let row = Self::row(ctx);
        if self.shown != Some(ctx.session.instrument) {
            self.shown = Some(ctx.session.instrument);
            self.bar.reveal(row.unwrap_or(0));
        }
        if self.bar.is_needed() {
            let (left, bar) = rows.split_right(1);
            self.bar.draw(screen, theme, bar, active);
            rows = Cells { cols: left.cols - 1, ..left };
            self.place = screen.rect_of(rows);
        }
        let columns = Columns::new(rows);
        let titles =
            [("Name", columns.name), ("Machine", columns.machine), ("Kind", columns.kind), ("Up", columns.transpose), ("Level", columns.level)];
        screen.print(head.col, head.row, "Nr", theme.faint, theme.panel);
        for (title, (col, cols)) in titles {
            screen.print(col, head.row, &fit(title, cols), theme.faint, theme.panel);
        }
        if song.instruments.is_empty() {
            let words = "None yet. Insert adds one for a machine that plays notes";
            screen.print(rows.col, rows.row + 1, &fit(words, rows.cols), theme.dim, theme.panel);
        }
        for i in 0..rows.rows {
            let at = self.bar.position() + i as usize;
            let Some(instrument) = song.instruments.get(at) else { break };
            let line = rows.line(i);
            let selected = row == Some(at);
            let (fg, dim, bg) = match (selected, active) {
                (true, true) => (theme.on_accent, theme.on_accent, theme.accent),
                (true, false) => (theme.accent, theme.dim, theme.raised),
                _ => (theme.text, theme.dim, theme.panel),
            };
            screen.fill_cells(line, ' ', fg, bg);
            self.draw_row(&song, screen, theme, line, &columns, instrument, (fg, dim, bg));
        }
        if let Some((number, to)) = self.drag.filter(|(_, to)| Some(*to) != row) {
            // A line where the row would go.
            let below = row.is_some_and(|row| to > row);
            let line = rows.line((to - self.bar.position().min(to)) as i32 + i32::from(below));
            let area = screen.rect_of(line);
            if song.instrument(number).is_some() && rows.contains(line.col, line.row - i32::from(below)) {
                screen.fill_rect(hum_screen::Rect::new(area.x, area.y - 1, area.w, 2), theme.accent);
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_row(
        &mut self,
        song: &Song,
        screen: &mut Screen,
        theme: &Theme,
        line: Cells,
        columns: &Columns,
        instrument: &Instrument,
        (fg, dim, bg): (Color, Color, Color),
    ) {
        let print = |screen: &mut Screen, (col, cols): (i32, i32), text: &str, color| {
            screen.print(col, line.row, &fit(text, cols), color, bg);
        };
        screen.print(line.col, line.row, &format!("{:02X}", instrument.number), dim, bg);
        print(screen, columns.name, &instrument.name, fg);
        let Some(machine) = song.machine(instrument.machine) else {
            return print(screen, columns.machine, "its machine is gone", dim);
        };
        print(screen, columns.machine, &machine.name, fg);
        print(screen, columns.kind, machine.kind.word(), dim);
        if instrument.transpose != 0 {
            print(screen, columns.transpose, &format!("{:+}", instrument.transpose), dim);
        }
        if columns.level.1 > 0 {
            let cells = Cells::new(columns.level.0, line.row, columns.level.1, 1);
            if machine.muted {
                print(screen, columns.level, "muted", dim);
            } else if let Some(meter) = self.meters.get_mut(&machine.id).filter(|meter| sounds(meter)) {
                meter.draw(screen, theme, cells);
            }
        }
    }

    /// The question that is open, on top of everything.
    pub fn draw_asking(&mut self, screen: &mut Screen, theme: &Theme, area: Cells) {
        match &mut self.asking {
            Some(Asking::Name(_, prompt) | Asking::Number(_, prompt)) => prompt.draw(screen, theme),
            Some(Asking::Follow(.., prompt)) => prompt.draw(screen, theme),
            Some(Asking::Machine(_, list)) => {
                let cells = area.centered(60, (list.items().len() as i32 + 4).clamp(6, 24));
                let inside = panel(screen, theme, cells, "An instrument for which machine?", true);
                let (rows, hint) = inside.inset_xy(1, 0).split_bottom(1);
                list.draw(screen, theme, rows, true);
                look::hints(screen, theme, hint, &[("Enter", "add"), ("Esc", "cancel")]);
            }
            None => {}
        }
    }
}

/// Everything about one instrument: its machine, where that comes from, and which patterns play it.
pub fn details(song: &Song, screen: &mut Screen, theme: &Theme, cells: Cells, instrument: &Instrument) {
    let title = format!("{:02X} {}", instrument.number, instrument.name);
    let inside = part(screen, theme, cells, &title, "", false).inset_xy(1, 0);
    let mut row = 1;
    let mut say = |screen: &mut Screen, label: &str, value: &str| {
        if row < inside.rows {
            let (left, right) = inside.line(row).split_left(15);
            look::label(screen, theme, left, label);
            screen.print(right.col, right.row, &fit(value, right.cols), theme.text, theme.panel);
        }
        row += 1;
    };
    if let Some(machine) = song.machine(instrument.machine) {
        say(screen, "Machine", &machine.name);
        say(screen, "Kind", machine.kind.word());
        if let MachineKind::Plugin(plugin) = &machine.kind {
            say(screen, "Plugin", &plugin.id);
            if !plugin.path.is_empty() {
                say(screen, "File", &look::fit_end(&plugin.path, inside.cols - 15));
            }
        }
        let param = |id: Option<u32>| id.and_then(|id| machine.param(id)).map_or("nothing", |param| &param.name);
        say(screen, "Oxx moves", param(instrument.offset_param));
        let free = instrument.z_param.and_then(|target| song.target(target).ok()).map_or("nothing", |param| &param.name);
        say(screen, "Zxx moves", free);
        say(screen, "Parameters", &machine.params.iter().filter(|param| !param.hidden).count().to_string());
    } else {
        say(screen, "Machine", "gone");
    }
    let semitones = match instrument.transpose {
        0 => "as written".to_owned(),
        by => format!("{by:+} {}", if by.abs() == 1 { "semitone" } else { "semitones" }),
    };
    say(screen, "Plays", &semitones);
    row += 1;
    let users: Vec<_> = song.patterns.iter().filter(|pattern| pattern.names_instrument(instrument.number)).collect();
    if row < inside.rows {
        let words = if edit::is_named(song, instrument.number) { "Patterns that name it" } else { "No pattern names it" };
        screen.print(inside.col, inside.row + row, &fit(words, inside.cols), theme.dim, theme.panel);
    }
    for pattern in users {
        row += 1;
        if row >= inside.rows {
            break;
        }
        screen.print(inside.col, inside.row + row, &fit(&pattern.name, inside.cols), theme.text, theme.panel);
    }
}
