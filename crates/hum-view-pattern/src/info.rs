//! The line under the rows: what the cursor is on, in words.

use crate::fields::{Field, Stop};
use crate::hear::instrument_of;
use crate::layout::param_name;
use crate::playing::{heard, row_now};
use crate::shape::track_name;
use crate::PatternView;
use hum_screen::{Cells, Screen};
use hum_song::{Column, Fx, Note, NoteCell, Pattern};
use hum_ui::{piano, Ctx};

impl PatternView {
    pub(crate) fn draw_info(&mut self, ctx: &mut Ctx, screen: &mut Screen, line: Cells, pattern: Option<&Pattern>) {
        let theme = ctx.theme;
        screen.fill_cells(line, ' ', theme.text, theme.panel);
        let end = pattern.map_or(line.col, |pattern| self.draw_place(ctx, screen, line, pattern));
        let hint = "Esc menu   F1 help";
        if line.right() - 1 - hint.len() as i32 >= end + 2 {
            screen.print_right(line.right() - 1, line.row, hint, theme.dim, theme.panel);
        }
    }

    /// Answers the column behind the text.
    fn draw_place(&self, ctx: &mut Ctx, screen: &mut Screen, line: Cells, pattern: &Pattern) -> i32 {
        let theme = ctx.theme;
        let Some(track) = pattern.tracks.get(self.cursor.track) else {
            return screen.print(line.col + 1, line.row, "No tracks: Ctrl+T adds one", theme.dim, theme.panel);
        };
        let place = format!("Track {} {}", self.cursor.track + 1, track.name);
        let mut col = line.col + 1;
        col = screen.print(col, line.row, &place, theme.text, theme.panel) + 3;
        let (what, value) = self.meaning(ctx, pattern);
        col = screen.print(col, line.row, &what, theme.dim, theme.panel);
        if !value.is_empty() {
            col = screen.print(col + 1, line.row, &value, theme.text, theme.panel);
        }
        if let Some(block) = self.mark.map(crate::block_edit::sorted) {
            let (columns, rows) = crate::block_edit::span(pattern, block);
            let plural = |count: usize| if count == 1 { "" } else { "s" };
            let text = format!("Block {} row{} by {} column{}", rows.len(), plural(rows.len()), columns.len(), plural(columns.len()));
            col = screen.print(col + 3, line.row, &text, theme.accent, theme.panel);
        }
        if let Some(text) = self.elsewhere(ctx, pattern) {
            col = screen.print(col + 3, line.row, &text, theme.live, theme.panel);
        }
        col
    }

    /// What plays, if this pattern does not.
    fn elsewhere(&self, ctx: &mut Ctx, pattern: &Pattern) -> Option<String> {
        let status = ctx.link().status();
        let song = ctx.song();
        if !status.playing || row_now(song, &status, pattern.id, None).is_some() {
            return None;
        }
        let mut plays: Vec<_> = match status.pattern {
            Some((alone, _)) => vec![alone],
            None => heard(song, status.beat).map(|(_, id)| id).collect(),
        };
        plays.dedup();
        let name = |id| song.patterns.iter().position(|other| other.id == id).map(|at| format!("{at:02X} {}", song.patterns[at].name));
        let names: Vec<_> = plays.into_iter().filter_map(name).take(3).collect();
        Some(if names.is_empty() { "Not playing now".into() } else { format!("Not playing now. Plays: {}", names.join(", ")) })
    }

