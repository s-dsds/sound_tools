//! The plain controls: sliders and lists for a parameter, and the row for the whole section.

use super::{Editor, COLORS, GAP};
use dsp_kit::spec::Shape;
use horns_engine::params::{sect, section};
use ui_kit::{Align, Color, Rect, Text, Ui};

impl Editor {
    /// A slider with its name and value above it.
    pub(super) fn slider(&mut self, ui: &mut Ui, index: usize, rect: Rect, label: &str, color: Color) {
        let spec = Self::spec(index);
        let mut body = rect;
        let head = body.take_top(14.0);
        ui.p.text_in(head, label, ui.dim_style());
        ui.p.text_in(head, &self.text(index), Text::new(ui.theme.font_small, ui.theme.text).align(Align::Right));
        let default = f64::from(spec.to_normalized(spec.default));
        let slide = ui.slider(Ui::id_n(Ui::id("slider"), index), body, f64::from(self.place(index)), default, color);
        if slide.began {
            self.grab(index);
        }
        if let Some(v) = slide.value {
            self.turn(index, spec.from_normalized(v as f32));
        }
        self.hover(ui, rect, spec.hint);
    }

    /// A list of choices behind a button.
    pub(super) fn list(&mut self, ui: &mut Ui, index: usize, rect: Rect) {
        let spec = Self::spec(index);
        let Shape::Choice(labels) = spec.shape else { return };
        if let Some(choice) = ui.dropdown(Ui::id_n(Ui::id("list"), index), rect, labels, self.values[index] as usize) {
            self.set(index, choice as f32);
        }
        self.hover(ui, rect, spec.hint);
    }

    /// The choices side by side.
    pub(super) fn tabs(&mut self, ui: &mut Ui, index: usize, rect: Rect, color: Color) {
        let spec = Self::spec(index);
        let Shape::Choice(labels) = spec.shape else { return };
        for (i, label) in labels.iter().enumerate() {
            let on = self.values[index] as usize == i;
            if ui.button_ex(Ui::id_n(Ui::id_n(Ui::id("tab"), index), i), rect.column(i, labels.len(), 3.0), label, on, color) && !on {
                self.set(index, i as f32);
            }
        }
        self.hover(ui, rect, spec.hint);
    }

    /// What the three do together.
    pub(super) fn section_card(&mut self, ui: &mut Ui, area: Rect) {
        ui.panel(area);
        let mut row = area.inset_xy(12.0, 8.0);
        let lists = row.take_left(150.0);
        self.list(ui, section(sect::VOICING), lists.row(0, 2, 4.0));
        self.tabs(ui, section(sect::MODE), lists.row(1, 2, 4.0), ui.theme.accent2);
        row.take_left(2.0 * GAP);
        let row = row.inset_xy(0.0, 5.0);
        const SLIDERS: [(usize, &str); 7] = [
            (sect::BREATH, "Breath"), (sect::HAND, "Hand"), (sect::LOOSENESS, "Looseness"), (sect::SPREAD, "Spread"), (sect::SLUR, "Slur"),
            (sect::SLIDE, "Slide"), (sect::AIR, "Air"),
        ];
        for (i, (offset, label)) in SLIDERS.into_iter().enumerate() {
            let color = if offset == sect::SLIDE { COLORS[1] } else { ui.theme.accent2 };
            self.slider(ui, section(offset), row.column(i, SLIDERS.len(), 14.0), label, color);
        }
    }
}
