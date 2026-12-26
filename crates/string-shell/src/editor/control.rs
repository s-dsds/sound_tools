//! The controls of parameters. Every one of them is grabbed, turned by the wheel, set back by a double
//! click and typed over after a right click in the same way: that is [`Ctx::pull`], which also serves
//! drawings of any other shape.
//!
//! They work for all parameters alike, also for those of the rig, which are called and read as the
//! device says that stands there now.

use super::widgets;
use super::Ctx;
use crate::params;
use dsp_kit::spec::{Shape, Spec};
use std::f32::consts::PI;
use string_engine::params::{boxed, table};
use string_engine::rig::names;
use ui_kit::{Align, Color, Interaction, Key, MouseCursor, Pos, Rect, Text, Ui};

/// A parameter in the hand.
pub(super) struct Turn {
    pub index: usize,
    /// Where it would be if it did not stop at steps.
    at: f64,
}

/// A value being typed over a control.
pub(super) struct Typing {
    pub index: usize,
    pub text: String,
    /// Drawn in this frame; if not, the control is gone and the typing ends.
    pub seen: bool,
}

/// How far a knob is pulled up for all of its way.
const PULL: Pos = Pos::new(0.0, -200.0);
/// Where a dial starts and how far it goes round.
const FROM: f32 = 0.75 * PI;
const SWEEP: f32 = 1.5 * PI;
/// Height of the label under a dial.
const LABEL_H: f32 = 14.0;
/// Rows of a [`Ctx::sheet`].
pub const ROW: f32 = 44.0;
/// The most choices that are shown side by side.
const FEW: usize = 5;

/// The next position of a control with `steps` steps (0: smooth) after a notch of the wheel.
fn notch(position: f64, wheel: f32, steps: u32, fine: bool) -> f64 {
    let by = if steps > 0 {
        f64::from(wheel.signum()) / f64::from(steps)
    } else {
        f64::from(wheel) * if fine { 0.002 } else { 0.02 }
    };
    (position + by).clamp(0.0, 1.0)
}

/// Whether it is a time in milliseconds.
fn is_time(spec: &Spec) -> bool {
    matches!(spec.shape, Shape::Linear { unit: "ms", .. } | Shape::Log { unit: "ms", .. })
}

/// The value in words, if it is a time better read in seconds.
fn in_seconds(spec: &Spec, plain: f64) -> Option<String> {
    let seconds = plain / 1000.0;
    (is_time(spec) && seconds >= 0.9995).then(|| format!("{seconds:.2} s"))
}

/// `text` as typed for a parameter, with seconds turned into milliseconds.
fn typed(spec: &Spec, text: &str) -> String {
    let lower = text.trim().to_ascii_lowercase();
    let seconds = lower.strip_suffix("sec").or_else(|| lower.strip_suffix('s')).filter(|n| is_time(spec) && !n.ends_with('m'));
    match seconds.and_then(|n| n.trim().parse::<f64>().ok()) {
        Some(seconds) => format!("{}", seconds * 1000.0),
        None => text.to_owned(),
    }
}

/// The id of the control of a parameter. Where one is on screen twice, `id_n` it once more.
pub fn param_id(index: usize) -> u64 {
    Ui::id_n(Ui::id("parameter"), index)
}

/// Where a parameter that goes both ways has its middle.
fn zero(spec: &Spec) -> f32 {
    if spec.min < 0.0 && spec.max > 0.0 { spec.to_normalized(0.0) } else { 0.0 }
}

impl Ctx {
    // ---- reading ------------------------------------------------------------------------------

    /// The value as the engine and the host have it.
    pub fn value(&self, index: usize) -> f64 {
        self.core.params.get(index)
    }

    /// Range, unit, list and hint, in the unit a value is shown in.
    pub fn spec(&self, index: usize) -> Spec {
        names::spec(&self.doc.rig, self.kind, index).unwrap_or(table(self.kind)[0].spec)
    }

    /// The value in the unit of its [`Ctx::spec`].
    pub fn plain(&self, index: usize) -> f64 {
        match boxed(index) {
            Some(_) => f64::from(names::plain(&self.doc.rig, self.kind, index, self.value(index) as f32)),
            None => self.value(index),
        }
    }

    /// Its value in words.
    pub fn value_text(&self, index: usize) -> String {
        in_seconds(&self.spec(index), self.plain(index))
            .unwrap_or_else(|| params::text(&self.doc.rig, self.kind, index, self.value(index)))
    }

