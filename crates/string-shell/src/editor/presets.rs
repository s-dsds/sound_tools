//! The presets: categories, names, a search, and saving. They cover the page; the keyboard under them
//! goes on playing.

use super::{widgets, Ctx, Editor, MARGIN};
use crate::core::{Preset, PresetId};
use ui_kit::{Align, Key, MouseCursor, Pos, Rect, Text, Ui};

const ROW: f32 = 27.0;
const COLUMNS: usize = 4;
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

pub(super) struct Browser {
    shelf: Shelf,
    search: String,
    name: String,
    category: String,
    /// Asked once whether to replace the preset of this name.
    replace: Option<String>,
    /// Asked once whether to delete this one.
    delete: Option<PresetId>,
    /// The sound that `name` and `category` go with: see [`Browser::follow`].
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

/// The button that saves the sound, for `spots`: as laid out by `frame` and `save_row`.
pub(super) fn save_button(page: Rect) -> Rect {
    let mut inner = page.inset_xy(MARGIN, 12.0).inset(14.0);
    inner.take_left(190.0 + 16.0);
    let mut row = inner.take_bottom(34.0).inset_xy(0.0, 3.0);
    row.take_left(84.0 + 230.0 + 12.0 + 18.0 + 130.0 + 4.0 + 22.0 + 10.0);
    row.take_left(84.0)
}

impl Browser {
    pub fn new(ctx: &Ctx) -> Self {
        ctx.core.rescan_presets();
        let name = if ctx.doc.name == "Init" { String::new() } else { ctx.doc.name.clone() };
        let category = if ctx.doc.category == "Init" { "User".to_owned() } else { ctx.doc.category.clone() };
        let sound = ctx.core.sound_id();
        Self { shelf: Shelf::All, search: String::new(), name, category, replace: None, delete: None, sound }
    }

    /// A preset that the host loaded is offered for saving under its name, as after a click on it here.
    fn follow(&mut self, ctx: &Ctx, presets: &[Preset]) {
        let sound = ctx.core.sound_id();
        if std::mem::replace(&mut self.sound, sound) == sound {
            return;
        }
        let current = ctx.core.preset();
        if let Some(preset) = presets.iter().find(|p| current.as_ref() == Some(&p.id)) {
            self.load(preset);
        }
    }

    fn load(&mut self, preset: &Preset) {
        (self.name, self.category) = (preset.name.clone(), preset.category.clone());
        self.replace = None;
    }
}

impl Editor {
    pub(super) fn presets(&mut self, ui: &mut Ui, area: Rect) {
        let Some(mut browser) = self.browser.take() else { return };
        let stay = browser.frame(ui, area.inset_xy(MARGIN, 12.0), &mut self.ctx);
        self.browser = stay.then_some(browser);
    }
}

impl Browser {
    /// False when it is to close.
    fn frame(&mut self, ui: &mut Ui, area: Rect, ctx: &mut Ctx) -> bool {
        ui.own_keys(&[Key::Escape]);
        ui.p.rrect(area, 10.0, ui.theme.panel);
        let mut inner = area.inset(14.0);
        let presets = ctx.core.presets();
        self.follow(ctx, &presets);
        let mut left = inner.take_left(190.0);
        inner.take_left(16.0);

        // The search, starting over, and closing.
        let mut top = inner.take_top(28.0);
        let close = widgets::small_button(ui, Ui::id("presets-close"), top.take_right(64.0), "Close", false);
        top.take_right(8.0);
        let init = top.take_right(84.0);
        if widgets::small_button(ui, Ui::id("presets-init"), init, "Start over", false) {
            ctx.core.init();
            ctx.reload();
            self.sound = ctx.core.sound_id();
        }
        top.take_right(10.0);
        let field = top.take_left(300.0);
        ui.text_field(Ui::id(SEARCH), field, &mut self.search, 40);
        if self.search.is_empty() && !ui.is_editing(Ui::id(SEARCH)) {
            ui.p.text_in(field.inset_xy(10.0, 0.0), "Search names and categories", Text::new(12.0, ui.theme.text_faint));
        }
        inner.take_top(10.0);
        let foot = inner.take_bottom(34.0);
        inner.take_bottom(10.0);

        let shown = listed(&presets, &self.shelf, &self.search);
        let count = format!("{} preset{}", shown.len(), if shown.len() == 1 { "" } else { "s" });
        ui.p.text_in(top.inset_xy(12.0, 0.0), &count, Text::new(11.0, ui.theme.text_dim));

        self.shelves(ui, &mut left, &presets);
        self.list(ui, inner, &presets, &shown, ctx);
        self.save_row(ui, foot, ctx);
        ctx.hover(ui, init, "A plain sound to begin with. Undo brings back what was there.");
        !close
    }

