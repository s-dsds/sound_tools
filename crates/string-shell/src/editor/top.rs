//! The bar at the top: the name, the preset and its takes, undo, the pages, the chord, the output.

use super::{widgets, Editor, Tab};
use crate::params::VOLUME;
use string_engine::telemetry::SCOPE;
use string_engine::Kind;
use ui_kit::{Align, MouseCursor, Pos, Rect, Text, Ui};

/// The lowest level on the meter, in dB.
const FLOOR: f32 = -48.0;
/// The last bars of the meter light up at the ceiling.
const HOT: usize = 3;
/// How long the meter remembers that the output hit the ceiling.
const CLIP_SECONDS: f64 = 1.5;

/// Where everything is, for a bar that starts at 0, 0.
const NAME: Rect = Rect::new(20.0, 11.0, 108.0, 30.0);
const PRESET: Rect = Rect::new(130.0, 11.0, 444.0, 30.0);
const UNDO: Rect = Rect::new(584.0, 13.0, 28.0, 26.0);
const REDO: Rect = Rect::new(612.0, 13.0, 28.0, 26.0);
const TABS: Rect = Rect::new(652.0, 11.0, 232.0, 30.0);
const MOST_TABS: usize = 3;
const CHORD: Rect = Rect::new(890.0, 8.0, 112.0, 36.0);
const METER: Rect = Rect::new(1008.0, 12.0, 103.0, 28.0);
const VOLUME_BAR: Rect = Rect::new(1130.0, 12.0, 90.0, 28.0);
/// From one bar of the meter to the next.
const BAR: f32 = 5.0;
/// Width of the button of a take.
const TAKE: f32 = 64.0;

fn at(area: Rect, part: Rect) -> Rect {
    Rect { x: area.x + part.x, y: area.y + part.y, ..part }
}

/// The button of a page. They are as wide in every window.
pub(super) fn tab(area: Rect, kind: Kind, tab: Tab) -> Rect {
    at(area, TABS).column(Tab::of(kind).iter().position(|t| *t == tab).unwrap_or(0), MOST_TABS, 4.0)
}

/// The buttons of the takes stand at the right end of the box with the preset, which gets what is left.
pub(super) fn take(area: Rect, kind: Kind, i: usize) -> Rect {
    let count = kind.takes().len();
    let all = at(area, PRESET);
    Rect::new(all.right() - TAKE * (count - i.min(count)) as f32, all.y, TAKE, all.h)
}

pub(super) fn undo(area: Rect, back: bool) -> Rect {
    at(area, if back { UNDO } else { REDO })
}

/// An effect has it at its way out.
pub(super) fn volume(area: Rect, kind: Kind) -> Option<Rect> {
    (!kind.is_effect()).then(|| at(area, VOLUME_BAR))
}

/// How full the meter is (0..=1) at a peak level.
fn meter(peak: f32) -> f32 {
    if peak > 1e-6 { (1.0 - 20.0 * peak.log10() / FLOOR).clamp(0.0, 1.0) } else { 0.0 }
}

/// The output as it is shown: it falls slowly after peaks.
#[derive(Default)]
pub(super) struct Level {
    pub shown: f32,
    /// When it last hit the ceiling.
    pub clipped: Option<f64>,
}

impl Level {
    pub fn follow(&mut self, peaks: [f32; 2], time: f64, dt: f32) {
        let peak = peaks.into_iter().filter(|p| p.is_finite()).fold(0.0, f32::max);
        self.shown = (self.shown * (-4.0 * dt).exp()).max(peak);
        if self.shown < 1e-4 {
            self.shown = 0.0;
        }
        if peak >= 0.999 {
            self.clipped = Some(time);
        }
        if self.clipped.is_some_and(|at| time - at > CLIP_SECONDS) {
            self.clipped = None;
        }
    }
}

impl Editor {
    pub(super) fn top_bar(&mut self, ui: &mut Ui, area: Rect) {
        let t = ui.theme;
        ui.p.rect(area, t.panel);
        let name = self.ctx.kind.name().to_uppercase();
        ui.p.text_in(at(area, NAME), &name, Text::new(22.0, t.accent).bold());
        let mut presets = at(area, PRESET);
        if let Some(now) = self.ctx.core.take() {
            presets.w = take(area, self.ctx.kind, 0).x - presets.x - 8.0;
            self.takes(ui, area, now);
        }
        self.preset_box(ui, presets);
        for back in [true, false] {
            self.undo_button(ui, undo(area, back), back);
        }
        for &page in Tab::of(self.ctx.kind) {
            self.tab_button(ui, tab(area, self.ctx.kind, page), page);
        }
        if !self.ctx.kind.is_effect() {
            self.chord(ui, at(area, CHORD));
        }
        let mut meter = at(area, METER);
        if let Some(volume) = volume(area, self.ctx.kind) {
            self.volume(ui, volume);
        } else {
            (meter.x, meter.w) = (meter.x - 41.0, meter.w + 150.0);
        }
        self.meter(ui, meter);
    }

