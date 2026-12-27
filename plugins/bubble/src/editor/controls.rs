//! Taking hold of parameters: every control here is something dragged.

use super::look::{self, INK};
use super::Editor;
use bubble_engine::params::{TAB_16, TABLE, TABS};
use plugin_kit::Edit;
use ui_kit::{Align, Color, Interaction, MouseCursor, Rect, Text, Ui};

/// A parameter in the hand, and where it would be if it did not stop at steps.
pub(super) struct Grab {
    pub index: usize,
    at: f64,
}

/// What a drag moves: the parameter, and how much of its range one pixel to the right and one
/// downwards are.
pub(super) type Pull = (usize, f32, f32);

impl Editor {
    pub(super) fn value(&self, index: usize) -> f32 {
        self.core.params.get(index) as f32
    }

    pub(super) fn is_on(&self, index: usize) -> bool {
        self.value(index) >= 0.5
    }

    /// Where a parameter is in its range, 0..1.
    pub(super) fn place(&self, index: usize) -> f32 {
        self.core.params.normalized(index) as f32
    }

    pub(super) fn text(&self, index: usize) -> String {
        self.core.params.def(index).text(self.core.params.get(index))
    }

    pub(super) fn take(&mut self, index: usize) {
        if self.grabs.iter().all(|g| g.index != index) {
            self.core.param_edit(index, Edit::Begin);
            self.grabs.push(Grab { index, at: self.core.params.normalized(index) });
        }
    }

    /// Moves a parameter in the hand to a place in its range.
    pub(super) fn put(&mut self, index: usize, place: f64) {
        let Some(grab) = self.grabs.iter_mut().find(|g| g.index == index) else { return };
        // Kept as it is beyond the ends: a hand that went too far has to come back as far.
        grab.at = place;
        let value = self.core.params.def(index).from_normalized(place.clamp(0.0, 1.0));
        if value != self.core.params.get(index) {
            self.core.param_edit(index, Edit::Value(value));
        }
    }

    pub(super) fn let_go(&mut self) {
        for grab in std::mem::take(&mut self.grabs) {
            self.core.param_edit(grab.index, Edit::End);
        }
    }

    /// A region that is dragged: Shift for small steps, the wheel for the last of the parameters, a
    /// double click for the defaults.
    pub(super) fn drag(&mut self, ui: &mut Ui, id: &str, rect: Rect, pulls: &[Pull]) -> Interaction {
        let it = ui.interact(Ui::id(id), rect);
        if it.pressed {
            for (index, ..) in pulls {
                self.take(*index);
                // A tab is switched by clicks, however quick.
                if it.double && !(TAB_16..TAB_16 + TABS).contains(index) {
                    let def = self.core.params.def(*index);
                    self.put(*index, def.to_normalized(def.default));
                }
            }
        } else if it.held && (it.delta.x != 0.0 || it.delta.y != 0.0) {
            let fine = if ui.input.shift { 0.1 } else { 1.0 };
            for (index, right, down) in pulls {
                if let Some(at) = self.grabs.iter().find(|g| g.index == *index).map(|g| g.at) {
                    self.put(*index, at + f64::from((it.delta.x * right + it.delta.y * down) * fine));
                }
            }
        } else if it.hovered && !it.held && ui.input.wheel.y != 0.0 {
            if let Some((index, right, down)) = pulls.last() {
                let def = self.core.params.def(*index);
                let step = if def.is_stepped() { 1.0 / (def.max - def.min) } else if ui.input.shift { 0.003 } else { 0.03 };
                // Up is what the hand would do to make it more, or down where that is so.
                let sign = if *right == 0.0 && *down > 0.0 { -1.0 } else { 1.0 };
                let place = self.core.params.normalized(*index) + sign * step * f64::from(ui.input.wheel.y.signum());
                self.take(*index);
                self.put(*index, place);
                self.let_go();
            }
        }
        if it.released {
            self.let_go();
        }
        if it.hovered || it.held {
            if let Some((_, right, down)) = pulls.first() {
                ui.set_cursor(match (*right != 0.0 || pulls.len() > 1, *down != 0.0 || pulls.len() > 1) {
                    (true, true) => MouseCursor::Move,
                    (true, false) => MouseCursor::EwResize,
                    _ => MouseCursor::NsResize,
                });
            }
            let hints: Vec<String> = pulls.iter().map(|(i, ..)| format!("{} {}", TABLE[*i].spec.name, self.text(*i))).collect();
            self.hint = format!("{}  \u{b7}  {}", hints.join(", "), TABLE[pulls[0].0].spec.hint);
        }
        it
    }