    fn shelves(&mut self, ui: &mut Ui, area: &mut Rect, presets: &[Preset]) {
        let t = ui.theme;
        ui.p.text_in(area.take_top(28.0), "Presets", Text::new(16.0, t.text).bold());
        area.take_top(10.0);
        let mine = presets.iter().filter(|p| p.is_user()).count();
        let mut rows = vec![(Shelf::All, "All".to_owned(), presets.len()), (Shelf::Mine, "My presets".to_owned(), mine)];
        rows.extend(categories(presets).into_iter().map(|c| (
            Shelf::Category(c.to_owned()), c.to_owned(), presets.iter().filter(|p| p.category == c).count(),
        )));
        let id = Ui::id("preset-shelves");
        let view = *area;
        let offset = ui.scroll(id, view, rows.len() as f32 * ROW);
        for (i, (shelf, name, count)) in rows.into_iter().enumerate() {
            let row = Rect::new(view.x, view.y + i as f32 * ROW - offset, view.w - 8.0, ROW - 2.0);
            let visible = row.intersect(&view);
            if visible.h <= 0.0 {
                continue;
            }
            let on = self.shelf == shelf && self.search.trim().is_empty();
            let it = ui.interact(Ui::id_n(id, i), visible);
            if it.hovered {
                ui.set_cursor(MouseCursor::Hand);
            }
            ui.p.clipped(view, |p| {
                if on || it.hovered {
                    p.rrect(row, t.radius, if on { t.accent } else { t.control });
                }
                let color = if on { t.bg } else { t.text };
                let mut text = row.inset_xy(10.0, 0.0);
                p.text_in(
                    text.take_right(30.0), &count.to_string(),
                    Text::new(10.5, if on { t.bg } else { t.text_dim }).align(Align::Right),
                );
                widgets::text_in(p, text, &name, Text { bold: on, ..Text::new(12.5, color) });
            });
            if it.clicked {
                self.shelf = shelf;
                self.search.clear();
                ui.set_scroll(Ui::id("preset-list"), 0.0);
            }
        }
    }

