//! Controls with a face of their own: the big knob of the dub desk, the throw, a switch the size
//! of a knob, the compressor's needle.

use super::knobs::{param_id, Dial};
use super::widgets::{self, ink_on};
use super::Editor;
use plugin_kit::Edit;
use std::f32::consts::PI;
use string_engine::params::{dub, echo, DUB, ECHO};
use ui_kit::{Align, Color, MouseCursor, Pos, Rect, Shade, Text, Ui};

const THROW: usize = ECHO.at(echo::THROW);
/// What stands around the big knob.
const STEPS: [&str; 11] = ["Off", "70", "100", "150", "250", "500", "1k", "2k", "3k", "5k", "7.5k"];

impl Editor {
    /// The stepped high-pass filter: as big as it deserves.
    pub(super) fn big_knob(&mut self, ui: &mut Ui, area: Rect) {
        let index = DUB.at(dub::HIGHPASS);
        let (t, knob) = (ui.theme, &self.look.knob);
        let it = ui.interact(param_id(index), area);
        self.turn_knob(ui, index, it);
        let c = Pos::new(area.center().x, area.y + 66.0);
        let r = 34.0;
        let angle = |i: usize| (0.75 + 1.5 * i as f32 / 10.0) * PI;
        let now = self.core.params.get(index) as usize;
        for (i, name) in STEPS.iter().enumerate() {
            let a = angle(i);
            let at = |d: f32| Pos::new(c.x + a.cos() * d, c.y + a.sin() * d);
            let on = i == now;
            let past = i > 0 && i <= now;
            ui.p.line(at(r + 4.0), at(r + 8.0), if on { 2.4 } else { 1.4 }, if past || on { t.accent } else { t.text_faint });
            let place = at(r + 18.0);
            // Where a label is, a click goes straight there.
            let spot = Rect::new(place.x - 11.0, place.y - 7.0, 22.0, 14.0);
            let over = it.hovered && spot.contains(ui.input.mouse);
            let color = if on { t.accent } else if over { t.text } else { t.text_dim };
            ui.p.text(place, name, Text { bold: on, ..Text::new(9.5, color) }.align(Align::Center));
            if it.pressed && spot.contains(ui.input.mouse) {
                self.core.param_edit(index, Edit::Value(i as f64));
                self.turn = None;
                self.let_go();
            }
        }
        let active = it.hovered || it.held;
        ui.p.shadow(Rect::new(c.x - r, c.y - r, 2.0 * r, 2.0 * r), r, 6.0, Color::BLACK.alpha(0.35));
        ui.p.circle(c, r, knob.rim);
        // Fluted, like the knobs of old desks.
        for i in 0..20 {
            let a = angle(now) + i as f32 * PI / 10.0;
            ui.p.circle(Pos::new(c.x + a.cos() * (r - 2.0), c.y + a.sin() * (r - 2.0)), 3.0, knob.face.1);
        }
        ui.p.circle_shaded(c, r - 4.0, Shade::Along(Pos::new(c.x, c.y - r), Pos::new(c.x, c.y + r), knob.face.0, knob.face.1));
        ui.p.circle_shaded(c, r - 11.0, Shade::Along(Pos::new(c.x, c.y - r), Pos::new(c.x, c.y + r), knob.face.1, knob.face.0));
        let a = angle(now);
        let at = |d: f32| Pos::new(c.x + a.cos() * d, c.y + a.sin() * d);
        ui.p.line(at(8.0), at(r - 3.0), 3.4, if active { self.look.bright } else { knob.mark });
        let label = Rect::new(area.x, area.bottom() - 15.0, area.w, 13.0);
        let text = if now == 0 { "Big Knob".to_owned() } else { format!("High pass {}", self.value_text(index)) };
        ui.p.text_in(label, &text, Text::new(11.0, if now == 0 { t.text_dim } else { t.text }).align(Align::Center));
        self.hint_param(ui, area, index);
    }