    /// Its full name: "Tape Echo: Repeats".
    pub fn name(&self, index: usize) -> String {
        params::name(&self.doc.rig, self.kind, index)
    }

    pub fn is_on(&self, index: usize) -> bool {
        self.value(index) >= 0.5
    }

    /// Where its control is, 0..=1.
    pub fn position(&self, index: usize) -> f64 {
        self.core.params.normalized(index)
    }

    /// The value it has when its control is at `position`.
    pub fn at(&self, index: usize, position: f64) -> f64 {
        let value = self.core.params.def(index).from_normalized(position);
        match (boxed(index), names::positions(&self.doc.rig, self.kind, index)) {
            // The knob of a box is 0..=1 to the host, whatever list the device has on it.
            (Some((_, 1..)), Some(n)) if n > 1 => (value * (n - 1) as f64).round() / (n - 1) as f64,
            _ => value,
        }
    }

    /// Steps of its control, 0 if it moves smoothly.
    fn steps(&self, index: usize) -> u32 {
        names::positions(&self.doc.rig, self.kind, index).map_or(0, |n| n.saturating_sub(1) as u32)
    }

    /// Whether parameter `index` counts for anything as the others stand: what a single key plays is
    /// decided by one of three.
    pub fn counts(&self, index: usize) -> bool {
        use string_engine::params::{chord, CHORD};
        let keys = self.value(CHORD.at(chord::KEYS)) as usize;
        match index {
            i if i == CHORD.at(chord::QUALITY) => keys == 1,
            i if i == CHORD.at(chord::KEY) || i == CHORD.at(chord::SCALE) => keys == 2,
            _ => true,
        }
    }

    // ---- changing -----------------------------------------------------------------------------

    /// Sets a parameter at once: a click on a switch, a choice.
    pub fn set(&mut self, index: usize, value: f64) {
        self.core.param_set(index, value);
    }

    /// What the pointer does to parameter `index` by something it is over or holds: `way` is how far, and
    /// where to, the pointer goes from one end of the parameter to the other. A knob is pulled up, a slider
    /// goes along its bar, a curtain opens to the left.
    pub fn pull(&mut self, ui: &mut Ui, index: usize, it: Interaction, way: Pos) {
        let input = ui.input;
        if it.right_pressed && !self.spec(index).is_stepped() {
            self.type_value(ui, index);
        }
        if it.pressed {
            self.grab(index);
            self.turn = Some(Turn { index, at: self.position(index) });
        }
        if self.turn.as_ref().is_some_and(|turn| turn.index == index) {
            self.drag_turn(ui, it, way);
        } else if it.hovered && !it.held && input.wheel.y != 0.0 {
            let to = notch(self.position(index), input.wheel.y, self.steps(index), input.shift);
            self.set(index, self.at(index, to));
        }
        if it.hovered || it.held {
            ui.set_cursor(if way.x.abs() > way.y.abs() { MouseCursor::EwResize } else { MouseCursor::NsResize });
        }
    }

    fn drag_turn(&mut self, ui: &Ui, it: Interaction, way: Pos) {
        let Some(Turn { index, at }) = self.turn else { return };
        let fine = if ui.input.shift { 0.1 } else { 1.0 };
        let to = if it.pressed && it.double {
            self.core.params.def(index).to_normalized(params::default(&self.doc.rig, self.kind, index))
        } else {
            let along = (it.delta.x * way.x + it.delta.y * way.y) / (way.x * way.x + way.y * way.y).max(1.0);
            (at + f64::from(along * fine)).clamp(0.0, 1.0)
        };
        if to != at {
            self.turn = Some(Turn { index, at: to });
            self.drag(index, self.at(index, to));
        }
        self.say(format!(
            "{}  {}  \u{b7}  Shift: fine  \u{b7}  Double click: back to where it was  \u{b7}  Right click: type a value",
            self.name(index), self.value_text(index),
        ));
        if it.released {
            self.turn = None;
            self.let_go();
        }
    }

    /// Lets the user type the value of a parameter: see [`Ctx::typed_over`].
    pub fn type_value(&mut self, ui: &mut Ui, index: usize) {
        self.typing = Some(Typing { index, text: String::new(), seen: true });
        ui.set_focus(Ui::id("typed-value"));
    }

