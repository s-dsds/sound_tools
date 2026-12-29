//! The bar at the top and the list of all sounds, which opens over the middle of the window.

use super::look;
use super::Editor;
use crate::core::SoundId;
use dsp_kit::spec::tracker_name as note_name;
use std::sync::Arc;
use ui_kit::{Align, Color, MouseCursor, Rect, Text, Ui};

const LINE: f32 = 21.0;
/// Longest name of a sound that can be typed.
const NAME: usize = 40;

/// A colour for each group of sounds, in their order.
const GROUPS: [Color; 4] = [look::NOISE, look::TIME, look::IMPACT, look::PULSE];

impl Editor {
    pub(super) fn top_bar(&mut self, ui: &mut Ui, area: Rect) {
        let t = ui.theme;
        let mut row = area;
        ui.p.text_in(row.take_left(76.0), "SWEEP", Text::new(19.0, t.accent).bold());
        let (name, changed) = (self.core.name(), self.core.is_modified());

        let step = |i: usize| Ui::id_n(Ui::id("step"), i);
        if look::icon_button(ui, step(0), row.take_left(26.0), true, |p, c, color| look::arrow(p, c, -1.0, color)) {
            self.core.step_sound(-1);
        }
        row.take_left(3.0);
        let place = row.take_left(300.0);
        let it = ui.interact(Ui::id("sound-name"), place);
        look::plate(ui, place, it.hovered || self.browsing);
        let inner = place.inset_xy(10.0, 0.0);
        let shown = if changed { format!("{name} *") } else { name.clone() };
        look::text_in(&mut ui.p, Rect { w: inner.w - 14.0, ..inner }, &shown, Text::new(14.0, t.text).bold());
        look::chevron(&mut ui.p, ui_kit::Pos::new(inner.right() - 4.0, inner.center().y), t.text_dim);
        if it.hovered {
            ui.set_cursor(MouseCursor::Hand);
            self.hint = "All sounds".to_owned();
        }
        if it.clicked {
            self.open_browser(!self.browsing);
        }
        row.take_left(3.0);
        if look::icon_button(ui, step(1), row.take_left(26.0), true, |p, c, color| look::arrow(p, c, 1.0, color)) {
            self.core.step_sound(1);
        }
        row.take_left(12.0);
        for (i, back) in [true, false].into_iter().enumerate() {
            let live = if back { self.core.can_undo() } else { self.core.can_redo() };
            let cell = row.take_left(28.0);
            row.take_left(3.0);
            if look::icon_button(ui, Ui::id_n(Ui::id("undo"), i), cell, live, |p, c, color| look::undo_icon(p, c, back, color)) {
                if back { self.core.undo() } else { self.core.redo() };
            }
        }
        row.take_left(12.0);
        if look::button(ui, Ui::id("quiet"), row.take_left(58.0), "Silence", None) {
            self.core.all_off();
        }
        let volume = row.take_right(190.0);
        self.volume(ui, volume);
        row.take_right(8.0);
        let scope = row.take_right(170.0);
        self.scope(ui, scope);
        row.take_right(10.0);
        let bpm = self.core.transport.bpm();
        let key = self.tel.key.filter(|_| self.playing).map_or(String::new(), |key| format!("{}   ", note_name(key)));
        let left = if self.playing && self.tel.beats_left > 0.0 { format!("{:.1} beats to go   ", self.tel.beats_left) } else { String::new() };
        let text = format!("{key}{left}{bpm:.0} bpm");
        look::text_in(&mut ui.p, row, &text, Text::new(10.5, t.text_faint).align(Align::Right));
    }

    pub(super) fn open_browser(&mut self, open: bool) {
        self.browsing = open;
        self.typed = self.core.name();
    }

