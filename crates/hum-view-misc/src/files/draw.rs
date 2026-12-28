//! What the files screen looks like: a line to type in, the places, the files, and the sound one is on.

use super::browser::{Asking, Browser, Purpose, Row, Zone};
use super::folder::{bytes, State};
use super::preview;
use crate::look::{self, count, fit_end, part};
use hum_screen::{Align, Cells, Color, Screen};
use hum_ui::Ctx;

/// The most rows a waveform has.
const WAVE: i32 = 16;
/// So many columns the places, the files and a sound beside each other need.
const THREE: i32 = 120;
/// So many the choices for raw bytes need.
const RAW: i32 = 39;

impl Browser {
    pub fn draw(&mut self, ctx: &mut Ctx, screen: &mut Screen, area: Cells) {
        self.tick(ctx);
        let theme = ctx.theme;
        let (top, rest) = area.split_top(3);
        screen.fill_cells(top, ' ', theme.text, theme.panel);
        let path = self.folder.path.display().to_string();
        let room = top.cols - self.title.chars().count() as i32 - 5;
        look::bar(screen, theme, top, &self.title, &fit_end(&path, room), false);
        let (label, field) = top.line(1).inset_xy(1, 0).split_left(9);
        let saving = matches!(self.purpose, Purpose::Save { .. });
        look::label(screen, theme, label, if saving { "Name" } else { "Go to" });
        let (field, note) = field.split_left(72.min(field.cols));
        self.field.draw(screen, theme, field, self.zone == Zone::Field);
        let what = if saving { "a name, or a path to go to" } else { "a path or a name" };
        if note.cols > 2 {
            screen.print(note.col + 2, note.row, &look::fit(what, note.cols - 3), theme.faint, theme.panel);
        }

        let (body, hint) = rest.split_bottom(1);
        let import = self.purpose == Purpose::Import;
        let (places, files, side) = if import && area.cols < THREE {
            // The places take turns with the files.
            let (left, side) = body.split_right(if self.raw_on { RAW } else { (area.cols * 2 / 5).max(28) });
            if self.zone == Zone::Places { (left, Cells::default(), side) } else { (Cells::default(), left, side) }
        } else {
            let (places, body) = body.split_left((area.cols / 5).clamp(20, 32));
            let (files, side) = if import { body.split_left(body.cols * 3 / 5) } else { (body, Cells::default()) };
            (places, files, side)
        };
        // One column between the parts shows the ground.
        self.draw_places(ctx, screen, Cells { cols: places.cols - 1, ..places });
        self.draw_files(ctx, screen, Cells { cols: files.cols - i32::from(import), ..files });
        if import {
            self.draw_side(ctx, screen, side);
        }
        look::hints(screen, theme, hint, &self.hint_words());

        if let Some(popup) = &mut self.popup {
            popup.draw(screen, theme);
        }
        match &mut self.asking {
            Some(Asking::WriteOver(_, prompt)) => prompt.draw(screen, theme),
            Some(Asking::NewFolder(prompt)) => prompt.draw(screen, theme),
            None => {}
        }
    }

    fn hint_words(&self) -> Vec<(&'static str, &'static str)> {
        let enter = match (self.zone, &self.purpose) {
            (Zone::Field, Purpose::Save { .. }) => "write it",
            (Zone::Field, _) => "go there",
            (_, Purpose::Folder) => "go in",
            _ => "choose",
        };
        let mut words = vec![("Enter", enter)];
        match self.zone {
            Zone::Raw => words.extend([("Up Down", "field"), ("Left Right", "change")]),
            _ if self.purpose == Purpose::Folder => words.push(("Ctrl+Enter", "take this folder")),
            Zone::Files if self.purpose == Purpose::Import => {
                words.extend([("Space", "hear"), ("Ctrl+B", if self.raw_on { "as audio" } else { "as raw bytes" })]);
            }
            _ => {}
        }
        words.extend([("Backspace", "up"), ("Tab", "next part"), ("Esc", "all commands")]);
        words
    }

    fn draw_places(&mut self, ctx: &Ctx, screen: &mut Screen, cells: Cells) {
        let active = self.zone == Zone::Places;
        let inside = if cells.is_empty() { Cells::default() } else { part(screen, ctx.theme, cells, "Places", "Alt+", active).inset_xy(1, 0) };
        self.places_place = screen.rect_of(inside);
        self.row_height = screen.font().height();
        self.place_list.draw(screen, ctx.theme, inside, active);
    }