    /// The takes of the sound: another one while it plays.
    fn takes(&mut self, ui: &mut Ui, area: Rect, now: usize) {
        let (t, kind) = (ui.theme, self.ctx.kind);
        let [first, last] = [0, kind.takes().len() - 1].map(|i| take(area, kind, i));
        ui.p.rrect(Rect::new(first.x, first.y, last.right() - first.x, first.h), t.radius, t.bg);
        for (i, one) in kind.takes().iter().enumerate() {
            let rect = take(area, kind, i);
            let it = ui.interact(Ui::id_n(Ui::id("take"), i), rect);
            let on = i == now;
            if on {
                ui.p.rrect(rect.inset(3.0), t.radius - 2.0, t.accent.mix(t.panel, 0.74));
                ui.p.rrect(Rect::new(rect.x + 14.0, rect.bottom() - 6.0, rect.w - 28.0, 2.0), 1.0, t.accent);
            } else if it.hovered {
                ui.p.rrect(rect.inset(3.0), t.radius - 2.0, t.control);
            }
            let style = Text::new(11.5, if on || it.hovered { t.text } else { t.text_dim }).align(Align::Center);
            ui.p.text_in(rect, one.name, Text { bold: on, ..style });
            if it.hovered {
                ui.set_cursor(MouseCursor::Hand);
            }
            if it.clicked && self.ctx.core.set_take(i) {
                self.ctx.reload();
            }
            self.ctx.hover(ui, rect, &format!("{}: {}", one.name, one.about));
        }
    }

    fn preset_box(&mut self, ui: &mut Ui, area: Rect) {
        let t = ui.theme;
        ui.p.rrect(area, t.radius, t.bg);
        let mut row = area;
        for (way, rect) in [(-1.0, row.take_left(28.0)), (1.0, row.take_right(28.0))] {
            let id = Ui::id(if way < 0.0 { "previous" } else { "next" });
            if widgets::sign_button(ui, id, rect.inset(3.0), true, |p, c, color| widgets::arrow(p, c, way, color)) {
                if way < 0.0 {
                    self.ctx.core.previous_preset();
                } else {
                    self.ctx.core.next_preset();
                }
                self.ctx.reload();
            }
            self.ctx.hover(ui, rect, if way < 0.0 { "The preset before this one." } else { "The preset after this one." });
        }
        let it = ui.interact(Ui::id("preset"), row);
        let open = self.browser.is_some();
        if it.hovered || open {
            ui.p.rrect(row.inset_xy(0.0, 3.0), t.radius - 2.0, t.panel);
        }
        if it.hovered {
            ui.set_cursor(MouseCursor::Hand);
        }
        if it.clicked {
            self.show_presets(!open);
        }
        let mut text = row.inset_xy(10.0, 0.0);
        let (title, aside) = (Text::new(14.0, t.text).bold(), Text::new(11.0, t.text_dim));
        // The category only where the whole name leaves room for it.
        let doc = &self.ctx.doc;
        let category = widgets::fit(&ui.p, &doc.category, aside, 90.0);
        let w = ui.p.text_width(&category, aside) + 8.0;
        if ui.p.text_width(&doc.name, title) + 14.0 + w <= text.w {
            ui.p.text_in(text.take_right(w), &category, aside.align(Align::Right));
        }
        let modified = self.ctx.core.is_modified();
        let shown = widgets::fit(&ui.p, &doc.name, title, text.w - 14.0);
        ui.p.text_in(text, &shown, title);
        if modified {
            let x = text.x + ui.p.text_width(&shown, title) + 8.0;
            ui.p.circle(Pos::new(x, text.center().y), 3.0, t.accent);
        }
        let hint = "Click for all presets, and to save this sound.";
        self.ctx.hover(ui, row, &if modified { format!("{hint} The dot: changed since it was loaded or saved.") } else { hint.into() });
    }

    fn undo_button(&mut self, ui: &mut Ui, rect: Rect, back: bool) {
        let core = &self.ctx.core;
        let (live, what) = if back { (core.can_undo(), core.undo_label()) } else { (core.can_redo(), core.redo_label()) };
        let id = Ui::id(if back { "undo" } else { "redo" });
        if widgets::sign_button(ui, id, rect, live, |p, c, color| widgets::undo_sign(p, c, back, color)) {
            self.ctx.undo(back);
        }
        let what = what.map_or(String::new(), |what| format!(": {what}"));
        self.ctx.hover(ui, rect, &if back { format!("Undo{what} (Ctrl+Z)") } else { format!("Redo{what} (Ctrl+Shift+Z)") });
    }

    fn tab_button(&mut self, ui: &mut Ui, rect: Rect, tab: Tab) {
        let t = ui.theme;
        let it = ui.interact(Ui::id_n(Ui::id("tab"), tab as usize), rect);
        let on = self.tab == tab && self.browser.is_none();
        if on || it.hovered {
            ui.p.rrect(rect, t.radius, if on { t.accent } else { t.control });
        }
        let color = if on { self.ctx.look.ink } else if it.hovered { t.text } else { t.text_dim };
        ui.p.text_in(rect, tab.name(), Text::new(13.0, color).bold().align(Align::Center));
        if it.hovered {
            ui.set_cursor(MouseCursor::Hand);
        }
        if it.clicked {
            self.show(tab);
        }
        self.ctx.hover(ui, rect, tab.hint());
    }