    /// Every sound at a glance, a column for each group. A click loads it and leaves the list
    /// open, to try the next one.
    pub(super) fn browser(&mut self, ui: &mut Ui, area: Rect) {
        ui.panel(area);
        let mut inner = area.inset_xy(10.0, 8.0);
        let mut foot = inner.take_bottom(26.0);
        inner.take_bottom(8.0);
        let sounds = self.core.sounds();
        let mut groups: Vec<&str> = Vec::new();
        for s in sounds.iter() {
            if !groups.contains(&s.group.as_str()) {
                groups.push(&s.group);
            }
        }
        if !groups.contains(&"Yours") {
            groups.push("Yours");
        }
        let now = self.core.sound_id();
        let mut load = None;
        for (g, group) in groups.iter().enumerate() {
            let color = GROUPS[g.min(GROUPS.len() - 1)];
            let mut column = inner.column(g, groups.len(), 6.0);
            let head = column.take_top(24.0);
            look::text_in(&mut ui.p, head, group, Text::new(12.0, color).bold());
            ui.p.hline(column.x, column.right(), column.y, color.alpha(0.5));
            column.take_top(5.0);
            let list: Vec<_> = sounds.iter().filter(|s| s.group == *group).collect();
            if list.is_empty() {
                let style = Text::new(10.5, ui.theme.text_faint);
                ui.p.text_in(column.take_top(LINE), "Save one below", style);
            }
            let offset = ui.scroll(Ui::id_n(Ui::id("sounds"), g), column, LINE * list.len() as f32);
            for (i, sound) in list.iter().enumerate() {
                let line = Rect::new(column.x, column.y + LINE * i as f32 - offset, column.w, LINE);
                if line.y < column.y - 0.5 || line.bottom() > column.bottom() + 0.5 {
                    continue;
                }
                let it = ui.interact(Ui::id_n(Ui::id_n(Ui::id("sound"), g), i), line);
                let on = now.as_ref() == Some(&sound.id);
                if on {
                    ui.p.rrect(line, 4.0, color);
                } else if it.hovered {
                    ui.p.rrect(line, 4.0, ui.theme.control);
                }
                let ink = if on { look::INK } else if it.hovered { ui.theme.text } else { ui.theme.text_dim };
                look::text_in(&mut ui.p, line.inset_xy(5.0, 0.0), &sound.name, Text::new(11.0, ink));
                if it.hovered {
                    ui.set_cursor(MouseCursor::Hand);
                    self.hint = format!("{}  \u{b7}  {}", sound.group, sound.name);
                }
                if it.clicked {
                    load = Some(sound.id.clone());
                }
            }
        }
        if let Some(id) = load {
            match self.core.load_sound(&id) {
                Ok(()) => self.typed = self.core.name(),
                Err(e) => self.notify(&format!("Could not load it: {e}")),
            }
        }
        self.save_row(ui, &mut foot, now, &sounds);
    }

    fn save_row(&mut self, ui: &mut Ui, foot: &mut Rect, now: Option<SoundId>, sounds: &Arc<Vec<crate::core::Sound>>) {
        ui.p.text_in(foot.take_left(92.0), "Keep this one as", Text::new(11.0, ui.theme.text_dim));
        let done = ui.text_field(Ui::id("save-name"), foot.take_left(260.0), &mut self.typed, NAME);
        foot.take_left(6.0);
        let named = !self.typed.trim().is_empty();
        let clicked = look::button(ui, Ui::id("save"), foot.take_left(70.0), "Save", named.then_some(ui.theme.accent));
        let entered = done && ui.input.key(ui_kit::Key::Enter);
        if named && (clicked || entered) {
            let name = self.typed.trim().to_owned();
            match self.core.save_sound(&name) {
                Ok(_) => self.notify(&format!("Saved {name}")),
                Err(e) => self.notify(&format!("Could not save it: {e}")),
            }
        }
        if look::button(ui, Ui::id("close-list"), foot.take_right(70.0), "Close", None) {
            self.open_browser(false);
        }
        foot.take_right(6.0);
        let Some(id @ SoundId::File(_)) = now else { return };
        // Asked twice: a file deleted does not come back.
        let sure = self.deleting.as_ref() == Some(&id);
        let label = if sure { "Really delete" } else { "Delete" };
        if look::button(ui, Ui::id("delete"), foot.take_right(96.0), label, sure.then_some(ui.theme.danger)) {
            if !sure {
                self.deleting = Some(id);
                return;
            }
            self.deleting = None;
            let name = sounds.iter().find(|s| s.id == id).map_or(String::new(), |s| s.name.clone());
            match self.core.delete_sound(&id) {
                Ok(()) => self.notify(&format!("Deleted {name}")),
                Err(e) => self.notify(&format!("Could not delete it: {e}")),
            }
        }
    }
}