    /// The field for the value of parameter `index`, over `rect`, if it is being typed. False if not. What
    /// draws a parameter calls this in every frame, or the typing ends.
    pub fn typed_over(&mut self, ui: &mut Ui, index: usize, rect: Rect) -> bool {
        let Some(mut typing) = self.typing.take_if(|typing| typing.index == index) else { return false };
        typing.seen = true;
        let field = rect.centered(rect.w.clamp(64.0, 120.0), 22.0);
        let done = ui.text_field(Ui::id("typed-value"), field, &mut typing.text, 16);
        let name = self.name(index);
        self.say(format!("Type a value for {name} (now {}) and press Enter", self.value_text(index)));
        if !done {
            self.typing = Some(typing);
        } else if !ui.input.key(Key::Escape) && !typing.text.trim().is_empty() {
            match params::parse(&self.doc.rig, self.kind, index, &typed(&self.spec(index), &typing.text)) {
                Some(value) => self.set(index, value),
                None => self.notify(format!("\"{}\" is no value for {name}", typing.text.trim()), true),
            }
        }
        true
    }

    /// Explains parameter `index` in the hint line while the pointer is over `rect`.
    pub fn hint_param(&mut self, ui: &Ui, rect: Rect, index: usize) {
        if self.turn.is_none() && self.typing.is_none() && self.hovering(ui, rect) {
            self.hint = format!("{}  {}  \u{b7}  {}", self.name(index), self.value_text(index), self.spec(index).hint);
        }
    }

    // ---- the controls -------------------------------------------------------------------------

    /// The control that suits parameter `index`, in a row of [`widgets::SLIDER`] or more: a slider, a few
    /// choices side by side, a list or a switch.
    pub fn control(&mut self, ui: &mut Ui, index: usize, rect: Rect, label: &str) {
        match self.spec(index).shape {
            Shape::Toggle => self.switch(ui, index, rect, label),
            Shape::Choice(labels) => {
                let row = self.word_over(ui, index, rect, label);
                let longest = labels.iter().map(|l| l.chars().count()).max().unwrap_or(0);
                if labels.len() <= FEW && (labels.len() * longest) as f32 * 6.5 < rect.w {
                    self.segments(ui, index, row);
                } else {
                    self.choice(ui, index, row, "");
                }
            }
            _ => self.slider(ui, index, rect, label),
        }
    }

    /// The word over a choice, and the room under it.
    fn word_over(&mut self, ui: &mut Ui, index: usize, rect: Rect, label: &str) -> Rect {
        let mut row = Rect::new(rect.x, rect.y, rect.w, rect.h.clamp(widgets::SLIDER, 38.0));
        let color = if self.counts(index) { ui.theme.text_dim } else { ui.theme.text_faint };
        widgets::text_in(&mut ui.p, row.take_top(16.0), label, Text::new(11.5, color));
        row
    }

    /// A word, the value, and a bar to drag along.
    pub fn slider(&mut self, ui: &mut Ui, index: usize, rect: Rect, label: &str) {
        let rect = Rect::new(rect.x, rect.y, rect.w, widgets::SLIDER);
        if self.typed_over(ui, index, rect) {
            return;
        }
        let it = ui.interact(param_id(index), rect);
        self.pull(ui, index, it, Pos::new(rect.w, 0.0));
        let (value, live) = (self.value_text(index), self.counts(index));
        let (from, to) = (zero(&self.spec(index)), self.position(index) as f32);
        widgets::slider_face(ui, rect, label, &value, from, to, live, it.hovered || it.held);
        self.hint_param(ui, rect, index);
    }

    /// The choices of parameter `index` side by side.
    pub fn segments(&mut self, ui: &mut Ui, index: usize, rect: Rect) {
        let Shape::Choice(labels) = self.spec(index).shape else { return };
        let (chosen, live) = (self.plain(index) as usize, self.counts(index));
        if let Some(i) = widgets::segments(ui, param_id(index), rect, labels, Some(chosen), live) {
            self.choose(index, i);
        }
        self.hint_param(ui, rect, index);
    }

