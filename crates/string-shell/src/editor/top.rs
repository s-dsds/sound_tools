//! The top bar: the name, the preset, undo, the chord, the output.

use super::widgets;
use super::{Editor, Overlay};
use crate::params::VOLUME;
use string_engine::Kind;
use ui_kit::{Align, Color, MouseCursor, Pos, Rect, Text, Ui};

/// The lowest level on the meter, in dB.
const FLOOR: f32 = -48.0;

/// How full the meter is (0..=1) at a peak level.
fn meter(peak: f32) -> f32 {
    if peak > 1e-6 { (1.0 - 20.0 * peak.log10() / FLOOR).clamp(0.0, 1.0) } else { 0.0 }
}

impl Editor {
    pub(super) fn top_bar(&mut self, ui: &mut Ui, area: Rect) {
        let mut row = area;
        self.logo(ui, row.take_left(178.0));
        self.preset_box(ui, row.take_left(320.0).inset_xy(0.0, 5.0));
        row.take_left(8.0);
        self.history(ui, row.take_left(118.0).inset_xy(0.0, 8.0));
        let volume = row.take_right(56.0);
        self.knob(ui, VOLUME, Rect::new(volume.x, volume.y - 5.0, volume.w, volume.h + 8.0), "Volume", true);
        row.take_right(8.0);
        self.meters(ui, row.take_right(30.0).inset_xy(0.0, 5.0));
        row.take_right(8.0);
        self.scope(ui, row.take_right(190.0).inset_xy(0.0, 5.0));
        row.take_right(10.0);
        self.chord(ui, row);
    }

    /// Four names, each written as its music would.
    fn logo(&self, ui: &mut Ui, area: Rect) {
        let t = ui.theme;
        let (x, y) = (area.x + 2.0, area.center().y);
        let style = |size: f32, color: Color| Text::new(size, color).bold();
        match self.kind {
            Kind::Upright => {
                // A record sleeve: a block of colour, big plain letters.
                ui.p.rect(Rect::new(x, y - 17.0, 9.0, 34.0), t.accent2);
                ui.p.rect(Rect::new(x + 11.0, y - 17.0, 3.0, 34.0), t.accent);
                ui.p.text(Pos::new(x + 22.0, y - 4.0), "UPRIGHT", style(25.0, t.text));
                ui.p.text(Pos::new(x + 23.0, y + 14.0), "double bass", Text::new(10.5, t.accent));
            }
            Kind::Offbeat => {
                let plate = Rect::new(x - 2.0, y - 18.0, 164.0, 36.0);
                ui.p.rect(plate, t.text);
                widgets::checkers(&mut ui.p, Rect::new(plate.x, plate.y, 27.0, 36.0), 4, t.text, t.panel);
                ui.p.text(Pos::new(plate.x + 37.0, y - 3.0), "OFFBEAT", style(23.0, t.panel));
                ui.p.text(Pos::new(plate.x + 38.0, y + 11.5), "reggae & ska guitar", Text::new(9.5, t.panel.alpha(0.8)));
            }
            Kind::Wacka => {
                // Letters with three shadows, as on a van.
                for (d, color) in [(4.5, 0x9c2f16), (3.0, 0xf5841f), (1.5, 0xecb93d)] {
                    ui.p.text(Pos::new(x + d, y - 4.0 + d), "WACKA", style(30.0, Color::hex(color)));
                }
                ui.p.text(Pos::new(x, y - 4.0), "WACKA", style(30.0, t.text));
                ui.p.text(Pos::new(x + 118.0, y - 5.0), "funk guitar", Text::new(9.5, t.text_dim));
                ui.p.text(Pos::new(x + 118.0, y + 7.0), "& wah", Text::new(9.5, t.text_dim));
            }
            Kind::Roots => {
                ui.p.text(Pos::new(x, y - 4.0), "ROOTS", style(30.0, t.accent));
                for (i, color) in [0xd9382c, 0xf2b632, 0x2f9450].into_iter().enumerate() {
                    ui.p.rect(Rect::new(x + 1.0 + 35.0 * i as f32, y + 14.0, 35.0, 3.5), Color::hex(color));
                }
                ui.p.text(Pos::new(x + 113.0, y - 5.0), "dub bass", Text::new(9.5, t.text_dim));
                ui.p.text(Pos::new(x + 113.0, y + 7.0), "guitar", Text::new(9.5, t.text_dim));
            }
        }
    }

