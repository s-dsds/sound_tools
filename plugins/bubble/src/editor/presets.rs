//! The preset browser: every sound at once, in columns by category.

use super::look::{self, GOLD, GREEN, RED};
use super::Editor;
use crate::core::PresetId;
use bubble_engine::patch::clean_name;
use ui_kit::{Key, MouseCursor, Rect, Text, Ui};

const ROW: f32 = 23.0;
const COLUMN: f32 = 206.0;

/// The open browser.
#[derive(Default)]
pub(super) struct Browser {
    name: String,
    /// The preset whose deletion was asked for once.
    doomed: Option<PresetId>,
}

impl Browser {
    pub fn new(name: &str) -> Self {
        Self { name: name.to_owned(), doomed: None }
    }
}

impl Editor {
    pub(super) fn browser(&mut self, ui: &mut Ui, rect: Rect) {
        let Some(mut browser) = self.browser.take() else { return };
        ui.own_keys(&[Key::Escape]);
        ui.panel(rect);
        let mut inside = rect.inset_xy(14.0, 12.0);
        let mut foot = inside.take_bottom(28.0);
        inside.take_bottom(10.0);
        let mut close = ui.input.key(Key::Escape) && !ui.editing_text();

        let list = self.core.presets();
        let now = self.core.preset();
        let user = list.iter().filter(|p| matches!(p.id, PresetId::User(_))).count();
        let mut mine = inside.take_right(COLUMN);
        inside.take_right(12.0);
        let (mut x, mut y, mut category) = (inside.x, inside.y, "");
        for p in list.iter().take(list.len() - user) {
            if p.category != category {
                // A heading with at least its first rows, or the next column.
                y += if category.is_empty() { 0.0 } else { 10.0 };
                let rows = list.iter().filter(|q| q.category == p.category).count() as f32;
                if y + (rows + 1.0) * ROW > inside.bottom() {
                    (x, y) = (x + COLUMN + 8.0, inside.y);
                }
                look::heading(ui, Rect::new(x + 8.0, y, COLUMN, ROW), &p.category.to_uppercase());
                y += ROW;
                category = &p.category;
            }
            let row = Rect::new(x, y, COLUMN, ROW - 1.0);
            if self.preset_row(ui, row, &p.name, &p.id, now.as_ref()) {
                close = true;
            }
            y += ROW;
        }

        look::heading(ui, mine.take_top(ROW), "YOUR OWN");
        ui.well(mine);
        let view = mine.inset(4.0);
        let offset = ui.scroll(Ui::id("own presets"), view, user as f32 * ROW);
        if user == 0 {
            look::centred(ui, Rect::new(view.x, view.y + 8.0, view.w, 20.0), "Save one below", 11.5, ui.theme.text_faint);
        }
        for (i, p) in list[list.len() - user..].iter().enumerate() {
            let row = Rect::new(view.x, view.y + i as f32 * ROW - offset, view.w - 6.0, ROW - 1.0);
            if row.y < view.y - 1.0 || row.bottom() > view.bottom() + 1.0 {
                continue;
            }
            let mut name = row;
            let cross = name.take_right(24.0);
            let doomed = browser.doomed.as_ref() == Some(&p.id);
            if ui.button_ex(Ui::id_n(Ui::id("delete"), i), cross, if doomed { "!" } else { "\u{d7}" }, doomed, RED) {
                if doomed {
                    if let Err(e) = self.core.delete_preset(&p.id) {
                        self.say(e.to_string());
                    }
                    browser.doomed = None;
                } else {
                    browser.doomed = Some(p.id.clone());
                }
            }
            if self.preset_row(ui, name, &p.name, &p.id, now.as_ref()) {
                close = true;
            }
        }

        let done = foot.take_right(80.0);
        foot.take_right(8.0);
        let save = foot.take_right(110.0);
        foot.take_right(8.0);
        let field = foot.take_right(260.0);
        ui.text_field(Ui::id("preset name"), field, &mut browser.name, 48);
        let clean = clean_name(&browser.name);
        let exists = !clean.is_empty() && self.core.preset_exists(&clean);
        if ui.button_ex(Ui::id("save preset"), save, if exists { "Replace" } else { "Save" }, true, GREEN) && !clean.is_empty() {
            match self.core.save_preset(&clean) {
                Ok(_) => self.say(format!("Saved {clean}")),
                Err(e) => self.say(e.to_string()),
            }
        }
        close |= ui.button(Ui::id("close presets"), done, "Close");
        if !close {
            self.browser = Some(browser);
        }
    }

    /// A line of the browser. True when it was clicked twice: then the browser closes.
    fn preset_row(&mut self, ui: &mut Ui, row: Rect, name: &str, id: &PresetId, now: Option<&PresetId>) -> bool {
        let key = match id {
            PresetId::Factory(i) => Ui::id_n(Ui::id("factory"), *i),
            PresetId::User(path) => Ui::id(&path.to_string_lossy()),
        };
        let it = ui.interact(key, row);
        let selected = now == Some(id);
        if it.hovered || selected {
            ui.p.rrect(row, 4.0, if selected { GOLD.alpha(0.22) } else { ui.theme.control });
        }
        if it.hovered {
            ui.set_cursor(MouseCursor::Hand);
        }
        let color = if selected { GOLD } else { ui.theme.text };
        ui.p.text_in(row.inset_xy(8.0, 0.0), name, Text::new(ui.theme.font, color));
        // On the press, so that a sound held on the keyboard changes at once.
        if it.pressed && !it.double {
            if let Err(e) = self.core.load_preset(id) {
                self.say(e.to_string());
            }
        }
        it.double
    }
}
