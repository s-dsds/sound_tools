//! What the setup screen looks like: devices and fields at the left, plugins at the right.

use super::{SetupView, Zone, ZONES};
use crate::look::{self, count, fit, fit_end, part};
use hum_screen::widgets::List;
use hum_screen::{Cells, Color, Screen, Theme};
use hum_ui::Ctx;

/// So many columns the fields of the sound card need to be seen whole.
const FIELDS: i32 = 59;

impl SetupView {
    /// Where each part stands, in the order of Tab.
    fn places(&self, body: Cells) -> Vec<Cells> {
        let (left, right) = body.split_left(body.cols / 2);
        let left = Cells { cols: left.cols - 1, ..left };
        let folders = self.settings.plugin_folders.len() as i32 + 3;
        let (cards, midi) = (self.card_rows.len() as i32 + 2, self.sources.len() as i32 + 2);
        if left.cols < FIELDS {
            // Side by side the fields would be cut: one below the other, as far as there is room.
            let sound = self.sound.rows() + if self.says_why() { 4 } else { 2 };
            let look = self.look.rows_in(body.cols - 2) + 1;
            let rows = [cards.min((body.rows / 3).max(5)), sound, midi.clamp(3, 5), look, folders.clamp(4, 6), 8];
            let active = ZONES.iter().position(|zone| *zone == self.zone).unwrap_or(0);
            return look::stack(body, &rows, active);
        }
        // The fields always have their rows; the two lists of devices get what they need of the others.
        let sound_rows = self.sound.rows() + 4;
        let look_rows = self.look.rows_in(left.cols - 2) + 2;
        let lists = (left.rows - sound_rows - look_rows).max(4);
        let midi_rows = midi.clamp(3, (lists / 2).max(3));
        let (cards, rest) = left.split_top(cards.min(lists - midi_rows));
        let (sound, rest) = rest.split_top(sound_rows);
        let (midi, look) = rest.split_top(midi_rows);
        let (folders, plugins) = right.split_top(folders.clamp(4, (right.rows / 3).max(4)));
        vec![cards, sound, midi, look, folders, plugins]
    }

    /// Something is said about why there is no sound.
    fn says_why(&self) -> bool {
        self.trouble().is_some() || self.without_audio && !self.status.running
    }