    /// Everything into the echo while the button is held; a right click leaves it on.
    pub(super) fn throw(&mut self, ui: &mut Ui, rect: Rect, live: bool) {
        let t = ui.theme;
        let button = rect.inset_xy(6.0, 5.0);
        let it = ui.interact(param_id(THROW), button);
        let on = self.is_on(THROW);
        if it.right_pressed {
            self.core.param_set(THROW, if on { 0.0 } else { 1.0 });
        } else if it.pressed {
            if on {
                self.core.param_set(THROW, 0.0);
            } else {
                self.grab(THROW);
                self.core.param_edit(THROW, Edit::Value(1.0));
                self.throwing = true;
            }
        }
        if it.released {
            self.release_throw();
        }
        let on = self.is_on(THROW);
        if it.hovered {
            ui.set_cursor(MouseCursor::Hand);
        }
        let color = if live || on { t.danger } else { t.danger.mix(t.panel, 0.6) };
        if on {
            ui.p.shadow(button, 7.0, 9.0, color.alpha(0.6));
        }
        let (top, bottom) = match (on, it.hovered) {
            (true, _) => (color.mix(Color::WHITE, 0.35), color),
            (_, true) => (color.mix(t.panel, 0.25), color.mix(t.panel, 0.4)),
            _ => (color.mix(t.panel, 0.45), color.mix(t.panel, 0.6)),
        };
        ui.p.rrect_gradient(button, 7.0, top, bottom);
        ui.p.rrect_stroke(button, 7.0, 1.2, color);
        let c = button.center();
        ui.p.text(Pos::new(c.x, c.y - 5.0), "THROW", Text::new(14.0, ink_on(bottom)).bold().align(Align::Center));
        ui.p.text(
            Pos::new(c.x, c.y + 10.0), if on { "into the echo" } else { "hold" },
            Text::new(9.5, ink_on(bottom).alpha(0.8)).align(Align::Center),
        );
        self.hover(
            ui, rect,
            "Throw  \u{b7}  While you hold it everything goes into the echo: catch the last hit of a bar. Right click: stays on.",
        );
    }

    /// Lets go of the throw, if the mouse held it.
    pub(super) fn release_throw(&mut self) {
        if std::mem::take(&mut self.throwing) {
            self.core.param_edit(THROW, Edit::Value(0.0));
            self.let_go();
        }
    }

    /// A switch in the place of a knob.
    pub(super) fn toggle_cell(&mut self, ui: &mut Ui, index: usize, cell: Rect, label: &str, live: bool) {
        let on = self.is_on(index);
        let it = ui.interact(param_id(index), cell);
        if it.clicked {
            self.core.param_set(index, if on { 0.0 } else { 1.0 });
        }
        if it.hovered {
            ui.set_cursor(MouseCursor::Hand);
        }
        let t = ui.theme;
        let dial = Dial::in_cell(cell);
        let track = Rect::new(dial.center.x - 15.0, dial.center.y - 8.5, 30.0, 17.0);
        ui.p.rrect(track, 8.5, if on && live { t.accent } else if it.hovered { t.control_hover } else { t.control });
        let x = if on { track.right() - 8.5 } else { track.x + 8.5 };
        ui.p.circle(Pos::new(x, track.center().y), 6.0, if on && live { ink_on(t.accent) } else { t.text_dim });
        let color = if on && live { t.text } else if live { t.text_dim } else { t.text_faint };
        widgets::text_in(
            &mut ui.p, dial.label, label, Text::new(if cell.w >= 54.0 { 11.0 } else { 10.5 }, color).align(Align::Center),
        );
        self.hint_param(ui, cell, index);
    }

    /// The needle of the compressor: 12 dB from one end to the other.
    pub(super) fn squeeze(&mut self, ui: &mut Ui, cell: Rect, live: bool) {
        let t = ui.theme;
        let dial = Dial::in_cell(cell);
        let c = Pos::new(dial.center.x, dial.center.y + 10.0);
        let taken = if self.playing && live && self.tel.squeeze.is_finite() { (-self.tel.squeeze).clamp(0.0, 12.0) } else { 0.0 };
        let angle = |db: f32| -PI * (0.2 + 0.6 * db / 12.0);
        let r = 22.0;
        ui.p.arc(c, r, angle(0.0), angle(12.0), 2.0, self.look.knob.track);
        for db in [0.0, 3.0, 6.0, 12.0] {
            let a = angle(db);
            ui.p.line(
                Pos::new(c.x + a.cos() * (r - 3.0), c.y + a.sin() * (r - 3.0)), Pos::new(c.x + a.cos() * r, c.y + a.sin() * r),
                1.2, t.text_faint,
            );
        }
        // Steps of a tenth, so that a resting needle rests.
        let a = angle((taken * 10.0).round() / 10.0);
        ui.p.line(
            c, Pos::new(c.x + a.cos() * (r - 2.0), c.y + a.sin() * (r - 2.0)), 1.6, if live { t.accent } else { t.text_faint },
        );
        ui.p.circle(c, 2.6, if live { t.text_dim } else { t.text_faint });
        widgets::text_in(
            &mut ui.p, dial.label, "Reduction",
            Text::new(10.5, if live { t.text_dim } else { t.text_faint }).align(Align::Center),
        );
        self.hover(ui, cell, "How much the compressor takes away right now, up to 12 dB.");
    }
}
