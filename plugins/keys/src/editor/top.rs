//! The top bar: the preset, undo, the output.

use super::look::{self, INK};
use super::Editor;
use crate::params::VOLUME;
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
        self.logo(ui, row.take_left(112.0));
        self.preset_box(ui, row.take_left(380.0).inset_xy(0.0, 5.0));
        row.take_left(8.0);
        self.history(ui, row.take_left(110.0).inset_xy(0.0, 9.0));
        row.take_left(8.0);
        self.volume(ui, row.take_right(150.0).inset_xy(0.0, 5.0));
        row.take_right(8.0);
        self.output(ui, row);
    }

    fn logo(&self, ui: &mut Ui, area: Rect) {
        let t = ui.theme;
        // Three keys, one of them down.
        let y = area.center().y;
        for (i, down) in [0.0, 4.0, 0.0].into_iter().enumerate() {
            let rect = Rect::new(area.x + 2.0 + 9.0 * i as f32, y - 11.0 + down, 7.5, 20.0);
            ui.p.rrect(rect, 2.0, if down > 0.0 { t.accent } else { t.text });
        }
        ui.p.text(Pos::new(area.x + 38.0, y), "KEYS", Text::new(17.0, t.text).bold());
    }

    fn preset_box(&mut self, ui: &mut Ui, area: Rect) {
        let t = ui.theme;
        ui.well(area);
        let mut row = area.inset(3.0);
        let previous = row.take_left(24.0);
        if look::icon_button(ui, Ui::id("previous"), previous, true, |p, c, color| look::arrow(p, c, -1.0, color)) {
            self.core.previous_preset();
        }
        self.hover(ui, previous, "The preset before this one.");
        let save = row.take_right(46.0);
        let open = self.browser.is_some();
        if look::small_button(ui, Ui::id("save"), save, "Save", None) {
            self.open_presets(true);
        }
        self.hover(ui, save, "Saves the sound as a preset of your own.");
        row.take_right(3.0);
        let next = row.take_right(24.0);
        if look::icon_button(ui, Ui::id("next"), next, true, |p, c, color| look::arrow(p, c, 1.0, color)) {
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
                self.browser = None;
            } else {
                self.open_presets(false);
            }
        }
        let mut text = name.inset_xy(8.0, 0.0);
        look::chevron(&mut ui.p, Pos::new(text.right() - 4.0, text.center().y + 1.0), t.text_dim);
        text.take_right(14.0);
        let style = Text::new(10.0, t.text_faint);
        let title = Text::new(14.0, t.text).bold();
        // The category only where the whole name leaves room for it.
        let category = look::fit(&ui.p, &self.title.1, style, 62.0);
        let w = ui.p.text_width(&category, style) + 8.0;
        if ui.p.text_width(&self.title.0, title) + 12.0 + w <= text.w {
            ui.p.text_in(text.take_right(w), &category, style.align(Align::Right));
        }
        let modified = self.core.is_modified();
        let shown = look::fit(&ui.p, &self.title.0, title, text.w - 12.0);
        ui.p.text_in(text, &shown, title);
        if modified {
            let x = text.x + ui.p.text_width(&shown, title) + 8.0;
            ui.p.circle(Pos::new(x, text.center().y), 3.0, t.accent);
        }
        self.hover(ui, name, if modified { "Click for all presets. The dot: changed since it was loaded or saved." } else { "Click for all presets." });
    }

    /// Undo, redo, and a fresh start.
    fn history(&mut self, ui: &mut Ui, area: Rect) {
        let mut row = area;
        for back in [true, false] {
            let rect = row.take_left(28.0);
            let live = if back { self.core.can_undo() } else { self.core.can_redo() };
            if look::icon_button(ui, Ui::id_n(Ui::id("undo"), usize::from(back)), rect, live, |p, c, color| look::undo_icon(p, c, back, color)) {
                if back {
                    self.core.undo();
                } else {
                    self.core.redo();
                }
            }
            self.hover(ui, rect, if back { "Undo (Ctrl+Z)." } else { "Redo (Ctrl+Shift+Z)." });
            row.take_left(3.0);
        }
        row.take_left(4.0);
        if look::small_button(ui, Ui::id("init"), row, "Init", None) {
            self.core.init();
        }
        self.hover(ui, row, "Starts over from the plain tine piano. Undo brings the sound back.");
    }

    fn volume(&mut self, ui: &mut Ui, area: Rect) {
        let t = ui.theme;
        let it = self.handle(ui, Ui::id("volume"), area, &[(VOLUME, [1.0 / f64::from(area.w), 0.0])]);
        ui.well(area);
        let inner = area.inset(3.0);
        let full = self.core.params.normalized(VOLUME) as f32 * inner.w;
        let color = t.accent.alpha(if it.hovered || it.held { 0.6 } else { 0.42 });
        ui.p.clipped(Rect::new(inner.x, inner.y, full, inner.h), |p| p.rrect(inner, t.radius - 1.0, color));
        let words = inner.inset_xy(8.0, 0.0);
        ui.p.text_in(words, "Volume", Text::new(11.0, t.text));
        ui.p.text_in(words, &self.text(VOLUME), Text::new(11.0, t.text).align(Align::Right));
        self.hover_param(ui, area, VOLUME);
    }

    /// The scope, the meter and the number of voices.
    fn output(&mut self, ui: &mut Ui, area: Rect) {
        let t = ui.theme;
        let mut row = area.inset_xy(0.0, 5.0);
        let mut meters = row.take_right(34.0);
        row.take_right(6.0);
        let scope = row;
        ui.well(scope);
        let inner = scope.inset_xy(3.0, 3.0);
        ui.p.hline(inner.x, inner.right(), inner.center().y, t.border);
        if self.playing {
            let line: Vec<Pos> = self
                .tel
                .scope
                .iter()
                .enumerate()
                .map(|(i, v)| {
                    let v = if v.is_finite() { v.clamp(-1.0, 1.0) } else { 0.0 };
                    Pos::new(inner.x + inner.w * i as f32 / 255.0, inner.center().y - v * inner.h * 0.5)
                })
                .collect();
            look::glow_line(&mut ui.p, &line, 1.4, t.accent.mix(Color::WHITE, 0.3));
        }
        let voices = Rect::new(scope.x + 6.0, scope.y + 2.0, scope.w - 12.0, 12.0);
        if self.playing {
            ui.p.rrect(Rect::new(scope.right() - 52.0, scope.y + 1.5, 50.0, 13.0), 3.0, t.well.alpha(0.8));
            let text = if self.tel.voices == 1 { "1 voice".to_owned() } else { format!("{} voices", self.tel.voices) };
            ui.p.text_in(voices, &text, Text::new(9.5, t.text_dim).align(Align::Right));
        }
        self.hover(ui, scope, "The output: the last moment of it.");

        let clip = meters.take_top(5.0);
        meters.take_top(2.0);
        for (i, level) in self.level.iter().enumerate() {
            let light = clip.column(i, 2, 4.0);
            ui.p.rrect(light, 1.5, if self.level[i] >= 0.999 { t.danger } else { t.control });
            let bar = meters.column(i, 2, 4.0);
            ui.p.rrect(bar, 2.0, t.well);
            let full = meter(*level) * bar.h;
            if full > 1.0 {
                let lit = Rect::new(bar.x, bar.bottom() - full, bar.w, full);
                ui.p.clipped(lit, |p| p.rrect_gradient(bar, 2.0, t.accent, look::VOLT.mix(INK, 0.25)));
            }
            for db in [-12.0, -24.0, -36.0] {
                ui.p.hline(bar.x, bar.right(), bar.bottom() - bar.h * (1.0 - db / FLOOR), t.panel);
            }
        }
        let whole = Rect::new(clip.x, clip.y, clip.w, meters.bottom() - clip.y);
        let peak = self.level[0].max(self.level[1]);
        let text = if peak > 1e-4 { format!("Output {:.1} dB. The lights: it reached full scale.", 20.0 * peak.log10()) } else { "Output level. The lights: it reached full scale.".to_owned() };
        self.hover(ui, whole, &text);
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
