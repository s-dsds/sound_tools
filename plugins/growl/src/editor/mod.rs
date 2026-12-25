//! The window. A placeholder for now: the preset, a way through the others and the macros.

use crate::core::Core;
use bass_engine::params::MACROS;
use bass_engine::patch;
use plugin_kit::Edit;
use std::sync::Arc;
use ui_kit::{Align, App, KnobStyle, Rect, Text, Ui};

pub const WIDTH: f32 = 1280.0;
pub const HEIGHT: f32 = 800.0;

pub struct Editor {
    core: Arc<Core>,
    /// The revision and macro values drawn last.
    drawn: (u64, [u64; patch::MACROS]),
}

impl Editor {
    pub fn new(core: Arc<Core>) -> Self {
        Self { core, drawn: (u64::MAX, [0; patch::MACROS]) }
    }

    fn look(&self) -> (u64, [u64; patch::MACROS]) {
        (self.core.revision(), std::array::from_fn(|i| self.core.params.get(MACROS.at(i, 0)).to_bits()))
    }
}

impl App for Editor {
    fn frame(&mut self, ui: &mut Ui) {
        self.drawn = self.look();
        let core = Arc::clone(&self.core);
        let doc = core.doc();
        let t = ui.theme;
        ui.p.rect(ui.bounds, t.bg);
        let mut area = ui.bounds.inset(24.0);
        let mut top = area.take_top(48.0);
        ui.p.text_in(top.take_left(140.0), "Growl", Text::new(28.0, t.text).bold());
        if ui.button(Ui::id("previous"), top.take_left(40.0).inset(6.0), "<") {
            core.previous_preset();
        }
        let modified = if core.is_modified() { " *" } else { "" };
        let title = format!("{} / {}{modified}", doc.category, doc.name);
        ui.p.text_in(top.take_left(320.0), &title, Text::new(t.font_large, t.text).align(Align::Center));
        if ui.button(Ui::id("next"), top.take_left(40.0).inset(6.0), ">") {
            core.next_preset();
        }
        area.take_top(40.0);
        let row = area.take_top(140.0);
        for (i, name) in doc.macro_names.iter().enumerate() {
            let index = MACROS.at(i, 0);
            let def = core.params.def(index);
            let value = core.params.normalized(index);
            let text = def.text(core.params.get(index));
            let style = KnobStyle { label: name, value_text: &text, bipolar: false, color: t.accent };
            let cell: Rect = row.column(i, patch::MACROS, 12.0);
            let slide = ui.knob(Ui::id_n(Ui::id("macro"), i), cell, value, def.to_normalized(def.default), style);
            if slide.began {
                core.param_edit(index, Edit::Begin);
            }
            if let Some(v) = slide.value {
                core.param_edit(index, Edit::Value(def.from_normalized(v)));
            }
            if slide.ended {
                core.param_edit(index, Edit::End);
            }
        }
    }

    fn poll(&mut self) -> bool {
        self.look() != self.drawn
    }
}
