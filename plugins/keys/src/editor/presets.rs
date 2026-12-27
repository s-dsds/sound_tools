//! The preset browser: categories, names, a search, and saving.

use super::look::{self, INK};
use super::Editor;
use crate::core::{Core, Preset, PresetId};
use ui_kit::{Align, Color, Key, MouseCursor, Pos, Rect, Text, Ui};

const ROW: f32 = 27.0;
const COLUMNS: usize = 3;
const SEARCH: &str = "preset-search";
const NAME: &str = "preset-name";
const CATEGORY: &str = "preset-category";

/// Which presets are listed.
#[derive(Clone, Debug, PartialEq)]
enum Shelf {
    All,
    Mine,
    Category(String),
}

pub(super) struct Panel {
    shelf: Shelf,
    search: String,
    name: String,
    category: String,
    /// Asked once whether to replace the preset of this name.
    replace: Option<String>,
    /// Asked once whether to delete this one.
    delete: Option<PresetId>,
    /// The sound that `name` and `category` go with: see [`Panel::follow`].
    sound: u64,
}

/// The categories, in the order they first appear.
fn categories(presets: &[Preset]) -> Vec<&str> {
    let mut all: Vec<&str> = Vec::new();
    for p in presets {
        if !all.contains(&p.category.as_str()) {
            all.push(&p.category);
        }
    }
    all
}

/// The presets on a shelf whose name or category has every word of `search` in it.
fn listed(presets: &[Preset], shelf: &Shelf, search: &str) -> Vec<usize> {
    let words: Vec<String> = search.split_whitespace().map(str::to_lowercase).collect();
    let on_shelf = |p: &Preset| match shelf {
        Shelf::All => true,
        Shelf::Mine => p.is_user(),
        Shelf::Category(c) => p.category == *c,
    };
    let found = |p: &Preset| {
        let text = format!("{} {}", p.name, p.category).to_lowercase();
        words.iter().all(|w| text.contains(w.as_str()))
    };
    // A search looks everywhere.
    let all = !words.is_empty();
    (0..presets.len()).filter(|&i| (all || on_shelf(&presets[i])) && found(&presets[i])).collect()
}

impl Panel {
    fn new(name: String, category: String, sound: u64) -> Self {
        Self { shelf: Shelf::All, search: String::new(), name, category, replace: None, delete: None, sound }
    }

    /// A host or undo loads sounds too: the name and category to save under follow.
    fn follow(&mut self, core: &Core, presets: &[Preset]) {
        let sound = core.sound_id();
        if std::mem::replace(&mut self.sound, sound) == sound {
            return;
        }
        let current = core.preset();
        if let Some(preset) = presets.iter().find(|p| current.as_ref() == Some(&p.id)) {
            (self.name, self.category) = (preset.name.clone(), preset.category.clone());
            self.replace = None;
        }
    }
}

impl Editor {
    pub(super) fn open_presets(&mut self, save: bool) {
        let category = if self.title.1 == "Start" { "User".to_owned() } else { self.title.1.clone() };
        let name = if self.title.0 == "Init" { String::new() } else { self.title.0.clone() };
        self.core.rescan_presets();
        self.browser = Some(Box::new(Panel::new(name, category, self.core.sound_id())));
        self.focus_name = save;
    }

