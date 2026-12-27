//! The top bar: presets, undo, the output.

use super::{Editor, GAP};
use crate::core::Preset;
use horns_engine::params::{sect, section};
use ui_kit::{Align, Color, Key, MenuItem, Rect, Text, Ui};

/// The presets as a menu, a submenu for each category, in the order of the library.
fn menu(presets: &[Preset]) -> Vec<(String, Vec<usize>)> {
    let mut groups: Vec<(String, Vec<usize>)> = Vec::new();
    for (i, p) in presets.iter().enumerate() {
        let name = if p.is_user() { format!("{} (yours)", p.category) } else { p.category.clone() };
        match groups.iter_mut().find(|g| g.0 == name) {
            Some(group) => group.1.push(i),
            None => groups.push((name, vec![i])),
        }
    }
    groups
}

impl Editor {
    pub(super) fn top_bar(&mut self, ui: &mut Ui, area: Rect) {
        let t = ui.theme;
        let mut row = area;
        let title = row.take_left(92.0);
        ui.p.text_in(title, "Horns", Text::new(20.0, t.text).bold());
        let row_h = |r: Rect| Rect::new(r.x, r.y + 4.0, r.w, r.h - 8.0);

        let back = row_h(row.take_left(30.0));
        if ui.button(Ui::id("previous"), back, "\u{2039}") {
            self.core.previous_preset();
        }
        row.take_left(4.0);
        let name = row_h(row.take_left(300.0));
        self.preset_name(ui, name);
        row.take_left(4.0);
        let next = row_h(row.take_left(30.0));
        if ui.button(Ui::id("next"), next, "\u{203a}") {
            self.core.next_preset();
        }
        row.take_left(GAP);
        let save = row_h(row.take_left(58.0));
        if ui.button(Ui::id("save"), save, "Save") && self.saving.is_none() {
            self.saving = Some(self.core.name().0);
            ui.set_focus(Ui::id("save-name"));
        }
        self.hover(ui, save, "Saves the sound as a preset of your own. Type a name and press Enter.");
        row.take_left(2.0 * GAP);
        let (undo, redo) = (row_h(row.take_left(54.0)), { row.take_left(4.0); row_h(row.take_left(54.0)) });
        if ui.button(Ui::id("undo"), undo, "Undo") {
            self.core.undo();
        }
        if ui.button(Ui::id("redo"), redo, "Redo") {
            self.core.redo();
        }
        self.read();

        let volume = row.take_right(168.0);
        self.slider(ui, section(sect::VOLUME), Rect::new(volume.x, volume.y + 2.0, volume.w, volume.h - 6.0), "Volume", t.accent);
        row.take_right(2.0 * GAP);
        let meter = row.take_right(110.0);
        for (i, level) in self.level.into_iter().enumerate() {
            let bar = Rect::new(meter.x, meter.y + 12.0 + 8.0 * i as f32, meter.w, 5.0);
            ui.p.rrect(bar, 2.5, t.control);
            let share = ((20.0 * level.max(1e-6).log10() + 48.0) / 48.0).clamp(0.0, 1.0);
            let color = if level >= 1.0 { t.danger } else { t.accent2 };
            ui.p.rrect(Rect::new(bar.x, bar.y, bar.w * share, bar.h), 2.5, color);
        }
        self.hover(ui, meter, "What comes out, from -48 dB to full scale.");
    }

    fn preset_name(&mut self, ui: &mut Ui, rect: Rect) {
        let t = ui.theme;
        let field = Ui::id("save-name");
        if let Some(mut name) = self.saving.take() {
            let given_up = ui.input.key(Key::Escape);
            if !ui.text_field(field, rect, &mut name, 48) {
                self.saving = Some(name);
            } else if !given_up && ui.input.key(Key::Enter) {
                let said = match self.core.save_preset(&name, "User") {
                    Ok(_) => format!("Saved {}", self.core.name().0),
                    Err(e) => format!("Not saved: {e}"),
                };
                self.notify(said);
            }
            return;
        }
        let id = Ui::id("preset");
        let it = ui.interact(id, rect);
        ui.p.rrect(rect, t.radius, if it.hovered { t.control_hover } else { t.control });
        let (name, category) = self.core.name();
        let star = if self.core.is_modified() { " *" } else { "" };
        let inner = rect.inset_xy(12.0, 0.0);
        ui.p.text_in(inner, &format!("{name}{star}"), Text::new(13.0, t.text).bold());
        ui.p.text_in(inner, &category, Text::new(11.0, t.text_dim).align(Align::Right));
        let presets = self.core.presets();
        let groups = menu(&presets);
        let mine = self.core.preset().filter(|id| presets.iter().any(|p| p.id == *id && p.is_user()));
        if it.clicked {
            let mut items: Vec<MenuItem> = groups.iter().map(|(name, list)| {
                MenuItem::submenu(name.clone(), list.iter().map(|i| MenuItem::new(presets[*i].name.clone())).collect())
            }).collect();
            if mine.is_some() {
                items.push(MenuItem::new("Delete this preset").with_swatch(Color::hex(0xff5468)));
            }
            ui.open_menu_tree(id, rect, items);
        }
        match ui.menu_tree_result(id).as_deref() {
            Some([group, row]) => {
                if let Some(p) = groups.get(*group).and_then(|g| g.1.get(*row)).and_then(|i| presets.get(*i)) {
                    if let Err(e) = self.core.load_preset(&p.id) {
                        self.notify(format!("{}: {e}", p.name));
                    }
                }
            }
            Some([_]) => {
                if let Some(Err(e)) = mine.map(|id| self.core.delete_preset(&id)) {
                    self.notify(format!("Not deleted: {e}"));
                }
            }
            _ => {}
        }
        self.hover(ui, rect, "The presets, by use. A star means that something was changed since.");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::Core;

    #[test]
    fn the_menu_holds_every_preset_once() {
        let core = Core::with_folder(None);
        let presets = core.presets();
        let groups = menu(&presets);
        let mut all: Vec<usize> = groups.iter().flat_map(|g| g.1.clone()).collect();
        all.sort_unstable();
        assert_eq!(all, (0..presets.len()).collect::<Vec<_>>());
        assert!(groups.len() >= 8 && groups.iter().all(|g| g.1.len() < 20), "short enough to read");
    }
}
