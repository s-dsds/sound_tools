//! The top bar: pages, the preset, undo, new sounds, the output.

use super::look::{self, INK};
use super::wiring::Rest;
use super::{Editor, Overlay, Page};
use crate::core::Task;
use bass_engine::params::{master, MASTER};
use ui_kit::{Align, Color, MouseCursor, Pos, Rect, Text, Ui};

/// How much Randomize may change.
const RANDOMNESS: [(&str, f32); 4] = [("A touch", 0.15), ("Some", 0.35), ("A lot", 0.65), ("Go crazy", 1.0)];
/// The lowest level on the meter, in dB.
const FLOOR: f32 = -48.0;

/// How full the meter is (0..=1) at a peak level.
fn meter(peak: f32) -> f32 {
    if peak > 1e-6 { (1.0 - 20.0 * peak.log10() / FLOOR).clamp(0.0, 1.0) } else { 0.0 }
}

impl Editor {
    pub(super) fn top_bar(&mut self, ui: &mut Ui, area: Rect) {
        let mut row = area;
        self.logo(ui, row.take_left(104.0));
        self.page_tabs(ui, row.take_left(214.0).inset_xy(0.0, 7.0));
        row.take_left(14.0);
        self.preset_box(ui, row.take_left(312.0).inset_xy(0.0, 5.0));
        row.take_left(8.0);
        self.new_sounds(ui, row.take_left(336.0).inset_xy(0.0, 9.0));
        let volume = row.take_right(52.0);
        self.knob(ui, MASTER.at(0, master::VOLUME), Rect::new(volume.x, volume.y - 4.0, volume.w, volume.h + 6.0), "Volume");
        row.take_right(6.0);
        self.choice(ui, MASTER.at(0, master::QUALITY), row.take_right(70.0).inset_xy(0.0, 11.0));
        row.take_right(8.0);
        row.take_left(10.0);
        self.output(ui, row);
    }

    fn logo(&self, ui: &mut Ui, area: Rect) {
        let t = ui.theme;
        // Teeth: an open mouth of a waveform.
        let c = Pos::new(area.x + 13.0, area.y + area.h * 0.5);
        let jaw = [(-11.0, -7.0), (-6.5, 1.5), (-2.5, -5.0), (1.5, 1.5), (5.5, -5.0), (10.0, -7.0), (7.0, -10.0), (-8.0, -10.0)];
        for way in [1.0, -1.0] {
            let points: Vec<Pos> = jaw.iter().map(|&(x, y)| Pos::new(c.x + x * way, c.y + (y + 0.8) * way)).collect();
            ui.p.polygon(&points, if way > 0.0 { t.accent } else { t.accent.mix(t.text, 0.75) });
        }
        ui.p.text(Pos::new(area.x + 30.0, c.y), "GROWL", Text::new(17.0, t.text).bold());
    }

    fn page_tabs(&mut self, ui: &mut Ui, area: Rect) {
        let t = ui.theme;
        ui.p.rrect(area, t.radius + 1.0, t.well);
        let pages = [
            (Page::Sound, "Sound", "Oscillators, sub, noise and the two filters."),
            (Page::Effects, "Effects", "Ten effects in any order, and the output."),
            (Page::Matrix, "Matrix", "Every modulation connection in one list."),
        ];
        for (i, (page, label, hint)) in pages.into_iter().enumerate() {
            // The last one has a number beside its name.
            let mut whole = area.inset(3.0);
            let last = whole.take_right(80.0);
            let rect = if i == 2 { last } else { whole.column(i, 2, 2.0).inset_xy(1.0, 0.0) };
            let on = self.page == page && matches!(self.overlay, Overlay::None | Overlay::Tables(_) | Overlay::Import(_));
            let it = ui.interact(Ui::id_n(Ui::id("page"), i), rect);
            if on || it.hovered {
                ui.p.rrect(rect, t.radius - 1.0, if on { t.accent } else { t.control });
            }
            let color = if on { INK } else if it.hovered { t.text } else { t.text_dim };
            let style = Text { bold: on, ..Text::new(12.0, color) };
            let slots = self.doc.slots.len();
            if page == Page::Matrix && slots > 0 {
                ui.p.text(Pos::new(rect.x + 9.0, rect.center().y), label, style);
                let badge = Rect::new(rect.right() - 23.0, rect.center().y - 7.0, 19.0, 14.0);
                ui.p.rrect(badge, 7.0, if on { INK } else { t.control_hover });
                ui.p.text_in(badge, &slots.to_string(), Text::new(9.5, if on { t.accent } else { t.text }).bold().align(Align::Center));
            } else {
                ui.p.text_in(rect, label, style.align(Align::Center));
            }
            if it.hovered {
                ui.set_cursor(MouseCursor::Hand);
            }
            if it.clicked {
                self.page = page;
                self.overlay = Overlay::None;
            }
            self.open_when_resting(ui, rect, Rest::Page(page));
            self.hover(ui, rect, hint);
        }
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
        let open = matches!(self.overlay, Overlay::Presets(_));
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
                self.overlay = Overlay::None;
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
        let category = look::fit(&ui.p, &self.doc.category, style, 62.0);
        let w = ui.p.text_width(&category, style) + 8.0;
        if ui.p.text_width(&self.doc.name, title) + 12.0 + w <= text.w {
            ui.p.text_in(text.take_right(w), &category, style.align(Align::Right));
        }
        let modified = self.core.is_modified();
        let shown = look::fit(&ui.p, &self.doc.name, title, text.w - 12.0);
        ui.p.text_in(text, &shown, title);
        if modified {
            let x = text.x + ui.p.text_width(&shown, title) + 8.0;
            ui.p.circle(Pos::new(x, text.center().y), 3.0, t.accent);
        }
        self.hover(ui, name, if modified { "Click for all presets. The dot: changed since it was loaded or saved." } else { "Click for all presets." });
    }

