//! The controls for parameters: a knob, a list, a switch, a button.

use super::widgets::{self, ink_on};
use super::Editor;
use crate::looks::Cap;
use dsp_kit::spec::Shape;
use plugin_kit::Edit;
use std::f32::consts::PI;
use string_engine::params::{self, Param};
use ui_kit::{Align, Color, Interaction, Key, MouseCursor, Pos, Rect, Shade, Text, Ui};

/// Height of the label under a dial.
const LABEL_H: f32 = 13.0;
/// Where the dial starts and how far it goes round.
const FROM: f32 = 0.75 * PI;
const SWEEP: f32 = 1.5 * PI;

/// A knob in the hand.
pub(super) struct Turn {
    pub index: usize,
    /// Where it would be if it did not stop at steps.
    at: f64,
}

/// A value being typed over a knob's label.
pub(super) struct Typing {
    pub index: usize,
    pub text: String,
    /// Drawn in this frame; if not, the knob is gone and the typing ends.
    pub seen: bool,
}

/// Where the parts of a knob are in its cell.
pub(super) struct Dial {
    pub center: Pos,
    pub radius: f32,
    pub label: Rect,
}

impl Dial {
    pub fn in_cell(cell: Rect) -> Self {
        let room = (cell.h - LABEL_H).max(10.0);
        let radius = (room.min(cell.w) * 0.5 - 3.0).clamp(4.0, 30.0);
        let center = Pos::new(cell.x + cell.w * 0.5, cell.y + room * 0.5 + 1.0);
        Self { center, radius, label: Rect::new(cell.x, cell.bottom() - LABEL_H, cell.w, LABEL_H) }
    }
}

fn angle(position: f32) -> f32 {
    FROM + SWEEP * position.clamp(0.0, 1.0)
}

/// The next position of a control with `steps` steps (0: smooth) after a notch of the wheel.
pub(super) fn notch(position: f64, wheel: f32, steps: u32, fine: bool) -> f64 {
    let by = if steps > 0 {
        f64::from(wheel.signum()) / f64::from(steps)
    } else {
        f64::from(wheel) * if fine { 0.002 } else { 0.02 }
    };
    (position + by).clamp(0.0, 1.0)
}

/// Steps of a parameter's control, 0 if it moves smoothly.
fn steps(p: &Param) -> u32 {
    if p.spec.is_stepped() { (p.spec.max - p.spec.min) as u32 } else { 0 }
}

/// Whether it is a time in milliseconds.
fn is_time(p: &Param) -> bool {
    matches!(p.spec.shape, Shape::Linear { unit: "ms", .. } | Shape::Log { unit: "ms", .. })
}

/// The value `plain` in words, if it is a time better read in seconds.
fn in_seconds(p: &Param, plain: f64) -> Option<String> {
    let seconds = plain / 1000.0;
    match is_time(p) {
        true if seconds >= 0.9995 => Some(format!("{seconds:.2} s")),
        _ => None,
    }
}

/// `text` as typed for a parameter, with seconds turned into milliseconds.
fn typed(p: &Param, text: &str) -> String {
    let lower = text.trim().to_ascii_lowercase();
    let seconds = lower.strip_suffix("sec").or_else(|| lower.strip_suffix('s')).filter(|n| is_time(p) && !n.ends_with('m'));
    match seconds.and_then(|n| n.trim().parse::<f64>().ok()) {
        Some(seconds) => format!("{}", seconds * 1000.0),
        None => text.to_owned(),
    }
}

pub(super) fn param_id(index: usize) -> u64 {
    Ui::id_n(Ui::id("parameter"), index)
}

