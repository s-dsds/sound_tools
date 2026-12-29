//! Below the instrument: how it answers the hand, the preamp and the tremolo.

use super::look::{self, INK};
use super::Editor;
use keys_engine::drive_curve;
use keys_engine::params::{amp, keys, master, table, trem, AMP, KEYS, MASTER, TREM};
use ui_kit::{Align, Color, MouseCursor, Pos, Rect, Text, Ui};

const TOUCH: [usize; 9] = [
    KEYS.at(keys::HARDNESS),
    KEYS.at(keys::DYNAMICS),
    KEYS.at(keys::PEDAL),
    KEYS.at(keys::DECAY),
    KEYS.at(keys::RELEASE),
    KEYS.at(keys::NOISE),
    KEYS.at(keys::AGE),
    MASTER.at(master::TUNE),
    MASTER.at(master::BEND),
];

/// The names of the choices of a parameter.
fn choices(index: usize) -> &'static [&'static str] {
    match table()[index].spec.shape {
        dsp_kit::spec::Shape::Choice(names) => names,
        _ => &[],
    }
}

impl Editor {
    pub(super) fn panels(&mut self, ui: &mut Ui, area: Rect) {
        let mut row = area;
        let touch = row.take_left(424.0);
        row.take_left(8.0);
        let preamp = row.take_left(350.0);
        row.take_left(8.0);
        self.touch(ui, touch);
        self.preamp(ui, preamp);
        self.tremolo(ui, row);
    }

    /// A value to drag sideways: its name, what it is, and a bar. From the middle where that is its zero.
    pub(super) fn bar(&mut self, ui: &mut Ui, index: usize, rect: Rect, live: bool) {
        let t = ui.theme;
        let spec = &table()[index].spec;
        let it = self.handle(ui, Ui::id_n(Ui::id("bar"), index), rect, &[(index, [1.0 / f64::from(rect.w), 0.0])]);
        let lit = it.hovered || it.held;
        let mut words = rect.inset_xy(1.0, 0.0);
        let line = words.take_bottom(9.0);
        let strong = if live { t.text } else { t.text_faint };
        let text = self.text(index);
        ui.p.text_in(words, spec.name, Text::new(11.0, if lit { t.text } else { t.text_dim }));
        ui.p.text_in(words, &text, Text::new(11.0, strong).align(Align::Right));
        let groove = Rect::new(line.x, line.y + 1.0, line.w, 6.0);
        ui.p.rrect(groove, 3.0, t.well);
        let at = self.core.params.normalized(index) as f32;
        let zero = if spec.min < 0.0 && spec.max > 0.0 && index != MASTER.at(master::VOLUME) { 0.5 } else { 0.0 };
        let (from, to) = (at.min(zero), at.max(zero));
        let color = if !live { t.text_faint } else if lit { t.accent.mix(Color::WHITE, 0.3) } else { t.accent };
        ui.p.rrect(Rect::new(groove.x + from * groove.w, groove.y, ((to - from) * groove.w).max(2.0), groove.h), 3.0, color);
        self.hover_param(ui, rect, index);
    }

    fn touch(&mut self, ui: &mut Ui, area: Rect) {
        ui.panel(area);
        let mut inner = area.inset_xy(12.0, 9.0);
        look::heading(ui, inner.take_top(14.0), "TOUCH");
        for (i, index) in TOUCH.into_iter().enumerate() {
            let cell = inner.column(i % 3, 3, 18.0).row(i / 3, 3, 6.0);
            self.bar(ui, index, cell.centered(cell.w, 34.0), true);
        }
    }

    /// A heading with a switch. True if it is on.
    fn switch(&mut self, ui: &mut Ui, area: Rect, index: usize, name: &str) -> bool {
        let t = ui.theme;
        let on = self.is_on(index);
        let it = ui.interact(Ui::id_n(Ui::id("switch"), index), area);
        if it.clicked {
            self.flip(index);
        }
        if it.hovered {
            ui.set_cursor(MouseCursor::Hand);
        }
        look::heading(ui, area, name);
        let track = Rect::new(area.right() - 28.0, area.center().y - 7.0, 28.0, 14.0);
        ui.p.rrect(track, 7.0, if on { t.accent } else { t.control });
        let x = if on { track.right() - 7.0 } else { track.x + 7.0 };
        ui.p.circle(Pos::new(x, track.center().y), 5.0, if on { INK } else { t.text_dim });
        self.hover_param(ui, area, index);
        on
    }