    pub(super) fn presets_panel(&mut self, ui: &mut Ui, area: Rect) {
        let Some(mut panel) = self.browser.take() else { return };
        if std::mem::take(&mut self.focus_name) {
            ui.set_focus(Ui::id(NAME));
        }
        ui.panel(area);
        let mut inner = area.inset(14.0);
        let presets = self.core.presets();
        panel.follow(&self.core, &presets);
        let mut left = inner.take_left(190.0);
        inner.take_left(16.0);
        let mut stay = true;

        // The search, and closing.
        let mut top = inner.take_top(28.0);
        if look::small_button(ui, Ui::id("presets-close"), top.take_right(64.0), "Close", None) {
            stay = false;
        }
        top.take_right(10.0);
        let field = top.take_left(300.0);
        ui.text_field(Ui::id(SEARCH), field, &mut panel.search, 40);
        if panel.search.is_empty() {
            ui.p.text_in(field.inset_xy(10.0, 0.0), "Search names and categories", Text::new(12.0, ui.theme.text_faint));
        }
        inner.take_top(10.0);
        let foot = inner.take_bottom(34.0);
        inner.take_bottom(10.0);

        let shown = listed(&presets, &panel.shelf, &panel.search);
        let count = format!("{} preset{}", shown.len(), if shown.len() == 1 { "" } else { "s" });
        ui.p.text_in(top.inset_xy(12.0, 0.0), &count, Text::new(11.0, ui.theme.text_faint));

        self.shelves(ui, &mut left, &presets, &mut panel);
        self.preset_list(ui, inner, &presets, &shown, &mut panel);
        self.save_row(ui, foot, &mut panel);
        if stay {
            self.browser = Some(panel);
        }
    }

    fn shelves(&mut self, ui: &mut Ui, area: &mut Rect, presets: &[Preset], panel: &mut Panel) {
        let t = ui.theme;
        ui.p.text_in(area.take_top(28.0), "Presets", Text::new(16.0, t.text).bold());
        area.take_top(10.0);
        let mine = presets.iter().filter(|p| p.is_user()).count();
        let mut rows = vec![(Shelf::All, "All".to_owned(), presets.len()), (Shelf::Mine, "My presets".to_owned(), mine)];
        rows.extend(categories(presets).into_iter().map(|c| (Shelf::Category(c.to_owned()), c.to_owned(), presets.iter().filter(|p| p.category == c).count())));
        let id = Ui::id("preset-shelves");
        let view = *area;
        let offset = ui.scroll(id, view, rows.len() as f32 * ROW);
        for (i, (shelf, name, count)) in rows.into_iter().enumerate() {
            let row = Rect::new(view.x, view.y + i as f32 * ROW - offset, view.w - 8.0, ROW - 2.0);
            let visible = row.intersect(&view);
            if visible.h <= 0.0 {
                continue;
            }
            let on = panel.shelf == shelf && panel.search.trim().is_empty();
            let it = ui.interact(Ui::id_n(id, i), visible);
            if it.hovered {
                ui.set_cursor(MouseCursor::Hand);
            }
            ui.p.clipped(view, |p| {
                if on || it.hovered {
                    p.rrect(row, t.radius, if on { t.accent } else { t.control });
                }
                let color = if on { INK } else { t.text };
                let mut text = row.inset_xy(10.0, 0.0);
                p.text_in(text.take_right(30.0), &count.to_string(), Text::new(10.5, if on { INK } else { t.text_faint }).align(Align::Right));
                look::text_in(p, text, &name, Text { bold: on, ..Text::new(12.5, color) });
            });
            if it.clicked {
                panel.shelf = shelf;
                panel.search.clear();
                ui.set_scroll(Ui::id("preset-list"), 0.0);
            }
        }
    }