    fn preset_box(&mut self, ui: &mut Ui, area: Rect) {
        let t = ui.theme;
        ui.well(area);
        let mut row = area.inset(3.0);
        let previous = row.take_left(24.0);
        if widgets::icon_button(ui, Ui::id("previous"), previous, true, |p, c, color| widgets::arrow(p, c, -1.0, color)) {
            self.core.previous_preset();
        }
        self.hover(ui, previous, "The preset before this one.");
        let save = row.take_right(46.0);
        let open = matches!(self.overlay, Overlay::Presets(_));
        if widgets::small_button(ui, Ui::id("save"), save, "Save", None) {
            self.open_presets(true);
        }
        self.hover(ui, save, "Saves the sound and its patterns as a preset of your own.");
        row.take_right(3.0);
        let next = row.take_right(24.0);
        if widgets::icon_button(ui, Ui::id("next"), next, true, |p, c, color| widgets::arrow(p, c, 1.0, color)) {
            self.core.next_preset();
        }
        self.hover(ui, next, "The preset after this one.");
        let name = row.inset_xy(4.0, 0.0);
        let it = ui.interact(Ui::id("preset"), name);
        if it.hovered || open {
            ui.p.rrect(name, t.radius - 1.0, t.control);
            ui.set_cursor(if it.hovered { MouseCursor::Hand } else { MouseCursor::Default });
        }
        if it.clicked {
            if open {
                self.overlay = Overlay::None;
            } else {
                self.open_presets(false);
            }
        }
        let mut text = name.inset_xy(8.0, 0.0);
        widgets::chevron(&mut ui.p, Pos::new(text.right() - 4.0, text.center().y + 1.0), t.text_dim);
        text.take_right(14.0);
        let style = Text::new(10.0, t.text_faint);
        let title = Text::new(14.0, t.text).bold();
        // The category only where the whole name leaves room for it.
        let category = widgets::fit(&ui.p, &self.doc.category, style, 70.0);
        let w = ui.p.text_width(&category, style) + 8.0;
        if ui.p.text_width(&self.doc.name, title) + 12.0 + w <= text.w {
            ui.p.text_in(text.take_right(w), &category, style.align(Align::Right));
        }
        let modified = self.core.is_modified();
        let shown = widgets::fit(&ui.p, &self.doc.name, title, text.w - 12.0);
        ui.p.text_in(text, &shown, title);
        if modified {
            let x = text.x + ui.p.text_width(&shown, title) + 8.0;
            ui.p.circle(Pos::new(x, text.center().y), 3.0, t.accent);
        }
        self.hover(
            ui, name,
            if modified { "Click for all presets. The dot: changed since it was loaded or saved." } else { "Click for all presets." },
        );
    }

    /// Undo, redo, and starting over.
    fn history(&mut self, ui: &mut Ui, area: Rect) {
        let mut row = area;
        for back in [true, false] {
            let rect = row.take_left(29.0);
            let live = if back { self.core.can_undo() } else { self.core.can_redo() };
            let id = Ui::id_n(Ui::id("undo"), usize::from(back));
            if widgets::icon_button(ui, id, rect, live, |p, c, color| widgets::undo_icon(p, c, back, color)) {
                if back {
                    self.core.undo();
                } else {
                    self.core.redo();
                }
            }
            self.hover(ui, rect, if back { "Undo (Ctrl+Z)." } else { "Redo (Ctrl+Shift+Z)." });
            row.take_left(3.0);
        }
        row.take_left(5.0);
        let init = row.take_left(44.0);
        if widgets::small_button(ui, Ui::id("init"), init, "Init", None) {
            self.core.init();
        }
        self.hover(ui, init, "Starts over from the plain instrument. Undo brings the sound back.");
    }

