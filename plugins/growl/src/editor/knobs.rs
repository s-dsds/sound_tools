//! The controls for parameters: a knob that shows what moves it, a list, a switch.
//!
//! A knob's own value is the pale arc. Around it runs a coloured arc for every connection, as far
//! as that connection reaches, and while a note sounds a dot shows where the parameter really is.
//! The coloured dot beside the knob is a handle on the amount of one connection.

use super::links;
use super::look::{self, VALUE};
use super::Editor;
use bass_engine::params::{self, Param};
use dsp_kit::spec::Shape;
use plugin_kit::Edit;
use std::f32::consts::PI;
use ui_kit::{Align, Color, MouseCursor, Pos, Rect, Text, Ui};

/// Height of the label under a dial.
const LABEL_H: f32 = 13.0;
/// Where the dial starts and how far it goes round.
const FROM: f32 = 0.75 * PI;
const SWEEP: f32 = 1.5 * PI;
/// Connections drawn around one knob.
const RINGS: usize = 3;

/// A knob in the hand.
pub(super) struct Turn {
    index: usize,
    grip: Grip,
    /// Where it would be if it did not stop at steps.
    at: f64,
}

#[derive(Clone, Copy, PartialEq)]
enum Grip {
    Value,
    /// The amount of the connection in this slot.
    Amount(usize),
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
        // Room around it for the rings.
        let radius = (room.min(cell.w) * 0.5 - 5.5).clamp(4.0, 24.0);
        let center = Pos::new(cell.x + cell.w * 0.5, cell.y + room * 0.5 + 1.0);
        Self { center, radius, label: Rect::new(cell.x, cell.bottom() - LABEL_H, cell.w, LABEL_H) }
    }

    /// The handle for the amount of a connection.
    pub fn handle(&self) -> Pos {
        let d = (self.radius + 7.0) * std::f32::consts::FRAC_1_SQRT_2;
        Pos::new(self.center.x + d, self.center.y - d)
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

/// Whether parameter `index` is a time in milliseconds.
fn is_time(index: usize) -> bool {
    matches!(params::table()[index].spec.shape, Shape::Linear { unit: "ms", .. } | Shape::Log { unit: "ms", .. })
}

/// The value `plain` of parameter `index` in words, if it is a time better read in seconds.
fn in_seconds(index: usize, plain: f64) -> Option<String> {
    let seconds = plain / 1000.0;
    match is_time(index) {
        true if seconds >= 9.995 => Some(format!("{seconds:.1} s")),
        true if seconds >= 0.9995 => Some(format!("{seconds:.2} s")),
        _ => None,
    }
}

/// `text` as typed for parameter `index`, with seconds turned into milliseconds.
fn typed(index: usize, text: &str) -> String {
    let lower = text.trim().to_ascii_lowercase();
    let seconds = lower.strip_suffix("sec").or_else(|| lower.strip_suffix('s')).filter(|n| is_time(index) && !n.ends_with('m'));
    match seconds.and_then(|n| n.trim().parse::<f64>().ok()) {
        Some(seconds) => format!("{}", seconds * 1000.0),
        None => text.to_owned(),
    }
}

pub(super) fn param_id(index: usize) -> u64 {
    Ui::id_n(Ui::id("parameter"), index)
}

impl Editor {
    /// A parameter's value in words.
    pub(super) fn value_text(&self, index: usize) -> String {
        self.in_words(index, self.core.params.get(index))
    }

    /// The value `plain` of parameter `index` in words.
    pub(super) fn in_words(&self, index: usize, plain: f64) -> String {
        in_seconds(index, plain).unwrap_or_else(|| self.core.params.def(index).text(plain))
    }

    /// Where parameter `index` is now: moved by its connections while something plays.
    pub(super) fn live(&self, index: usize) -> f32 {
        if self.playing && !self.links[index].is_empty() {
            self.tel.modulated[index].clamp(0.0, 1.0)
        } else {
            self.core.params.normalized(index) as f32
        }
    }

    pub(super) fn is_on(&self, index: usize) -> bool {
        self.core.params.get(index) >= 0.5
    }

    /// Explains parameter `index` in the hint line while the pointer is over `rect`.
    pub(super) fn hint_param(&mut self, ui: &Ui, rect: Rect, index: usize) {
        if self.turn.is_none() && self.hovering(ui, rect) {
            let p = &params::table()[index];
            let more = if p.modulatable() { "  \u{b7}  Shift: fine, double click: reset, right click: modulate" } else { "" };
            self.hint = format!("{}  {}  \u{b7}  {}{more}", p.name, self.value_text(index), p.spec.hint);
        }
    }

    /// The knob of parameter `index` in `cell`, with `label` under it.
    pub(super) fn knob(&mut self, ui: &mut Ui, index: usize, cell: Rect, label: &str) {
        let p = &params::table()[index];
        let t = ui.theme;
        let dial = Dial::in_cell(cell);
        let slots = self.links[index].clone();
        let hand = links::at_hand(&self.doc.slots, &slots, self.touched, self.tab.source());
        let typing = self.typing.as_ref().is_some_and(|typing| typing.index == index);
        let it = if typing { ui_kit::Interaction::default() } else { ui.interact(param_id(index), cell) };
        self.turn_knob(ui, index, Some(&dial), hand, it);

        let position = self.core.params.normalized(index) as f32;
        let turning = self.turn.as_ref().filter(|turn| turn.index == index).map(|turn| turn.grip);
        let active = it.hovered || it.held;
        let (c, r) = (dial.center, dial.radius);
        ui.p.arc(c, r, FROM, FROM + SWEEP, 2.6, t.control);
        let zero = if p.spec.min < 0.0 && p.spec.max > 0.0 { p.spec.to_normalized(0.0) } else { 0.0 };
        ui.p.arc(c, r, angle(zero), angle(position), 2.6, if active { Color::WHITE } else { VALUE });
        ui.p.circle(c, r - 3.6, if active { t.control_hover } else { t.control });

        // What moves it.
        for (ring, &slot) in slots.iter().take(RINGS).enumerate() {
            let Some(s) = self.doc.slots.get(slot) else { continue };
            let (lo, hi) = links::reach(s, position);
            let color = if s.off { t.text_faint.alpha(0.5) } else { look::source_color(s.source) };
            ui.p.arc(c, r + 3.4 + 2.4 * ring as f32, angle(lo), angle(hi), 1.8, color);
        }
        let written = matches!(p.spec.shape, Shape::Steps | Shape::Choice(_));
        if written {
            // Whole numbers and note lengths are read, not guessed from an angle.
            let text = self.value_text(index);
            let size = if text.len() > 4 { 8.0 } else if text.len() > 2 { 9.5 } else { 12.0 };
            ui.p.text(c, &text, Text::new(size, t.text).bold().align(Align::Center));
        } else {
            let a = angle(position);
            let at = |d: f32| Pos::new(c.x + a.cos() * d, c.y + a.sin() * d);
            ui.p.line(at(r - 10.0), at(r - 5.4), 2.0, if active { t.text } else { t.text_dim });
        }
        if let Some(slot) = hand.and_then(|i| self.doc.slots.get(i)) {
            let color = look::source_color(slot.source);
            if self.playing {
                let a = angle(self.tel.modulated[index]);
                let at = Pos::new(c.x + a.cos() * r, c.y + a.sin() * r);
                ui.p.circle(at, 4.6, t.panel);
                ui.p.circle(at, 3.2, color.mix(Color::WHITE, 0.35));
            }
            let big = active || matches!(turning, Some(Grip::Amount(_)));
            ui.p.circle(dial.handle(), if big { 4.2 } else { 2.6 }, color);
        }
        self.catch(ui, index, cell, &dial);

        if typing {
            self.type_over(ui, index, dial.label);
            return;
        }
        let shown = match (turning, hand.and_then(|i| self.doc.slots.get(i))) {
            (Some(Grip::Amount(_)), Some(slot)) => Some((links::amount_text(slot.amount), look::source_color(slot.source))),
            _ if active && !written && !self.wiring() => Some((self.value_text(index), t.text)),
            _ => None,
        };
        let style = Text::new(10.5, t.text_dim).align(Align::Center);
        match shown {
            Some((text, color)) => ui.p.text_in(dial.label, &text, Text { color, ..style }),
            None => look::text_in(&mut ui.p, dial.label, label, style),
        }
        if turning.is_none() {
            self.hint_param(ui, cell, index);
        }
        if let (Some(i), true) = (hand, active && turning.is_none() && ui.input.mouse.distance(dial.handle()) < 8.0) {
            if let Some(slot) = self.doc.slots.get(i) {
                let amount = links::amount_text(slot.amount);
                self.hint = format!("{} moves {} by {amount}  \u{b7}  Drag for more or less, Shift: fine, right click for the rest", links::source_name(&self.doc, slot.source), p.name);
            }
        }
    }

    /// What the pointer does to a knob, or (without a dial) to a drawing that is turned like one.
    pub(super) fn turn_knob(&mut self, ui: &mut Ui, index: usize, dial: Option<&Dial>, hand: Option<usize>, it: ui_kit::Interaction) {
        let p = &params::table()[index];
        let input = ui.input;
        let def = self.core.params.def(index);
        let position = self.core.params.normalized(index);
        if it.right_pressed {
            let at = input.mouse;
            let anchor = dial.map_or(Rect::new(at.x, at.y, 1.0, 1.0), |d| Rect::new(d.label.x, d.center.y - d.radius, d.label.w, 2.0 * d.radius));
            self.open_knob_menu(ui, index, anchor);
        }
        if it.pressed {
            let on_handle = input.alt || dial.is_some_and(|d| input.mouse.distance(d.handle()) < 8.0);
            let grip = hand.filter(|_| on_handle).map_or(Grip::Value, Grip::Amount);
            let at = match grip {
                Grip::Value => {
                    self.grab(index);
                    position
                }
                Grip::Amount(slot) => {
                    self.begin_gesture();
                    self.touched = Some(slot);
                    self.doc.slots.get(slot).map_or(0.0, |s| f64::from(s.amount))
                }
            };
            self.turn = Some(Turn { index, grip, at });
        }
        if self.turn.as_ref().is_some_and(|turn| turn.index == index) {
            self.drag_knob(ui, p, index, it);
        } else if it.hovered && input.wheel.y != 0.0 {
            let to = notch(position, input.wheel.y, steps(p), input.shift);
            self.core.param_set(index, def.from_normalized(to));
        }
        if it.hovered || it.held {
            ui.set_cursor(MouseCursor::NsResize);
        }
    }

    fn drag_knob(&mut self, ui: &Ui, p: &Param, index: usize, it: ui_kit::Interaction) {
        let input = ui.input;
        let def = self.core.params.def(index);
        let Some(turn) = &mut self.turn else { return };
        let per_px = if input.shift { 1.0 / 2000.0 } else { 1.0 / 200.0 };
        let by = -f64::from(it.delta.y) * per_px;
        match turn.grip {
            Grip::Value => {
                let to = if it.pressed && it.double { def.to_normalized(def.default) } else { (turn.at + by).clamp(0.0, 1.0) };
                if to != turn.at {
                    turn.at = to;
                    let value = def.from_normalized(to);
                    if value != self.core.params.get(index) {
                        self.core.param_edit(index, Edit::Value(value));
                    }
                }
                self.hint = format!("{}  {}", p.name, self.value_text(index));
            }
            Grip::Amount(slot) => {
                let to = if it.pressed && it.double { f64::from(links::FIRST_AMOUNT) } else { (turn.at + by).clamp(-1.0, 1.0) };
                if to != turn.at {
                    turn.at = to;
                    self.change(|patch| {
                        if let Some(s) = patch.slots.get_mut(slot) {
                            s.amount = to as f32;
                        }
                    });
                }
                if let Some(s) = self.doc.slots.get(slot) {
                    self.hint = format!("{} \u{2192} {}  {}", links::source_name(&self.doc, s.source), p.name, links::amount_text(s.amount));
                }
            }
        }
        if it.released {
            if let Some(Turn { grip: Grip::Value, .. }) = self.turn.take() {
                self.let_go();
            } else {
                self.end_gesture();
            }
        }
    }

    /// The field over a knob's label where its value is typed.
    fn type_over(&mut self, ui: &mut Ui, index: usize, label: Rect) {
        let Some(mut typing) = self.typing.take() else { return };
        typing.seen = true;
        let w = label.w.max(58.0);
        let field = Rect::new(label.x + 0.5 * (label.w - w), label.y - 5.0, w, 20.0);
        let done = ui.text_field(Ui::id("typed-value"), field, &mut typing.text, 16);
        let p = &params::table()[index];
        self.hint = format!("Type a value for {} and press Enter", p.name);
        if !done {
            self.typing = Some(typing);
        } else if !ui.input.key(ui_kit::Key::Escape) && !typing.text.trim().is_empty() {
            match self.core.params.def(index).parse(&typed(index, &typing.text)) {
                Some(value) => self.core.param_set(index, value),
                None => self.notify(format!("\"{}\" is no value for {}", typing.text.trim(), p.name), true),
            }
        }
    }

    /// A list for parameter `index`: click for the menu, wheel for the next.
    pub(super) fn choice(&mut self, ui: &mut Ui, index: usize, rect: Rect) {
        let p = &params::table()[index];
        let Shape::Choice(labels) = p.spec.shape else { return };
        let current = self.core.params.get(index) as usize;
        let id = param_id(index);
        if look::select_box(ui, id, rect, labels.get(current).copied().unwrap_or("")) {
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
        let c = rect.center();
        let color = if on { t.accent } else if it.hovered { t.text } else { t.text_faint };
        if on {
            ui.p.circle(c, 9.0, t.accent.alpha(0.18));
        }
        ui.p.arc(c, 5.2, -0.3 * PI, 1.3 * PI, 1.8, color);
        ui.p.line(Pos::new(c.x, c.y - 6.4), Pos::new(c.x, c.y - 1.6), 1.8, color);
        self.hint_param(ui, rect, index);
        on
    }

    /// A small switch with a label beside it.
    pub(super) fn switch(&mut self, ui: &mut Ui, index: usize, rect: Rect, label: &str) {
        let on = self.is_on(index);
        let it = ui.interact(param_id(index), rect);
        if it.clicked {
            self.core.param_set(index, if on { 0.0 } else { 1.0 });
        }
        if it.hovered {
            ui.set_cursor(MouseCursor::Hand);
        }
        let t = ui.theme;
        let track = Rect::new(rect.x, rect.y + 0.5 * (rect.h - 14.0), 25.0, 14.0);
        ui.p.rrect(track, 7.0, if on { t.accent } else if it.hovered { t.control_hover } else { t.control });
        let x = if on { track.right() - 7.0 } else { track.x + 7.0 };
        ui.p.circle(Pos::new(x, track.y + 7.0), 4.8, if on { look::INK } else { t.text_dim });
        let room = Rect::new(track.right() + 6.0, rect.y, rect.right() - track.right() - 6.0, rect.h);
        look::text_in(&mut ui.p, room, label, Text::new(11.0, if on { t.text } else { t.text_dim }));
        self.hint_param(ui, rect, index);
    }

    /// A parameter as a horizontal slider.
    pub(super) fn slider(&mut self, ui: &mut Ui, index: usize, rect: Rect) {
        if self.typing.as_ref().is_some_and(|typing| typing.index == index) {
            let c = rect.center();
            self.type_over(ui, index, Rect::new(c.x - 29.0, c.y - 5.0, 58.0, LABEL_H));
            return;
        }
        let def = self.core.params.def(index);
        let position = self.core.params.normalized(index);
        let color = if self.links[index].is_empty() { VALUE } else { self.doc.slots.get(self.links[index][0]).map_or(VALUE, |s| look::source_color(s.source)) };
        let slide = ui.slider(param_id(index), rect, position, def.to_normalized(def.default), VALUE);
        if slide.began {
            self.grab(index);
        }
        if let Some(v) = slide.value {
            self.core.param_edit(index, Edit::Value(def.from_normalized(v)));
        }
        if slide.ended {
            self.let_go();
        }
        let track = rect.inset_xy(6.0, 0.0);
        if !self.links[index].is_empty() {
            ui.p.circle(Pos::new(track.x + track.w * self.live(index), rect.center().y), 3.0, color);
        }
        if ui.hovers(rect) && ui.input.right_pressed {
            self.open_knob_menu(ui, index, rect);
        }
        let dial = Dial { center: Pos::new(track.x + track.w * position as f32, rect.center().y), radius: 4.0, label: rect };
        self.catch(ui, index, rect, &dial);
        if slide.value.is_some() || !self.param_drag.contains(&index) {
            self.hint_param(ui, rect, index);
        }
    }

    /// A row of knobs: parameters (offsets counted from `first`) and labels.
    pub(super) fn knob_row(&mut self, ui: &mut Ui, first: usize, row: Rect, knobs: &[(usize, &str)]) {
        for (i, (offset, label)) in knobs.iter().enumerate() {
            self.knob(ui, first + offset, row.column(i, knobs.len(), 0.0), label);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_times_are_shown_and_typed_in_seconds() {
        use bass_engine::params::{env, filter, ENV, FILTER};
        let decay = ENV.at(0, env::DECAY);
        let shown = [400.0, 999.0, 999.9, 1000.0, 1250.0, 20000.0].map(|v| in_seconds(decay, v).unwrap_or_default());
        assert_eq!(shown, ["", "", "1.00 s", "1.00 s", "1.25 s", "20.0 s"]);
        let read = |text: &str| params::table()[decay].spec.parse(&typed(decay, text));
        assert_eq!(["1.5 s", "2s", "250 ms", "250", "3 sec"].map(read), [1500.0, 2000.0, 250.0, 250.0, 3000.0].map(Some));
        let cutoff = FILTER.at(0, filter::CUTOFF);
        assert_eq!(in_seconds(cutoff, 5000.0), None);
        assert_eq!(typed(cutoff, "5 s"), "5 s");
    }

    #[test]
    fn a_notch_of_the_wheel_is_one_step_or_a_fiftieth() {
        assert!((notch(0.5, 1.0, 0, false) - 0.52).abs() < 1e-9);
        assert!((notch(0.5, -1.0, 0, true) - 0.498).abs() < 1e-9);
        assert!((notch(0.5, 0.3, 8, false) - 0.625).abs() < 1e-9, "a touchpad's small notch too");
        assert_eq!(notch(1.0, 1.0, 8, false), 1.0);
    }

    #[test]
    fn a_dial_with_its_handle_stays_in_its_cell() {
        for (w, h) in [(40.0, 52.0), (48.0, 54.0), (58.0, 90.0), (10.0, 10.0)] {
            let cell = Rect::new(100.0, 100.0, w, h);
            let dial = Dial::in_cell(cell);
            if w >= 40.0 {
                assert!(dial.center.y - dial.radius - 3.4 >= cell.y - 0.5, "{w} x {h}");
                assert!(dial.handle().x + 3.0 <= cell.right(), "{w} x {h}");
                assert!(dial.center.y + dial.radius <= dial.label.y + 1.0, "{w} x {h}");
            }
            assert!(dial.radius > 0.0);
        }
    }
}