    /// A list for parameter `index`: click for the menu, wheel for the next. `what` says what it
    /// is a list of, if nothing else does.
    pub fn choice(&mut self, ui: &mut Ui, index: usize, rect: Rect, what: &str) {
        let Shape::Choice(labels) = self.spec(index).shape else { return };
        let (chosen, live) = (self.plain(index) as usize, self.counts(index));
        let id = param_id(index);
        if widgets::select_box(ui, id, rect, what, labels.get(chosen).copied().unwrap_or(""), live) {
            ui.open_menu(id, rect, labels.iter().map(|s| (*s).to_owned()).collect(), Some(chosen));
        }
        if let Some(i) = ui.menu_result(id) {
            self.choose(index, i);
        }
        if ui.hovers(rect) && ui.input.wheel.y != 0.0 {
            // Down the list with the wheel down, as in a list on screen.
            let to = if ui.input.wheel.y < 0.0 { chosen + 1 } else { chosen.saturating_sub(1) };
            self.choose(index, to.min(labels.len() - 1));
        }
        self.hint_param(ui, rect, index);
    }

    /// Picks entry `i` of the list of parameter `index`.
    pub fn choose(&mut self, index: usize, i: usize) {
        let value = names::stored(&self.doc.rig, self.kind, index, i as f32);
        if f64::from(value) != self.value(index) {
            self.set(index, value.into());
        }
    }

    /// A word and a switch.
    pub fn switch(&mut self, ui: &mut Ui, index: usize, rect: Rect, label: &str) {
        let t = ui.theme;
        let mut row = Rect::new(rect.x, rect.y, rect.w, widgets::SLIDER);
        let it = ui.interact(param_id(index), row);
        if it.clicked {
            self.set(index, if self.is_on(index) { 0.0 } else { 1.0 });
        }
        if it.hovered {
            ui.set_cursor(MouseCursor::Hand);
        }
        self.hint_param(ui, row, index);
        let on = self.is_on(index);
        let track = row.take_right(28.0).centered(28.0, 16.0);
        ui.p.rrect(track, 8.0, if on { t.accent } else if it.hovered { t.control_hover } else { t.control });
        let x = if on { track.right() - 8.0 } else { track.x + 8.0 };
        ui.p.circle(Pos::new(x, track.center().y), 5.5, if on { t.bg } else { t.text_dim });
        row.take_right(6.0);
        widgets::text_in(&mut ui.p, row, label, Text::new(11.5, if on || it.hovered { t.text } else { t.text_dim }));
    }

    /// A button that is on for as long as it is held, and leaves nothing to undo.
    pub fn momentary(&mut self, ui: &mut Ui, index: usize, rect: Rect, label: &str) {
        let it = ui.interact(param_id(index), rect);
        if it.pressed {
            self.grab(index);
            self.drag(index, 1.0);
            self.momentary = Some(index);
        }
        if it.released {
            self.release_momentary();
        }
        let (t, on) = (ui.theme, self.is_on(index));
        let ground = if on { t.accent } else if it.hovered { t.control_hover } else { t.control };
        ui.p.rrect(rect, t.radius - 2.0, ground);
        ui.p.text_in(rect, label, Text::new(11.5, if on { t.bg } else { t.text }).bold().align(Align::Center));
        if it.hovered {
            ui.set_cursor(MouseCursor::Hand);
        }
        self.hint_param(ui, rect, index);
    }

    /// Something to turn, where a turn is what one would do with the real thing: the tone knob of a
    /// guitar. For all else there is [`Ctx::slider`].
    pub fn knob(&mut self, ui: &mut Ui, index: usize, cell: Rect, label: &str) {
        let t = ui.theme;
        let (c, r, words) = dial(cell);
        if self.typed_over(ui, index, words) {
            return;
        }
        let it = ui.interact(param_id(index), cell);
        self.pull(ui, index, it, PULL);
        let (hot, at) = (it.hovered || it.held, self.position(index) as f32);
        let angle = |at: f32| FROM + SWEEP * at.clamp(0.0, 1.0);
        let color = if hot { t.accent.mix(Color::WHITE, 0.25) } else { t.accent };
        ui.p.arc(c, r, FROM, FROM + SWEEP, 3.0, t.control);
        ui.p.arc(c, r, angle(zero(&self.spec(index))), angle(at), 3.0, color);
        ui.p.circle(c, r - 5.0, t.control);
        let mark = |d: f32| Pos::new(c.x + angle(at).cos() * d, c.y + angle(at).sin() * d);
        ui.p.line(mark((r - 5.0) * 0.35), mark(r - 8.0), 2.2, t.text);
        let text = if hot { self.value_text(index) } else { label.to_owned() };
        widgets::text_in(&mut ui.p, words, &text, Text::new(11.0, if hot { t.text } else { t.text_dim }).align(Align::Center));
        self.hint_param(ui, cell, index);
    }