    /// The chord the left hand holds, or the lowest note.
    fn chord(&mut self, ui: &mut Ui, area: Rect) {
        let t = ui.theme;
        let name = if self.ctx.playing { self.ctx.tel.chord() } else { "" };
        if name.is_empty() {
            ui.p.text(area.center(), "\u{2013}", Text::new(18.0, t.text_faint.alpha(0.6)).align(Align::Center));
        } else {
            let style = Text::new(24.0, t.text).bold().align(Align::Center);
            let size = (24.0 * area.w / ui.p.text_width(name, style).max(1.0)).min(24.0);
            ui.p.text(area.center(), name, Text { size, ..style });
        }
        self.ctx.hover(ui, area, "The chord your left hand holds.");
    }

    /// As many bars as it is loud, in the shape of the wave.
    fn meter(&mut self, ui: &mut Ui, area: Rect) {
        let t = ui.theme;
        let bars = ((area.w + 2.0) / BAR) as usize;
        let full = meter(self.level.shown) * bars as f32;
        let swing = |part: &[f32]| part.iter().filter(|v| v.is_finite()).fold(0.0f32, |most, v| most.max(v.abs()));
        let scope = &self.ctx.tel.scope;
        let whole = swing(scope).max(0.01);
        for i in 0..bars {
            let part = swing(&scope[i * SCOPE / bars..(i + 1) * SCOPE / bars]);
            // Whole pixels: a wave that hardly moves is not painted again.
            let h = if self.ctx.playing { (4.0 + 15.0 * part / whole).round() } else { 4.0 };
            let hot = i + HOT >= bars;
            let color = if hot && self.level.clipped.is_some() {
                t.danger
            } else if (i as f32) < full {
                t.accent
            } else {
                t.border
            };
            ui.p.rrect(Rect::new(area.x + BAR * i as f32, area.center().y - 0.5 * h, 3.0, h), 1.0, color);
        }
        let level = match self.level.shown > 1e-4 {
            true => format!("Output {:.1} dB", 20.0 * self.level.shown.log10()),
            false => "The output".to_owned(),
        };
        self.ctx.hover(ui, area, &format!("{level}. The last bars turn red when it reached full scale."));
    }

    fn volume(&mut self, ui: &mut Ui, area: Rect) {
        let ctx = &mut self.ctx;
        if ctx.typed_over(ui, VOLUME, area) {
            return;
        }
        let it = ui.interact(super::control::param_id(VOLUME), area);
        ctx.pull(ui, VOLUME, it, Pos::new(area.w, 0.0));
        let (t, hot) = (ui.theme, it.hovered || it.held);
        let text = if hot { ctx.value_text(VOLUME) } else { "Volume".to_owned() };
        ui.p.text(Pos::new(area.x, area.y + 9.0), &text, Text::new(10.5, if hot { t.text } else { t.text_dim }));
        let bar = Rect::new(area.x, area.y + 18.0, area.w, 5.0);
        widgets::bar(ui, bar, 0.0, ctx.position(VOLUME) as f32, if hot { t.accent } else { t.text });
        ctx.hint_param(ui, area, VOLUME);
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

    #[test]
    fn a_peak_falls_slowly_and_the_ceiling_is_remembered_for_a_while() {
        let mut level = Level::default();
        level.follow([0.2, 1.0], 0.0, 0.03);
        level.follow([0.0, f32::NAN], 0.1, 0.1);
        assert!((0.5..0.8).contains(&level.shown) && level.clipped.is_some(), "{}", level.shown);
        (2..40).for_each(|i| level.follow([0.0; 2], f64::from(i) * 0.1, 0.1));
        assert_eq!((level.shown, level.clipped), (0.0, None));
    }

    #[test]
    fn nothing_in_the_bar_lies_on_anything_else() {
        let parts = [NAME, PRESET, UNDO, REDO, TABS, CHORD, METER, VOLUME_BAR];
        for pair in parts.windows(2) {
            assert!(pair[0].right() <= pair[1].x, "{pair:?}");
        }
        assert!(parts.iter().all(|r| r.bottom() <= super::super::TOP_H) && VOLUME_BAR.right() <= super::super::WIDTH - 20.0);
    }

    #[test]
    fn the_takes_leave_room_for_the_name() {
        let area = Rect::new(0.0, 0.0, 1240.0, 52.0);
        for kind in Kind::INSTRUMENTS {
            let takes: Vec<Rect> = (0..kind.takes().len()).map(|i| take(area, kind, i)).collect();
            assert!(takes[0].x - PRESET.x > 230.0 && takes[takes.len() - 1].right() < UNDO.x, "{kind:?}");
            assert!(takes.windows(2).all(|two| two[0].right() <= two[1].x));
        }
    }
}