    fn list(&mut self, ui: &mut Ui, area: Rect, presets: &[Preset], shown: &[usize], ctx: &mut Ctx) {
        let t = ui.theme;
        ui.p.rrect(area, t.radius, t.well);
        let view = area.inset(6.0);
        if shown.is_empty() {
            let text = if self.search.trim().is_empty() { "Nothing here yet: save a sound of your own below" } else { "No preset is called that" };
            ui.p.text_in(view, text, Text::new(12.5, t.text_dim).align(Align::Center));
            return;
        }
        ctx.hover(ui, view, "Click to load, and listen. Every load can be undone.");
        let current = ctx.core.preset();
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
            let asked = self.delete.as_ref() == Some(&preset.id);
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
                        widgets::cross(p, c, 3.2, if asked { t.danger } else { t.text_dim });
                    } else {
                        p.circle(c, 2.5, t.accent2);
                    }
                    text.take_right(16.0);
                }
                let side = if asked { "delete?" } else { &preset.category };
                let style = Text::new(10.5, if asked { t.danger } else { t.text_dim });
                let w = p.text_width(side, style).min(90.0);
                widgets::text_in(p, text.take_right(w), side, style);
                text.take_right(8.0);
                widgets::text_in(p, text, &preset.name, Text { bold: on, ..Text::new(12.5, t.text) });
            });
            if it.clicked {
                self.delete = None;
                if let Err(e) = ctx.core.load_preset(&preset.id) {
                    ctx.notify(format!("{}: {e}", preset.name), true);
                }
                ctx.reload();
                self.load(preset);
                self.sound = ctx.core.sound_id();
            }
            if gone {
                if !asked {
                    self.delete = Some(preset.id.clone());
                } else {
                    self.delete = None;
                    match ctx.core.delete_preset(&preset.id) {
                        Ok(()) => ctx.notify(format!("{} deleted", preset.name), false),
                        Err(e) => ctx.notify(format!("Cannot delete {}: {e}", preset.name), true),
                    }
                }
            }
            let about = match preset.id {
                PresetId::Factory(index) => string_engine::presets::about(ctx.kind, index),
                PresetId::User(_) => "",
            };
            if !about.is_empty() {
                ctx.hover(ui, visible, &format!("{}: {about}  \u{b7}  Click to load; undo brings yours back", preset.name));
            }
            if preset.is_user() {
                let hint = if asked { "Click once more: the file is deleted for good." } else { "Deletes this preset of yours." };
                ctx.hover(ui, trash, hint);
            }
        }
    }

    fn save_row(&mut self, ui: &mut Ui, area: Rect, ctx: &mut Ctx) {
        let t = ui.theme;
        let mut row = area.inset_xy(0.0, 3.0);
        let label = Text::new(11.5, t.text_dim);
        ui.p.text_in(row.take_left(84.0), "Save sound as", label);
        let before = self.name.clone();
        let done = ui.text_field(Ui::id(NAME), row.take_left(230.0), &mut self.name, 48);
        let entered = done && ui.input.key(Key::Enter);
        if self.name != before {
            self.replace = None;
        }
        row.take_left(12.0);
        ui.p.text_in(row.take_left(18.0), "in", label);
        ui.text_field(Ui::id(CATEGORY), row.take_left(130.0), &mut self.category, 24);
        row.take_left(4.0);
        let more = row.take_left(22.0);
        let menu = Ui::id("preset-categories");
        let presets = ctx.core.presets();
        let names: Vec<String> = categories(&presets).into_iter().filter(|c| *c != "Init").map(str::to_owned).collect();
        if widgets::sign_button(ui, menu, more, !names.is_empty(), widgets::chevron) {
            ui.open_menu(menu, more, names.clone(), None);
        }
        if let Some(name) = ui.menu_result(menu).and_then(|i| names.get(i)) {
            self.category.clone_from(name);
        }
        row.take_left(10.0);
        let ready = !self.name.trim().is_empty();
        let asked = self.replace.is_some();
        let button = row.take_left(84.0);
        let clicked = widgets::small_button(
            ui, Ui::id("preset-save"), button, if asked { "Replace" } else { "Save" }, ready,
        );
        if ready && (clicked || entered) {
            self.save(ctx);
        }
        ctx.hover(ui, button, "Saves the sound in your own preset folder.");
        row.take_left(12.0);
        if asked {
            ui.p.text_in(row, "You have a preset of that name: replace it?", Text::new(11.5, t.danger));
        } else if let Some(folder) = ctx.core.preset_folder() {
            widgets::text_in(&mut ui.p, row, &format!("into {}", folder.display()), Text::new(10.5, t.text_dim));
        }
    }

    fn save(&mut self, ctx: &mut Ctx) {
        let name = self.name.trim().to_owned();
        if self.replace.as_ref() != Some(&name) && ctx.core.preset_exists(&name) {
            self.replace = Some(name);
            return;
        }
        self.replace = None;
        match ctx.core.save_preset(&name, &self.category) {
            Ok(_) => {
                ctx.notify(format!("{name} saved"), false);
                self.shelf = Shelf::Mine;
                self.search.clear();
            }
            Err(e) => ctx.notify(format!("Cannot save {name}: {e}"), true),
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
        vec![make("One Drop", "Roots", false), make("Deep Space", "Dub", false), make("My Drop", "Roots", true)]
    }

    #[test]
    fn shelves_show_their_own_and_a_search_looks_everywhere() {
        let p = some();
        assert_eq!(categories(&p), ["Roots", "Dub"]);
        assert_eq!(listed(&p, &Shelf::All, " "), [0, 1, 2]);
        assert_eq!(listed(&p, &Shelf::Mine, ""), [2]);
        assert_eq!(listed(&p, &Shelf::Category("Dub".into()), ""), [1]);
        assert_eq!(listed(&p, &Shelf::Category("Dub".into()), "drop"), [0, 2]);
        assert_eq!(listed(&p, &Shelf::All, "ROOTS my"), [2]);
        assert!(listed(&p, &Shelf::All, "zither").is_empty());
    }
}