    /// Two parameters as one dot: the first goes to the right, the second up. `words` are for the corners:
    /// top left, top right, bottom left, bottom right.
    pub fn field(&mut self, ui: &mut Ui, (across, up): (usize, usize), rect: Rect, words: [&str; 4]) {
        let t = ui.theme;
        let room = rect.inset(widgets::HANDLE + 1.0);
        let place = |ctx: &Self| {
            Pos::new(room.x + ctx.position(across) as f32 * room.w, room.bottom() - ctx.position(up) as f32 * room.h)
        };
        let it = ui.interact(Ui::id_n(param_id(across), up), rect);
        if it.pressed {
            self.grab(across);
            self.grab(up);
            // Taken somewhere else, the dot comes to the pointer.
            let off = place(self) - ui.input.mouse;
            self.off = if off.x.hypot(off.y) > widgets::GRIP { Pos::default() } else { off };
            if it.double {
                for index in [across, up] {
                    self.drag(index, params::default(&self.doc.rig, self.kind, index));
                }
                self.off = place(self) - ui.input.mouse;
            }
        }
        if it.held && !it.double {
            let mouse = ui.input.mouse;
            if ui.input.shift && !it.pressed {
                self.off = Pos::new(self.off.x - 0.9 * it.delta.x, self.off.y - 0.9 * it.delta.y);
            }
            let to = mouse + self.off;
            let to = [((to.x - room.x) / room.w.max(1.0)), ((room.bottom() - to.y) / room.h.max(1.0))];
            if it.pressed || it.delta != Pos::default() {
                for (index, at) in [across, up].into_iter().zip(to) {
                    self.drag(index, self.at(index, f64::from(at.clamp(0.0, 1.0))));
                }
            }
        }
        if it.released {
            self.let_go();
        }
        if it.hovered || it.held {
            ui.set_cursor(MouseCursor::Hand);
            self.say(format!(
                "{}  {}  \u{b7}  {}  {}  \u{b7}  Shift: fine  \u{b7}  Double click: back to where it was", self.name(across),
                self.value_text(across), self.name(up), self.value_text(up),
            ));
        }
        ui.p.rrect(rect, 6.0, t.well);
        widgets::grid(&mut ui.p, rect, 6, 3, t.border.alpha(0.7));
        let at = place(self);
        for (i, word) in words.iter().enumerate() {
            let style = Text::new(10.5, t.text_dim);
            let w = ui.p.text_width(word, style);
            let y = if i < 2 { rect.y + 13.0 } else { rect.bottom() - 12.0 };
            let x = if i % 2 == 0 { rect.x + 8.0 } else { rect.right() - 8.0 - w };
            // Out of the way of the dot.
            if !Rect::new(x, y - 6.0, w, 12.0).inset(-widgets::GRIP).contains(at) {
                ui.p.text(Pos::new(x, y), word, style);
            }
        }
        ui.p.clipped(rect, |p| widgets::glow(p, at, 34.0, t.accent));
        widgets::handle(ui, at, widgets::HANDLE, it.hovered || it.held);
    }

    /// Columns of controls, each under a title: all that is in use, as far as there is room. For what is
    /// seldom needed. `columns` may leave some of the `room_for` empty.
    pub fn sheet(&mut self, ui: &mut Ui, area: Rect, room_for: usize, columns: &[(&str, &[usize])]) {
        for (i, (title, indices)) in columns.iter().enumerate() {
            let head = Rect { h: HEAD, ..area.column(i, room_for, GUTTER) };
            ui.p.text_in(head, title, Text::new(12.0, ui.theme.text).bold());
            let mut row = 0;
            for index in indices.iter().copied() {
                let at = cell(area, room_for, i, row);
                if self.core.in_use(index) && at.bottom() <= area.bottom() + 0.5 {
                    self.control(ui, index, at, self.spec(index).name);
                    row += 1;
                }
            }
        }
    }
}

/// Height of a title in a sheet, with the room under it, and what is free between its columns.
const HEAD: f32 = 18.0;
const GUTTER: f32 = 24.0;

/// Where the control in a row of a column of a [`Ctx::sheet`] is.
pub(super) fn cell(area: Rect, columns: usize, column: usize, row: usize) -> Rect {
    let of = area.column(column, columns, GUTTER);
    Rect { y: of.y + HEAD + 8.0 + ROW * row as f32, h: ROW - 6.0, ..of }
}