    fn preamp(&mut self, ui: &mut Ui, area: Rect) {
        let t = ui.theme;
        ui.panel(area);
        let mut inner = area.inset_xy(12.0, 9.0);
        let on = self.switch(ui, inner.take_top(14.0), AMP.at(amp::ON), "PREAMP");
        inner.take_top(8.0);
        // The bend of the preamp, to be pushed up.
        let drive = AMP.at(amp::DRIVE);
        let plot = inner.take_left(132.0);
        let it = self.handle(ui, Ui::id("drive"), plot, &[(drive, [0.0, -1.0 / 130.0])]);
        ui.well(plot);
        let field = plot.inset(8.0);
        let c = field.center();
        ui.p.hline(field.x, field.right(), c.y, t.border);
        ui.p.vline(c.x, field.y, field.bottom(), t.border);
        let amount = self.get(drive) as f32;
        let most = drive_curve(amount, 1.0).max(-drive_curve(amount, -1.0)).max(1e-3);
        let line: Vec<Pos> = (0..=48)
            .map(|k| {
                let x = k as f32 / 24.0 - 1.0;
                Pos::new(c.x + 0.5 * field.w * x, c.y - 0.5 * field.h * (drive_curve(amount, x) / most))
            })
            .collect();
        let color = if !on { t.text_faint } else if it.hovered || it.held { t.accent.mix(Color::WHITE, 0.3) } else { t.accent };
        look::glow_line(&mut ui.p, &line, 2.0, color);
        let corner = Rect::new(plot.x + 7.0, plot.y + 5.0, plot.w - 14.0, 13.0);
        ui.p.text_in(corner, "Drive", Text::new(10.5, t.text_dim));
        ui.p.text_in(Rect::new(corner.x, plot.bottom() - 18.0, corner.w, 13.0), &self.text(drive), Text::new(10.5, t.text).align(Align::Right));
        self.hover_param(ui, plot, drive);

        inner.take_left(14.0);
        self.bar(ui, AMP.at(amp::BASS), inner.take_top(30.0), on);
        inner.take_top(6.0);
        self.bar(ui, AMP.at(amp::TREBLE), inner.take_top(30.0), on);
        inner.take_top(9.0);
        let speaker = AMP.at(amp::SPEAKER);
        let now = self.get(speaker) as usize;
        for (i, name) in choices(speaker).iter().enumerate() {
            let rect = inner.column(i % 2, 2, 5.0).row(i / 2, 2, 5.0);
            let text = if i == 0 { "No speaker" } else { name };
            if look::small_button(ui, Ui::id_n(Ui::id("speaker"), i), rect, text, (i == now).then_some(if on { t.accent } else { t.text_faint })) {
                self.core.param_set(speaker, i as f64);
            }
        }
        self.hover_param(ui, inner, speaker);
    }

    fn tremolo(&mut self, ui: &mut Ui, area: Rect) {
        let t = ui.theme;
        ui.panel(area);
        let mut inner = area.inset_xy(12.0, 9.0);
        let on = self.switch(ui, inner.take_top(14.0), TREM.at(trem::ON), "TREMOLO");
        inner.take_top(8.0);
        self.bar(ui, TREM.at(trem::WIDTH), inner.take_bottom(30.0), on);
        inner.take_bottom(8.0);
        let (rate, depth) = (TREM.at(trem::RATE), TREM.at(trem::DEPTH));
        let it = self.handle(ui, Ui::id("tremolo"), inner, &[(rate, [1.0 / f64::from(inner.w), 0.0]), (depth, [0.0, 1.0 / f64::from(inner.h)])]);
        ui.well(inner);
        let field = inner.inset_xy(1.0, 12.0);
        // Two seconds of it: both sides, that go apart with the width.
        let (hz, deep, apart) = (self.get(rate) as f32, self.get(depth) as f32, self.get(TREM.at(trem::WIDTH)) as f32);
        let wave = |phase: f32| -> Vec<Pos> {
            (0..=240)
                .map(|k| {
                    let s = k as f32 / 120.0;
                    let down = 0.5 - 0.5 * ((s * hz + phase) * std::f32::consts::TAU).cos();
                    Pos::new(field.x + field.w * s / 2.0, field.y + field.h * deep * down)
                })
                .collect()
        };
        ui.p.clipped(inner.inset(1.0), |p| {
            if apart > 0.01 {
                p.polyline(&wave(0.5 * apart), 1.4, look::VOLT.alpha(if on { 0.6 } else { 0.2 }));
            }
            let color = if !on { t.text_faint } else if it.hovered || it.held { t.accent.mix(Color::WHITE, 0.3) } else { t.accent };
            look::glow_line(p, &wave(0.0), 1.8, color);
        });
        let words = Rect::new(inner.x + 7.0, inner.bottom() - 17.0, inner.w - 14.0, 13.0);
        ui.p.text_in(words, &self.text(rate), Text::new(10.5, t.text));
        ui.p.text_in(words, &self.text(depth), Text::new(10.5, t.text).align(Align::Right));
        self.hover(ui, inner, "Drag sideways for the speed, down for the depth.");
        if it.held {
            self.hint = format!("Tremolo {}  \u{b7}  depth {}", self.text(rate), self.text(depth));
        }
    }

    /// The three instruments.
    pub(super) fn tabs(&mut self, ui: &mut Ui, area: Rect) {
        let t = ui.theme;
        let now = self.get(super::MODEL) as usize;
        let hints = [
            "Steel tines in front of magnets: bell, bark and a long warm ring.",
            "Steel reeds in a charged plate: hollow, sweet, and biting when hit.",
            "Rubber tips press strings onto anvils: dry, percussive, wiry.",
        ];
        for (i, name) in choices(super::MODEL).iter().enumerate() {
            let rect = area.column(i, 3, 6.0);
            let it = ui.interact(Ui::id_n(Ui::id("model"), i), rect);
            let on = i == now;
            let color = if on { t.accent } else if it.hovered { t.control_hover } else { t.panel };
            ui.p.rrect(rect, t.radius, color);
            ui.p.text_in(rect, name, Text { bold: on, ..Text::new(13.0, if on { INK } else { t.text_dim }) }.align(Align::Center));
            if it.hovered {
                ui.set_cursor(MouseCursor::Hand);
            }
            if it.clicked && !on {
                self.core.param_set(super::MODEL, i as f64);
            }
            self.hover(ui, rect, hints[i]);
        }
    }
}