    /// Undo, redo, and the ways to a new sound.
    fn new_sounds(&mut self, ui: &mut Ui, area: Rect) {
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
        row.take_left(5.0);
        let init = row.take_left(42.0);
        if look::small_button(ui, Ui::id("init"), init, "Init", None) {
            self.core.init();
        }
        self.hover(ui, init, "Starts over from one plain oscillator and the sub. Undo brings the sound back.");
        row.take_left(5.0);
        let random = row.take_left(76.0);
        if look::small_button(ui, Ui::id("randomize"), random, "Randomize", None) {
            self.seed = self.seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            self.core.randomize(self.seed, self.randomness);
        }
        self.hover(ui, random, "Varies the movement and colour of this sound; loudness, pitch and sub stay. Click until you like it.");
        row.take_left(1.0);
        let more = row.take_left(18.0);
        let id = Ui::id("randomness");
        if look::icon_button(ui, id, more, true, look::chevron) {
            let current = RANDOMNESS.iter().position(|(_, amount)| *amount == self.randomness);
            ui.open_menu(id, more, RANDOMNESS.iter().map(|(name, _)| (*name).to_owned()).collect(), current);
        }
        if let Some((_, amount)) = ui.menu_result(id).and_then(|i| RANDOMNESS.get(i)) {
            self.randomness = *amount;
        }
        self.hover(ui, more, "How much Randomize changes.");
        row.take_left(8.0);
        self.resample_button(ui, row);
    }

    fn resample_button(&mut self, ui: &mut Ui, rect: Rect) {
        let t = ui.theme;
        let busy = self.core.task() == Some(Task::Resampling);
        let it = ui.interact(Ui::id("resample"), rect);
        let (top, bottom) = if it.held || busy {
            (t.accent.mix(INK, 0.4), t.accent.mix(INK, 0.5))
        } else if it.hovered {
            (t.accent.mix(Color::WHITE, 0.25), t.accent)
        } else {
            (t.accent.mix(Color::WHITE, 0.08), t.accent.mix(INK, 0.15))
        };
        ui.p.rrect_gradient(rect, t.radius, top, bottom);
        ui.p.text_in(rect, if busy { "RENDERING" } else { "RESAMPLE" }, Text::new(11.5, INK).bold().align(Align::Center));
        if it.hovered {
            ui.set_cursor(MouseCursor::Hand);
        }
        if it.clicked && !busy {
            self.core.resample();
        }
        self.hover(ui, rect, "Turns the whole sound, effects and all, into the wavetable of Osc 1, ready to be mangled again. Undo goes back.");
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
                .step_by(3)
                .enumerate()
                .map(|(i, v)| {
                    let v = if v.is_finite() { v.clamp(-1.0, 1.0) } else { 0.0 };
                    Pos::new(inner.x + inner.w * i as f32 / 170.0, inner.center().y - v * inner.h * 0.5)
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
        self.hover(ui, scope, "The output: two cycles of the note.");

        let clip = meters.take_top(5.0);
        meters.take_top(2.0);
        for (i, level) in self.level.iter().enumerate() {
            let light = clip.column(i, 2, 4.0);
            ui.p.rrect(light, 1.5, if self.clipped_at.is_some() { t.danger } else { t.control });
            let bar = meters.column(i, 2, 4.0);
            ui.p.rrect(bar, 2.0, t.well);
            let full = meter(*level) * bar.h;
            if full > 1.0 {
                let lit = Rect::new(bar.x, bar.bottom() - full, bar.w, full);
                ui.p.clipped(lit, |p| p.rrect_gradient(bar, 2.0, look::source_color(bass_engine::Source::Env1), look::LIME.mix(INK, 0.25)));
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