/// Middle and radius of a knob in its cell, and the line for its word.
fn dial(cell: Rect) -> (Pos, f32, Rect) {
    let room = (cell.h - LABEL_H).max(10.0);
    let radius = (room.min(cell.w) * 0.5 - 3.0).clamp(8.0, 30.0);
    let center = Pos::new(cell.center().x, cell.y + room * 0.5);
    (center, radius, Rect::new(cell.x, cell.bottom() - LABEL_H, cell.w, LABEL_H))
}

/// A drawer for what is seldom needed. It takes the place of what it covers: a page draws either.
#[derive(Default)]
pub struct More {
    pub open: bool,
}

impl More {
    /// The button that opens and closes it.
    pub fn button(&mut self, ui: &mut Ui, id: u64, rect: Rect) {
        if widgets::small_button(ui, id, rect, if self.open { "Close" } else { "More" }, self.open) {
            self.open = !self.open;
        }
    }

    /// The open drawer: a [`Ctx::sheet`] in a panel. Escape closes it.
    pub fn frame(&mut self, ui: &mut Ui, ctx: &mut Ctx, area: Rect, columns: &[(&str, &[usize])]) {
        ui.own_keys(&[Key::Escape]);
        if Ctx::key(ui, Key::Escape) {
            self.open = false;
        }
        ui.p.rrect(area, 10.0, ui.theme.panel);
        ctx.sheet(ui, area.inset_xy(18.0, 14.0), columns.len(), columns);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::Core;
    use crate::looks;
    use string_engine::params::{box_at, foot, hand, master, strings, FOOT, HAND, MASTER, STRINGS};
    use string_engine::Kind;

    #[test]
    fn long_times_are_shown_and_typed_in_seconds() {
        let length = table(Kind::Wacka)[HAND.at(hand::LENGTH)].spec;
        let shown = [400.0, 999.0, 999.9, 1000.0, 1250.0].map(|v| in_seconds(&length, v).unwrap_or_default());
        assert_eq!(shown, ["", "", "1.00 s", "1.00 s", "1.25 s"]);
        let read = |text: &str| length.parse(&typed(&length, text));
        assert_eq!(["1.5 s", "0.2s", "250 ms", "250", "1 sec"].map(read), [1500.0, 200.0, 250.0, 250.0, 1000.0].map(Some));
        let depth = table(Kind::Wacka)[FOOT.at(foot::DEPTH)].spec;
        assert_eq!((in_seconds(&depth, 5000.0), typed(&depth, "5 s")), (None, "5 s".to_owned()));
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
        for (w, h) in [(40.0, 52.0), (48.0, 54.0), (70.0, 90.0)] {
            let cell = Rect::new(100.0, 100.0, w, h);
            let (c, r, words) = dial(cell);
            assert!(c.y - r - 1.5 >= cell.y && c.x + r + 1.5 <= cell.right() && c.y + r <= words.y + 1.0, "{w} x {h}");
        }
    }

    #[test]
    fn the_knob_of_a_box_stops_where_its_device_has_a_position() {
        let core = Core::with_folder(Kind::Roots, None);
        core.edit_rig("", |board| {
            *board = Board::EMPTY;
            board.put("tape_echo", (0.0, 0.0), &[]).unwrap();
        });
        let ctx = Ctx::new(core.clone(), looks::of(Kind::Roots));
        let knob = |key: &str| box_at(0, 1 + ctx.doc.rig.device(0).unwrap().knob(key).unwrap());
        let (time, repeats) = (knob("time"), knob("feedback"));
        let steps = f64::from(ctx.steps(time));
        assert!(steps > 5.0 && ctx.steps(repeats) == 0);
        let there = ctx.at(time, 2.2 / steps);
        assert!((there - 2.0 / steps).abs() < 1e-9 && ctx.at(repeats, 0.123) == 0.123, "{there}");
        core.param_set(time, there);
        assert_eq!(ctx.plain(time), 2.0);
        // Everything else is as the table says.
        assert_eq!(ctx.at(STRINGS.at(strings::FRETLESS), 0.7), 1.0);
        assert!((ctx.at(MASTER.at(master::VOLUME), 0.5) - -24.0).abs() < 1e-9);
        core.shutdown();
    }

    use string_engine::Board;
}