    fn draw_files(&mut self, ctx: &Ctx, screen: &mut Screen, cells: Cells) {
        let theme = ctx.theme;
        if cells.is_empty() {
            return self.list.draw(screen, theme, cells, false);
        }
        self.show_details(if cells.cols >= 48 { 2 } else { i32::from(cells.cols >= 32) });
        let entries = self.folder.entries();
        let folders = entries.iter().filter(|entry| entry.folder).count();
        let info = match &self.folder.state {
            _ if !self.list.typed().is_empty() => format!("find: {}", self.list.typed()),
            State::Reading => format!("reading  {}", self.folder.found()),
            State::Failed(_) => String::new(),
            State::Ready(_) => {
                let shown = self.rows.len().saturating_sub(folders_shown(self));
                let files = entries.len() - folders;
                let hidden = files.saturating_sub(shown);
                let more = if hidden > 0 { format!("  {hidden} not shown") } else { String::new() };
                format!("{}  {}{more}", count(shown.min(files), "file", "files"), count(folders, "folder", "folders"))
            }
        };
        let active = self.zone == Zone::Files;
        let inside = part(screen, theme, cells, "Files", &info, active).inset_xy(1, 0);
        self.list.draw(screen, theme, inside, active);
        let row = self.list.selected().unwrap_or(0) as i32;
        let corner = screen.rect_of(Cells::new(inside.col + 6, inside.row + (row + 1).min(inside.rows / 2), 1, 1));
        self.corner = (corner.x, corner.y);
        let words = match &self.folder.state {
            State::Reading => "Reading the folder…".to_owned(),
            State::Failed(why) => format!("This folder cannot be read: {why}"),
            State::Ready(_) if self.rows.iter().all(|row| !matches!(row, Row::Entry(_))) => {
                if entries.is_empty() { "The folder is empty" } else { "Nothing of this kind here. Ctrl+A shows every file" }.to_owned()
            }
            State::Ready(_) => return,
        };
        screen.print_in(inside.line(inside.rows / 3), Align::Center, &words, theme.dim, theme.panel);
    }

    /// The sound of the file one is on, and how raw bytes are read.
    fn draw_side(&mut self, ctx: &Ctx, screen: &mut Screen, cells: Cells) {
        let theme = ctx.theme;
        let raw_rows = if self.raw_on { self.raw.rows() + 2 } else { 0 };
        // The bar, the waveform and what there is to say about it; how the bytes are read stands right below.
        let sound_rows = if self.raw_on { (cells.rows - raw_rows).min(1 + WAVE + 5) } else { cells.rows };
        let (sound, raw) = cells.split_top(sound_rows);
        let name = self.entry().filter(|entry| !entry.folder).map(|entry| (entry.shown.clone(), entry.size));
        let size = name.as_ref().map_or(String::new(), |(_, size)| bytes(*size));
        let title = name.map_or("Sound".into(), |(name, _)| name);
        let inside = part(screen, theme, sound, &title, &size, false);
        let (wave, below) = inside.split_top((inside.rows - 5).clamp(0, WAVE));
        self.wave_place = screen.rect_of(wave);
        let played = self.played(ctx.now);
        self.preview.draw(screen, theme, self.wave_place, played);
        let words = match &self.preview.state {
            preview::State::Nothing => Some(("No file to hear", theme.dim)),
            preview::State::Working => Some(("Reading it…", theme.dim)),
            preview::State::Failed(why) => Some((why.as_str(), theme.text)),
            preview::State::Ready(_) => None,
        };
        if let Some((words, color)) = words {
            screen.print_in(wave.line(wave.rows / 2), Align::Center, words, color, theme.background);
        }
        let below = below.inset_xy(1, 0);
        if let Some(sound) = self.preview.sound() {
            let data = &sound.data;
            let sides = if data.channels().len() > 1 { "stereo" } else { "mono" };
            let more = if sound.cut { " and more" } else { "" };
            let line = format!("{}{more}   {} Hz   {sides}", look::length(data.duration()), data.sample_rate());
            print_row(screen, below, 0, &line, theme.text);
            let marks = &sound.marks;
            let mut said = Vec::new();
            if !marks.loops.is_empty() {
                said.push(count(marks.loops.len(), "loop", "loops"));
            }
            if !marks.markers.is_empty() {
                said.push(count(marks.markers.len(), "marker", "markers"));
            }
            if self.raw_on {
                said.push(self.raw.words());
            }
            print_row(screen, below, 1, &said.join("   "), theme.dim);
        }
        let state = match (self.heard.is_some(), self.hear_each) {
            (true, _) => ("▶ playing", theme.live),
            (_, true) => ("Each sound is heard as one comes to it", theme.dim),
            _ => ("", theme.dim),
        };
        print_row(screen, below, 3, state.0, state.1);
        if self.raw_on {
            let active = self.zone == Zone::Raw;
            let inside = part(screen, theme, raw, "Raw bytes", "any file is a sound", active);
            self.raw.draw(screen, theme, inside.inset_xy(1, 0), active);
        } else {
            let hint = "Ctrl+B reads any file as raw bytes";
            print_row(screen, below, below.rows - 1, hint, theme.faint);
        }
    }
}

fn folders_shown(browser: &Browser) -> usize {
    let entries = browser.folder.entries();
    let other = |row: &&Row| match row {
        Row::Entry(at) => entries[*at].folder,
        _ => true,
    };
    browser.rows.iter().filter(other).count()
}

fn print_row(screen: &mut Screen, cells: Cells, row: i32, text: &str, color: Color) {
    if row >= 0 && row < cells.rows {
        screen.print_in(cells.line(row), Align::Left, text, color, Color::NONE);
    }
}