    /// A name, a value and a line under them that fills up.
    pub(super) fn slider(&mut self, ui: &mut Ui, rect: Rect, index: usize, label: &str, color: Color) {
        let track = Rect::new(rect.x, rect.bottom() - 6.0, rect.w, 4.0);
        let it = self.drag(ui, TABLE[index].spec.key, rect, &[(index, 1.0 / rect.w, 0.0)]);
        let lit = it.hovered || it.held;
        let t = ui.theme;
        let words = Rect::new(rect.x, rect.y, rect.w, rect.h - 7.0);
        ui.p.text_in(words, label, Text::new(t.font_small, if lit { t.text } else { t.text_dim }));
        let value = self.text(index);
        ui.p.text_in(words, &value, Text::new(t.font_small, if lit { t.text } else { t.text_faint }).align(Align::Right));
        ui.p.rrect(track, 2.0, t.control);
        let two_sided = TABLE[index].spec.min < 0.0 && TABLE[index].spec.max > 0.0 && TABLE[index].spec.default == 0.0;
        let place = self.place(index);
        let from = if two_sided { self.core.params.def(index).to_normalized(0.0) as f32 } else { 0.0 };
        let (a, b) = (from.min(place), from.max(place));
        ui.p.rrect(Rect::new(track.x + a * track.w, track.y, (b - a) * track.w, track.h), 2.0, color);
        let x = (track.x + place * track.w).clamp(track.x + 2.0, track.right() - 2.0);
        ui.p.rrect(Rect::new(x - 2.0, track.y - 3.0, 4.0, track.h + 6.0), 2.0, if lit { Color::WHITE } else { t.text });
    }

    /// Buttons side by side, one for each choice; for a switch, "Off" and "On" or what `labels` say.
    pub(super) fn choice(&mut self, ui: &mut Ui, rect: Rect, index: usize, labels: &[&str], color: Color) {
        let now = self.value(index) as usize;
        for (i, label) in labels.iter().enumerate() {
            let cell = rect.column(i, labels.len(), 3.0);
            let id = Ui::id_n(Ui::id(TABLE[index].spec.key), i);
            if ui.button_ex(id, cell, label, now == i, color) && now != i {
                self.core.param_set(index, i as f64);
            }
        }
        self.explain(ui, rect, index);
    }

    pub(super) fn switch(&mut self, ui: &mut Ui, rect: Rect, index: usize, label: &str, color: Color) {
        let on = self.is_on(index);
        if ui.toggle(Ui::id(TABLE[index].spec.key), rect, label, on, color) {
            self.core.param_set(index, if on { 0.0 } else { 1.0 });
        }
        self.explain(ui, rect, index);
    }

    /// The bottom line says what is under the pointer.
    fn explain(&mut self, ui: &Ui, rect: Rect, index: usize) {
        if ui.hovers(rect) {
            self.hint = format!("{}  \u{b7}  {}", TABLE[index].spec.name, TABLE[index].spec.hint);
        }
    }

    /// Something to take hold of in a picture.
    pub(super) fn handle(ui: &mut Ui, at: ui_kit::Pos, color: Color, lit: bool) {
        ui.p.circle(at, if lit { 8.0 } else { 6.5 }, color);
        ui.p.circle(at, if lit { 4.0 } else { 3.0 }, INK);
    }

    /// A panel with its heading; gives what is left inside.
    pub(super) fn panel(ui: &mut Ui, rect: Rect, title: &str) -> Rect {
        ui.panel(rect);
        let mut inside = rect.inset_xy(12.0, 8.0);
        let head = inside.take_top(20.0);
        look::heading(ui, head, title);
        inside.take_top(4.0);
        inside
    }
}