    fn preset_list(&mut self, ui: &mut Ui, area: Rect, presets: &[Preset], shown: &[usize], panel: &mut Panel) {
        let t = ui.theme;
        ui.p.rrect(area, t.radius, t.well);
        let view = area.inset(6.0);
        if shown.is_empty() {
            let text = if panel.search.trim().is_empty() { "Nothing here yet: save a sound of your own below" } else { "No preset is called that" };
            ui.p.text_in(view, text, Text::new(12.5, t.text_dim).align(Align::Center));
            return;
        }
        let current = self.core.preset();
        let id = Ui::id("preset-list");
        // Down the columns, as in a printed list.
        let rows = shown.len().div_ceil(COLUMNS).max((view.h / ROW) as usize);
        let offset = ui.scroll(id, view, rows as f32 * ROW);
        for (k, &i) in shown.iter().enumerate() {
            let preset = &presets[i];
            let cell = Rect::new(view.x, view.y - offset, view.w - 8.0, view.h).column(k / rows, COLUMNS, 8.0);
            let row = Rect::new(cell.x, cell.y + (k % rows) as f32 * ROW, cell.w, ROW - 2.0);
            let visible = row.intersect(&view);
            if visible.h <= 0.0 {
                continue;
            }
            let on = current.as_ref() == Some(&preset.id);
            let asked = panel.delete.as_ref() == Some(&preset.id);
            let over = ui.hovers(visible);
            let trash = Rect::new(row.right() - 24.0, row.y, 24.0, row.h).intersect(&visible);
            let gone = preset.is_user() && ui.interact(Ui::id_n(Ui::id("preset-delete"), i), trash).clicked;
            let it = ui.interact(Ui::id_n(id, i), visible);
            if over {
                ui.set_cursor(MouseCursor::Hand);
            }
            ui.p.clipped(view, |p| {
                if on || over {
                    p.rrect(row, t.radius - 1.0, if on { t.accent.alpha(0.24) } else { t.control });
                }
                if on {
                    p.rrect(Rect::new(row.x, row.y + 4.0, 3.0, row.h - 8.0), 1.5, t.accent);
                }
                let mut text = row.inset_xy(11.0, 0.0);
                if preset.is_user() {
                    let c = Pos::new(row.right() - 12.0, row.center().y);
                    if over || asked {
                        look::cross(p, c, if asked { t.danger } else { t.text_dim });
                    } else {
                        p.circle(c, 2.5, look::VOLT);
                    }
                    text.take_right(16.0);
                }
                let side = if asked { "delete?" } else { &preset.category };
                let style = Text::new(10.5, if asked { t.danger } else { t.text_faint });
                let w = p.text_width(side, style).min(90.0);
                look::text_in(p, text.take_right(w), side, style);
                text.take_right(8.0);
                look::text_in(p, text, &preset.name, Text { bold: on, ..Text::new(12.5, if on { Color::WHITE } else { t.text }) });
            });
            if it.clicked {
                panel.delete = None;
                if let Err(e) = self.core.load_preset(&preset.id) {
                    self.notify(format!("{}: {e}", preset.name), true);
                }
                (panel.name, panel.category) = (preset.name.clone(), preset.category.clone());
                panel.replace = None;
            }
            if gone {
                if !asked {
                    panel.delete = Some(preset.id.clone());
                } else {
                    panel.delete = None;
                    match self.core.delete_preset(&preset.id) {
                        Ok(()) => self.notify(format!("{} deleted", preset.name), false),
                        Err(e) => self.notify(format!("Cannot delete {}: {e}", preset.name), true),
                    }
                }
            }
            if over && preset.is_user() && self.hovering(ui, trash) {
                self.hint = if asked { "Click once more: the file is deleted for good.".to_owned() } else { "Deletes this preset of yours.".to_owned() };
            }
        }
        self.hover_if_empty(ui, view, "Click to load; the keyboard below plays it. Every load can be undone.");
    }

    fn hover_if_empty(&mut self, ui: &Ui, rect: Rect, hint: &str) {
        if self.hint.is_empty() {
            self.hover(ui, rect, hint);
        }
    }

