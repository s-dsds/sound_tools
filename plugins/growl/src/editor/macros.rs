//! The eight macros: always on screen, their names also handles to drag.

use super::look::{self, source_color};
use super::Editor;
use bass_engine::params::MACROS as BLOCK;
use bass_engine::patch::MACROS;
use bass_engine::Source;
use ui_kit::{Align, Rect, Text, Ui};

const FIELD: &str = "macro-name";

impl Editor {
    pub(super) fn macros_panel(&mut self, ui: &mut Ui, area: Rect) {
        ui.panel(area);
        let inner = area.inset(8.0);
        for i in 0..MACROS {
            let cell = inner.row(i / 4, 2, 8.0).column(i % 4, 4, 4.0);
            self.macro_cell(ui, cell, i);
        }
    }

    fn macro_cell(&mut self, ui: &mut Ui, cell: Rect, i: usize) {
        let t = ui.theme;
        let source = Source::ALL[Source::Macro1.index() + i];
        let color = source_color(source);
        let mut rest = cell;
        let chip = rest.take_top(24.0);
        rest.take_top(6.0);
        if self.macro_name.as_ref().is_some_and(|(k, _)| *k == i) {
            self.macro_field(ui, chip, i);
        } else {
            let id = Ui::id_n(Ui::id("macro-chip"), i);
            let it = self.drag_source(ui, id, chip, source);
            if it.pressed && it.double {
                self.wire = None;
                self.macro_name = Some((i, self.doc.macro_names[i].clone()));
                ui.set_focus(Ui::id(FIELD));
            }
            ui.p.rrect(chip, t.radius, if it.hovered { t.control_hover } else { t.control });
            let name = self.doc.macro_names[i].trim();
            let name = if name.is_empty() { source.name() } else { name };
            let label = Rect::new(chip.x + 4.0, chip.y - 1.0, chip.w - 8.0, chip.h);
            look::text_in(&mut ui.p, label, name, Text::new(10.5, color).bold().align(Align::Center));
            self.level_bar(ui, chip, source, color);
            self.hover(ui, chip, "Drag onto any knob to have this macro move it. Double click to rename.");
        }
        // Its own value for a label: the name is on the handle. A dash while it moves nothing.
        let used = self.doc.slots.iter().any(|s| s.source == source || s.via == Some(source));
        let value = if used { self.value_text(BLOCK.at(i, 0)) } else { "\u{2013}".to_owned() };
        self.knob(ui, BLOCK.at(i, 0), rest, &value);
    }

    fn macro_field(&mut self, ui: &mut Ui, rect: Rect, i: usize) {
        let Some((_, mut name)) = self.macro_name.take() else { return };
        let done = ui.text_field(Ui::id(FIELD), rect, &mut name, 16);
        self.hint = "Type a name and press Enter".to_owned();
        if !done {
            self.macro_name = Some((i, name));
        } else if !ui.input.key(ui_kit::Key::Escape) {
            let name = if name.trim().is_empty() { format!("Macro {}", i + 1) } else { name.trim().to_owned() };
            self.change(|p| p.macro_names[i] = name);
        }
    }
}