impl Editor {
    pub(super) fn param(&self, index: usize) -> &'static Param {
        &params::table(self.kind)[index]
    }

    /// A parameter's value in words.
    pub(super) fn value_text(&self, index: usize) -> String {
        let plain = self.core.params.get(index);
        in_seconds(self.param(index), plain).unwrap_or_else(|| self.core.params.def(index).text(plain))
    }

    pub(super) fn is_on(&self, index: usize) -> bool {
        self.core.params.get(index) >= 0.5
    }

    /// Where the control of parameter `index` is, 0..=1.
    pub(super) fn position(&self, index: usize) -> f32 {
        self.core.params.normalized(index) as f32
    }

    /// Explains parameter `index` in the hint line while the pointer is over `rect`.
    pub(super) fn hint_param(&mut self, ui: &Ui, rect: Rect, index: usize) {
        if self.turn.is_none() && self.hovering(ui, rect) {
            let p = self.param(index);
            self.hint = if let Some(unit) = p.name.strip_suffix(" On") {
                // The switch of a pedal: "Wah On  On" would be a riddle.
                format!(
                    "{unit} is {}  \u{b7}  Click to turn it {}", if self.is_on(index) { "on" } else { "off" },
                    if self.is_on(index) { "off" } else { "on" },
                )
            } else {
                format!("{}  {}  \u{b7}  {}", p.name, self.value_text(index), p.spec.hint)
            };
        }
    }

    /// The knob of parameter `index` in `cell`, with `label` under it. Dimmed when not `live`: it
    /// can be turned, but nothing will be heard of it now.
    pub(super) fn knob(&mut self, ui: &mut Ui, index: usize, cell: Rect, label: &str, live: bool) {
        let p = self.param(index);
        let (t, look) = (ui.theme, self.look);
        let dial = Dial::in_cell(cell);
        let typing = self.typing.as_ref().is_some_and(|typing| typing.index == index);
        let it = if typing { Interaction::default() } else { ui.interact(param_id(index), cell) };
        self.turn_knob(ui, index, it);

        let position = self.position(index);
        let active = it.hovered || it.held;
        let (c, r) = (dial.center, dial.radius);
        let dim = |color: Color| if live || active { color } else { color.mix(t.panel, 0.62) };
        let arc = (r * 0.13).clamp(2.4, 3.4);
        ui.p.arc(c, r, FROM, FROM + SWEEP, arc, look.knob.track);
        let zero = if p.spec.min < 0.0 && p.spec.max > 0.0 { p.spec.to_normalized(0.0) } else { 0.0 };
        ui.p.arc(c, r, angle(zero), angle(position), arc, dim(if active { look.bright } else { t.accent }));
        let written = matches!(p.spec.shape, Shape::Steps | Shape::Choice(_));
        self.cap(ui, c, r - arc - 1.8, angle(position), !written, &dim);
        if written {
            // Whole numbers and note lengths are read, not guessed from an angle.
            let text = self.value_text(index);
            let size = if text.len() > 4 { 8.5 } else if text.len() > 2 { 10.0 } else { 12.5 };
            ui.p.text(c, &text, Text::new(size, dim(ink_on(look.knob.face.1))).bold().align(Align::Center));
        }

        if typing {
            self.type_over(ui, index, dial.label);
            return;
        }
        let size = if cell.w >= 54.0 { 11.0 } else { 10.5 };
        if active && !written {
            let text = self.value_text(index);
            ui.p.text_in(dial.label, &text, Text::new(size, t.text).align(Align::Center));
        } else {
            let color = if live { t.text_dim } else { t.text_faint };
            widgets::text_in(&mut ui.p, dial.label, label, Text::new(size, color).align(Align::Center));
        }
        if self.turn.as_ref().is_none_or(|turn| turn.index != index) {
            self.hint_param(ui, cell, index);
        }
    }

    /// The cap of a knob, pointing at angle `a`.
    fn cap(&self, ui: &mut Ui, c: Pos, r: f32, a: f32, points: bool, dim: &dyn Fn(Color) -> Color) {
        let knob = &self.look.knob;
        let at = |d: f32, by: f32| Pos::new(c.x + (a + by).cos() * d, c.y + (a + by).sin() * d);
        let face = Shade::Along(Pos::new(c.x, c.y - r), Pos::new(c.x, c.y + r), dim(knob.face.0), dim(knob.face.1));
        ui.p.circle(Pos::new(c.x, c.y + 0.8), r + 0.9, dim(knob.rim).alpha(0.8));
        ui.p.circle_shaded(c, r, face);
        if !points {
            return;
        }
        match knob.cap {
            Cap::Line => ui.p.line(at(r * 0.4, 0.0), at(r * 0.86, 0.0), 2.2, dim(knob.mark)),
            Cap::Dot => {
                ui.p.circle(c, r * 0.62, dim(knob.face.0.mix(Color::WHITE, 0.25)).alpha(0.5));
                ui.p.circle(at(r * 0.68, 0.0), (r * 0.16).max(1.7), dim(knob.mark));
            }
            Cap::Pointer => {
                // A bar across the cap, pointed at its front end.
                let shape = [
                    at(r * 0.98, 0.0), at(r * 0.8, 0.26), at(r * 0.86, PI - 0.3), at(r * 0.86, PI + 0.3), at(r * 0.8, -0.26),
                ];
                ui.p.polygon(&shape, dim(knob.face.0.mix(Color::WHITE, 0.12)));
                ui.p.line(at(r * 0.3, 0.0), at(r * 0.88, 0.0), 1.8, dim(knob.mark));
            }
        }
    }

    /// What the pointer does to a knob, or to a drawing that is turned like one.
    pub(super) fn turn_knob(&mut self, ui: &mut Ui, index: usize, it: Interaction) {
        let p = self.param(index);
        let input = ui.input;
        let def = self.core.params.def(index);
        let position = self.core.params.normalized(index);
        if it.right_pressed && !p.spec.is_stepped() {
            self.typing = Some(Typing { index, text: String::new(), seen: true });
            ui.set_focus(Ui::id("typed-value"));
        }
        if it.pressed {
            self.grab(index);
            self.turn = Some(Turn { index, at: position });
        }
        if self.turn.as_ref().is_some_and(|turn| turn.index == index) {
            self.drag_knob(ui, index, it);
        } else if it.hovered && input.wheel.y != 0.0 {
            let to = notch(position, input.wheel.y, steps(p), input.shift);
            self.core.param_set(index, def.from_normalized(to));
        }
        if it.hovered || it.held {
            ui.set_cursor(MouseCursor::NsResize);
        }
    }

    fn drag_knob(&mut self, ui: &Ui, index: usize, it: Interaction) {
        let def = self.core.params.def(index);
        let Some(turn) = &mut self.turn else { return };
        let per_px = if ui.input.shift { 1.0 / 2000.0 } else { 1.0 / 200.0 };
        let to = if it.pressed && it.double {
            def.to_normalized(def.default)
        } else {
            (turn.at - f64::from(it.delta.y) * per_px).clamp(0.0, 1.0)
        };
        if to != turn.at {
            turn.at = to;
            let value = def.from_normalized(to);
            if value != self.core.params.get(index) {
                self.core.param_edit(index, Edit::Value(value));
            }
        }
        self.hint = format!(
            "{}  {}  \u{b7}  Shift: fine  \u{b7}  Double click: back to where it was  \u{b7}  Right click: type a value",
            self.param(index).name, self.value_text(index),
        );
        if it.released {
            self.turn = None;
            self.let_go();
        }
    }

    /// The field over a knob's label where its value is typed.
    fn type_over(&mut self, ui: &mut Ui, index: usize, label: Rect) {
        let Some(mut typing) = self.typing.take() else { return };
        typing.seen = true;
        let w = label.w.max(58.0);
        let field = Rect::new(label.x + 0.5 * (label.w - w), label.y - 5.0, w, 20.0);
        let done = ui.text_field(Ui::id("typed-value"), field, &mut typing.text, 16);
        let p = self.param(index);
        self.hint = format!("Type a value for {} (now {}) and press Enter", p.name, self.value_text(index));
        if !done {
            self.typing = Some(typing);
        } else if !ui.input.key(Key::Escape) && !typing.text.trim().is_empty() {
            match self.core.params.def(index).parse(&typed(p, &typing.text)) {
                Some(value) => self.core.param_set(index, value),
                None => self.notify(format!("\"{}\" is no value for {}", typing.text.trim(), p.name), true),
            }
        }
    }

    /// A list for parameter `index`: click for the menu, wheel for the next. `what` says what it
    /// is a list of.
    pub(super) fn choice(&mut self, ui: &mut Ui, index: usize, rect: Rect, what: &str, live: bool) {
        let p = self.param(index);
        let Shape::Choice(labels) = p.spec.shape else { return };
        let current = self.core.params.get(index) as usize;
        let id = param_id(index);
        if widgets::select_box(ui, id, rect, what, labels.get(current).copied().unwrap_or(""), live) {
            ui.open_menu(id, rect, labels.iter().map(|s| (*s).to_owned()).collect(), Some(current));
        }
        if let Some(i) = ui.menu_result(id) {
            self.core.param_set(index, i as f64);
        }
        if ui.hovers(rect) && ui.input.wheel.y != 0.0 {
            // Down the list with the wheel down, as in a list on screen.
            let to = current as f64 - f64::from(ui.input.wheel.y.signum());
            self.core.param_set(index, to.clamp(0.0, (labels.len() - 1) as f64));
        }
        self.hint_param(ui, rect, index);
    }

    /// The switch that turns a whole unit on.
    pub(super) fn power(&mut self, ui: &mut Ui, index: usize, rect: Rect) -> bool {
        let on = self.is_on(index);
        let it = ui.interact(param_id(index), rect);
        if it.clicked {
            self.core.param_set(index, if on { 0.0 } else { 1.0 });
        }
        if it.hovered {
            ui.set_cursor(MouseCursor::Hand);
        }
        let t = ui.theme;
        let color = if on { t.accent } else if it.hovered { t.text } else { t.text_faint };
        widgets::power_icon(&mut ui.p, rect.center(), on.then(|| t.accent.alpha(0.18)), color);
        self.hint_param(ui, rect, index);
        on
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use string_engine::params::{echo, wah, ECHO, WAH};
    use string_engine::Kind;

    #[test]
    fn long_times_are_shown_and_typed_in_seconds() {
        let ms = &params::table(Kind::Roots)[ECHO.at(echo::MS)];
        let shown = [400.0, 999.0, 999.9, 1000.0, 1250.0].map(|v| in_seconds(ms, v).unwrap_or_default());
        assert_eq!(shown, ["", "", "1.00 s", "1.00 s", "1.25 s"]);
        let read = |text: &str| ms.spec.parse(&typed(ms, text));
        assert_eq!(["1.5 s", "2s", "250 ms", "250", "2 sec"].map(read), [1500.0, 2000.0, 250.0, 250.0, 2000.0].map(Some));
        let toe = &params::table(Kind::Wacka)[WAH.at(wah::TOE)];
        assert_eq!((in_seconds(toe, 5000.0), typed(toe, "5 s")), (None, "5 s".to_owned()));
    }

    #[test]
    fn a_notch_of_the_wheel_is_one_step_or_a_fiftieth() {
        assert!((notch(0.5, 1.0, 0, false) - 0.52).abs() < 1e-9);
        assert!((notch(0.5, -1.0, 0, true) - 0.498).abs() < 1e-9);
        assert!((notch(0.5, 0.3, 8, false) - 0.625).abs() < 1e-9, "a touchpad's small notch too");
        assert_eq!(notch(1.0, 1.0, 8, false), 1.0);
    }

    #[test]
    fn a_dial_stays_in_its_cell() {
        for (w, h) in [(40.0, 52.0), (48.0, 54.0), (70.0, 90.0), (10.0, 10.0)] {
            let cell = Rect::new(100.0, 100.0, w, h);
            let dial = Dial::in_cell(cell);
            if w >= 40.0 {
                assert!(
                    dial.center.y - dial.radius - 1.7 >= cell.y && dial.center.x + dial.radius + 1.7 <= cell.right(), "{w} x {h}",
                );
                assert!(dial.center.y + dial.radius <= dial.label.y + 1.0, "{w} x {h}");
            }
            assert!(dial.radius > 0.0);
        }
    }
}