    fn save_row(&mut self, ui: &mut Ui, area: Rect, panel: &mut Panel) {
        let t = ui.theme;
        let mut row = area.inset_xy(0.0, 3.0);
        let label = Text::new(11.5, t.text_dim);
        ui.p.text_in(row.take_left(84.0), "Save sound as", label);
        let before = panel.name.clone();
        let done = ui.text_field(Ui::id(NAME), row.take_left(230.0), &mut panel.name, 48);
        let entered = done && ui.input.key(Key::Enter);
        if panel.name != before {
            panel.replace = None;
        }
        row.take_left(12.0);
        ui.p.text_in(row.take_left(18.0), "in", label);
        ui.text_field(Ui::id(CATEGORY), row.take_left(130.0), &mut panel.category, 24);
        row.take_left(4.0);
        let more = row.take_left(22.0);
        let menu = Ui::id("preset-categories");
        let presets = self.core.presets();
        let names: Vec<String> = categories(&presets).into_iter().filter(|c| *c != "Start").map(str::to_owned).collect();
        if look::icon_button(ui, menu, more, !names.is_empty(), look::chevron) {
            ui.open_menu(menu, more, names.clone(), None);
        }
        if let Some(name) = ui.menu_result(menu).and_then(|i| names.get(i)) {
            panel.category.clone_from(name);
        }
        row.take_left(10.0);
        let ready = !panel.name.trim().is_empty();
        let asked = panel.replace.is_some();
        let button = row.take_left(84.0);
        let clicked = look::small_button(ui, Ui::id("preset-save"), button, if asked { "Replace" } else { "Save" }, ready.then_some(t.accent));
        if ready && (clicked || entered) {
            self.save(panel);
        }
        self.hover(ui, button, "Saves the sound in your own preset folder.");
        row.take_left(12.0);
        if asked {
            ui.p.text_in(row, "You have a preset of that name: replace it?", Text::new(11.5, t.danger));
        } else if let Some(folder) = self.core.preset_folder() {
            look::text_in(&mut ui.p, row, &format!("into {}", folder.display()), Text::new(10.5, t.text_faint));
        }
    }

    fn save(&mut self, panel: &mut Panel) {
        let name = panel.name.trim().to_owned();
        if panel.replace.as_ref() != Some(&name) && self.core.preset_exists(&name) {
            panel.replace = Some(name);
            return;
        }
        panel.replace = None;
        match self.core.save_preset(&name, &panel.category) {
            Ok(_) => {
                self.notify(format!("{name} saved"), false);
                panel.shelf = Shelf::Mine;
                panel.search.clear();
            }
            Err(e) => self.notify(format!("Cannot save {name}: {e}"), true),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn some() -> Vec<Preset> {
        let make = |name: &str, category: &str, user: bool| Preset {
            id: if user { PresetId::User(name.into()) } else { PresetId::Factory(0) },
            name: name.into(),
            category: category.into(),
        };
        vec![make("Sweet One", "Tines", false), make("Dark One", "Reeds", false), make("My Sweet", "Tines", true)]
    }

    #[test]
    fn a_sound_loaded_from_outside_brings_its_name_for_saving() {
        let core = Core::with_folder(None);
        let mut panel = Panel::new("half a na".into(), "Mine".into(), core.sound_id());
        panel.follow(&core, &core.presets());
        assert_eq!(panel.name, "half a na", "what is being typed stays");
        core.load_preset(&PresetId::Factory(3)).unwrap();
        panel.follow(&core, &core.presets());
        assert_eq!((panel.name.clone(), panel.category.clone()), core.title());
        core.shutdown();
    }

    #[test]
    fn shelves_show_their_own_and_a_search_looks_everywhere() {
        let p = some();
        assert_eq!(categories(&p), ["Tines", "Reeds"]);
        assert_eq!(listed(&p, &Shelf::All, " "), [0, 1, 2]);
        assert_eq!(listed(&p, &Shelf::Mine, ""), [2]);
        assert_eq!(listed(&p, &Shelf::Category("Reeds".into()), ""), [1]);
        assert_eq!(listed(&p, &Shelf::Category("Reeds".into()), "sweet"), [0, 2]);
        assert_eq!(listed(&p, &Shelf::All, "TINES my"), [2]);
        assert!(listed(&p, &Shelf::All, "zither").is_empty());
    }
}