    /// The chord the left hand holds, or the lowest note.
    fn chord(&mut self, ui: &mut Ui, area: Rect) {
        let t = ui.theme;
        let name = if self.playing { self.tel.chord() } else { "" };
        if name.is_empty() {
            ui.p.text(area.center(), "\u{2013}", Text::new(20.0, t.text_faint.alpha(0.6)).align(Align::Center));
        } else {
            let style = Text::new(27.0, t.text).bold().align(Align::Center);
            let size = (27.0 * area.w / ui.p.text_width(name, style).max(1.0)).min(27.0);
            ui.p.text(area.center(), name, Text { size, ..style });
        }
        self.hover(ui, area, "The chord your left hand holds.");
    }

    fn scope(&mut self, ui: &mut Ui, scope: Rect) {
        let t = ui.theme;
        ui.well(scope);
        let inner = scope.inset_xy(3.0, 3.0);
        ui.p.hline(inner.x, inner.right(), inner.center().y, t.border);
        if self.playing {
            const STEP: usize = 4;
            let last = ((string_engine::telemetry::SCOPE - 1) / STEP) as f32;
            let line: Vec<Pos> = self
                .tel
                .scope
                .iter()
                .step_by(STEP)
                .enumerate()
                .map(|(i, v)| {
                    let v = if v.is_finite() { v.clamp(-1.0, 1.0) } else { 0.0 };
                    Pos::new(inner.x + inner.w * i as f32 / last, inner.center().y - v * inner.h * 0.5)
                })
                .collect();
            ui.p.polyline(&line, 5.0, t.accent.alpha(0.16));
            ui.p.polyline(&line, 1.5, t.accent);
        }
        self.hover(ui, scope, "The output: about two cycles of the note.");
    }

    fn meters(&mut self, ui: &mut Ui, area: Rect) {
        let t = ui.theme;
        let mut rest = area;
        let clip = rest.take_top(5.0);
        rest.take_top(2.0);
        for (i, level) in self.level.iter().enumerate() {
            let light = clip.column(i, 2, 4.0);
            ui.p.rrect(light, 1.5, if self.clipped_at.is_some() { t.danger } else { t.control });
            let bar = rest.column(i, 2, 4.0);
            ui.p.rrect(bar, 2.0, t.well);
            // Whole pixels: a level that hardly moves is not painted again.
            let full = (meter(*level) * bar.h).round();
            if full >= 1.0 {
                let lit = Rect::new(bar.x, bar.bottom() - full, bar.w, full);
                ui.p.clipped(lit, |p| p.rrect_gradient(bar, 2.0, t.accent, t.accent2));
            }
            for db in [-12.0, -24.0, -36.0] {
                ui.p.hline(bar.x, bar.right(), bar.bottom() - bar.h * (1.0 - db / FLOOR), t.bg);
            }
        }
        let peak = self.level[0].max(self.level[1]);
        let level = if peak > 1e-4 { format!("Output {:.1} dB", 20.0 * peak.log10()) } else { "Output level".to_owned() };
        let text = format!("{level}. The lights: it reached full scale.");
        self.hover(ui, area, &text);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_meter_is_empty_in_silence_and_full_at_full_scale() {
        assert_eq!((meter(0.0), meter(1.0), meter(4.0)), (0.0, 1.0, 1.0));
        assert!((meter(10f32.powf(-24.0 / 20.0)) - 0.5).abs() < 1e-4);
        assert_eq!(meter(f32::NAN), 0.0);
    }
}