    /// The field under the cursor and what is in it.
    fn meaning(&self, ctx: &mut Ctx, pattern: &Pattern) -> (String, String) {
        let song = ctx.song().clone();
        let at = self.cursor.place();
        if self.cursor.stop == Stop::Strip {
            let empty = pattern.tracks[at.track].columns.is_empty();
            return ((if empty { "No columns: Ctrl+Shift+N adds one" } else { "Folded: Alt+T opens it" }).to_owned(), String::new());
        }
        if let Some(Column::Param(param)) = self.cursor.on(pattern) {
            let machine = song.machine(param.target.machine).map_or("gone", |machine| &machine.name);
            let name = format!("{machine}: {}", param_name(&song, param.target));
            let cell = param.cells.get(at.row as usize).copied().unwrap_or_default();
            let value = cell.value.and_then(|value| {
                let plain = song.target(param.target).ok()?.plain(f64::from(value) / 65535.0);
                let text = ctx.link().param_text(param.target, plain).unwrap_or_else(|| format!("{plain:.3}"));
                Some(if cell.glide { format!("{text}, glides to the next value") } else { text })
            });
            return (name, value.unwrap_or_default());
        }
        let Ok(cell) = pattern.note(at) else { return Default::default() };
        let number = instrument_of(pattern, at);
        let instrument = || match song.instrument(number) {
            Some(_) => format!("{number:02X} {}", track_name(&song, number)),
            None => "none".to_owned(),
        };
        let percent = |value: u8, full: f32| format!("{:.0}%", 100.0 * f32::from(value) / full);
        match self.cursor.stop.field() {
            Field::Note => ("Note".to_owned(), note_meaning(&cell, &instrument())),
            Field::Instrument => ("Instrument".to_owned(), instrument()),
            Field::Volume => ("Volume, 00 to 7F".to_owned(), cell.volume.map_or(String::new(), |volume| percent(volume, 127.0))),
            Field::Pan => ("Pan, 00 to 80".to_owned(), cell.pan.map_or(String::new(), pan_meaning)),
            Field::Delay => {
                let value = if cell.delay == 0 { String::new() } else { format!("{} of a row late", percent(cell.delay, 256.0)) };
                ("Delay, 256ths of a row".to_owned(), value)
            }
            Field::Effect(which) => match cell.fx[usize::from(which)] {
                Fx { command: 0, .. } => ("Effect: a letter, then two digits".to_owned(), String::new()),
                fx => (format!("Effect {}", char::from(fx.command)), effect_name(fx.command).to_owned()),
            },
            _ => Default::default(),
        }
    }
}

fn note_meaning(cell: &NoteCell, instrument: &str) -> String {
    match cell.note {
        Note::Empty => String::new(),
        Note::Key(key) => format!("{} on {instrument}", piano::name(key)),
        Note::Off => "off".to_owned(),
        Note::Cut => "cut".to_owned(),
        Note::Fade => "fade".to_owned(),
    }
}

fn pan_meaning(pan: u8) -> String {
    let away = 100.0 * (f32::from(pan) - 64.0) / 64.0;
    match pan {
        64 => "middle".to_owned(),
        0..=63 => format!("{:.0}% left", -away),
        _ => format!("{away:.0}% right"),
    }
}

fn effect_name(letter: u8) -> &'static str {
    match letter {
        b'D' => "volume slide: x0 up, 0y down",
        b'E' => "pitch slide down",
        b'F' => "pitch slide up",
        b'G' => "slide to the note",
        b'H' => "vibrato: speed, depth",
        b'I' => "tremor: ticks on, ticks off",
        b'J' => "arpeggio: semitones, semitones",
        b'K' => "vibrato and volume slide",
        b'L' => "slide to the note and volume slide",
        b'M' => "volume of the column, 00 to 40",
        b'N' => "slide of the column's volume",
        b'O' => "start of the sample, in 256ths",
        b'P' => "pan slide",
        b'Q' => "strike again: volume change, ticks between",
        b'R' => "tremolo: speed, depth",
        b'S' => "special: Cx cuts after x ticks, Dx starts after x ticks",
        b'T' => "tempo",
        b'U' => "fine vibrato: speed, depth",
        b'V' => "master volume, 00 to 80",
        b'W' => "slide of the master volume",
        b'X' => "pan: 00 left, 80 middle, FF right",
        b'Y' => "panbrello: speed, depth",
        b'Z' => "the instrument's free parameter, 00 to 7F",
        _ => "does nothing",
    }
}