    pub(super) fn draw_parts(&mut self, ctx: &mut Ctx, screen: &mut Screen, area: Cells) {
        let theme = ctx.theme;
        let (body, hint) = area.split_bottom(1);
        let places = self.places(body);
        let [cards, sound, midi, look_cells, folders, plugins] = places[..] else { return };
        let info = if self.status.running { format!("{} is open", self.plain_name(&self.output.device)) } else { "closed".into() };
        self.zone_list(screen, theme, cards, Zone::Cards, "Sound card", &info);
        // What the system calls it, under the list.
        if let Some(name) = self.card().filter(|name| !name.is_empty() && cards.rows > 2) {
            screen.print(cards.col + 1, cards.bottom() - 1, &fit(&name, cards.cols - 2), theme.faint, theme.panel);
        }
        let active = self.zone == Zone::Sound;
        let inside = part(screen, theme, sound, "Stream", "", active).inset_xy(1, 0);
        let (fields, more) = inside.split_top(self.sound.rows());
        self.sound.draw(screen, theme, fields, active);
        if self.status.running {
            let gaps = match self.status.underruns {
                0 => "no gaps so far".to_owned(),
                gaps => format!("{} since it was opened", count(gaps as usize, "gap", "gaps")),
            };
            let load = (self.status.load * 100.0).round();
            let words = format!("{} Hz   blocks of {}   load {load:.0}%   {gaps}", self.status.sample_rate, self.output.period_frames);
            let color = if self.status.underruns > 0 { theme.accent } else { theme.live };
            if !more.is_empty() {
                let indent = if words.chars().count() as i32 + 13 <= more.cols { 13 } else { 0 };
                screen.print(more.col + indent, more.row, &fit(&words, more.cols - indent), color, theme.panel);
            }
        }
        if let Some(why) = self.trouble() {
            let from = i32::from(self.status.running);
            for (row, line) in (from..more.rows).zip(look::wrap(&why, more.cols.max(1) as usize)) {
                screen.print(more.col, more.row + row, &line, theme.record, theme.panel);
            }
        } else if self.without_audio && !self.status.running {
            let words = "Started with --no-audio: no sound card was opened. Enter on one opens it.";
            for (row, line) in (0..more.rows).zip(look::wrap(words, more.cols.max(1) as usize)) {
                screen.print(more.col, more.row + row, &line, theme.accent, theme.panel);
            }
        }
        let info = match (self.sources.is_empty(), self.without_audio) {
            (true, true) => "none: started with --no-audio",
            (true, false) => "none found",
            _ => "■ is listened to",
        };
        self.zone_list(screen, theme, midi, Zone::Midi, "MIDI devices", info);
        let active = self.zone == Zone::Look;
        let inside = part(screen, theme, look_cells, "Look and remote control", "", active).inset_xy(1, 0);
        self.look.draw(screen, theme, inside, active);

        self.zone_list(screen, theme, folders, Zone::Folders, "Plugin folders", "besides the usual ones");
        if self.settings.plugin_folders.is_empty() && folders.rows > 1 {
            let words = "None. Insert adds one";
            screen.print(folders.col + 1, folders.row + 1, &fit(words, folders.cols - 2), theme.dim, theme.panel);
        }
        let info = if self.scan.is_some() {
            "searching… this can take a while".to_owned()
        } else if !self.plugin_list.typed().is_empty() {
            format!("find: {}", self.plugin_list.typed())
        } else {
            format!("{} found", self.plugins.len())
        };
        let (plugins, about) = plugins.split_bottom(1);
        self.zone_list(screen, theme, plugins, Zone::Plugins, "Plugins", &info);
        screen.fill_cells(about, ' ', theme.text, theme.panel);
        if let Some(plugin) = self.plugin_list.selected().filter(|_| about.rows > 0).and_then(|at| self.plugins.get(at)) {
            screen.print(about.col + 1, about.row, &fit_end(&plugin.path, about.cols - 2), theme.faint, theme.panel);
        }

        let words: &[(&str, &str)] = match self.zone {
            Zone::Cards => &[("Enter", "open"), ("Tab", "next part"), ("Ctrl+D", "look again"), ("Esc", "all commands")],
            Zone::Midi => &[("Enter", "switch on or off"), ("Tab", "next part"), ("Esc", "all commands")],
            Zone::Sound | Zone::Look => {
                &[("Up Down", "field"), ("Left Right", "change"), ("Tab", "next"), ("Esc", "all commands")]
            }
            Zone::Folders => &[("Insert", "add"), ("Delete", "remove"), ("Ctrl+R", "search again"), ("Esc", "all commands")],
            Zone::Plugins => &[("letters", "find"), ("Ctrl+R", "search again"), ("Esc", "all commands")],
        };
        let hidden = |parts: &[Cells]| parts.iter().any(|part| part.rows == 0);
        let at = ZONES.iter().position(|zone| *zone == self.zone).unwrap_or(0);
        let more = match (hidden(&places[..at]), hidden(&places[at..])) {
            (true, true) => "▲▼ more",
            (true, false) => "▲ more",
            (false, true) => "▼ more",
            _ => "",
        };
        let (hint, mark) = hint.split_right(if more.is_empty() { 0 } else { 9 });
        look::hints(screen, theme, hint, words);
        screen.print_right(mark.right() - 1, mark.row, more, theme.accent, Color::NONE);
        let at = match self.zone {
            Zone::Cards => cards,
            Zone::Sound => sound,
            Zone::Midi => midi,
            Zone::Look => look_cells,
            Zone::Folders => folders,
            Zone::Plugins => plugins,
        };
        let corner = screen.rect_of(Cells::new(at.col + 6, at.row + 2, 1, 1));
        self.corner = (corner.x, corner.y);
    }

    fn zone_list(&mut self, screen: &mut Screen, theme: &Theme, cells: Cells, zone: Zone, title: &str, info: &str) {
        let active = self.zone == zone;
        let inside = part(screen, theme, cells, title, info, active).inset_xy(1, 0);
        let list: &mut List = match zone {
            Zone::Cards => &mut self.card_list,
            Zone::Midi => &mut self.midi_list,
            Zone::Folders => &mut self.folder_list,
            _ => &mut self.plugin_list,
        };
        // The last row stays free, so that the bar below stands apart.
        let rows = inside.rows - i32::from(zone != Zone::Plugins && inside.rows > 1);
        list.draw(screen, theme, Cells { rows, ..inside }, active);
    }
}
