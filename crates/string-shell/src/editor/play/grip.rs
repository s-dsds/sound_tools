//! Taking hold of something in a picture that stands for one parameter or two. It follows the pointer,
//! and for the rest behaves as every control of the window does.

use crate::editor::{widgets, Ctx};
use crate::params;
use dsp_kit::spec::Shape;
use ui_kit::{Interaction, MouseCursor, Pos, Ui};

/// What is said of anything that can be dragged.
const MANNERS: &str = "Shift: fine  \u{b7}  Double click: back to where it was  \u{b7}  Right click: type a value";

impl Ctx {
    /// What the pointer does to something drawn at `at` that stands for the parameters `of`, one or two:
    /// `to` says where they are, 0..=1, when it is at a point. The wheel turns the first of them.
    pub(super) fn pull_dot<const N: usize>(
        &mut self, ui: &mut Ui, of: [usize; N], it: Interaction, at: Pos, to: impl Fn(Pos) -> [f32; N],
    ) {
        if it.pressed {
            of.into_iter().for_each(|index| self.grab(index));
            self.off = at - ui.input.mouse;
            if it.double {
                for index in of {
                    self.drag(index, params::default(&self.doc.rig, self.kind, index));
                }
            }
        }
        if it.held && !it.double {
            if ui.input.shift && !it.pressed {
                self.off = Pos::new(self.off.x - 0.9 * it.delta.x, self.off.y - 0.9 * it.delta.y);
            }
            // A click alone changes nothing, however roughly it is drawn.
            if !it.pressed && it.delta != Pos::default() {
                for (index, position) in of.into_iter().zip(to(ui.input.mouse + self.off)) {
                    // One of two that is not moved is not written either, rounding or not.
                    let to = f64::from(position.clamp(0.0, 1.0));
                    if position.is_finite() && (to - self.position(index)).abs() > 1e-5 {
                        self.drag(index, self.at(index, to));
                    }
                }
            }
        }
        if it.released {
            self.let_go();
        }
        if it.hovered && !it.held && ui.input.wheel.y != 0.0 {
            self.wheel(ui, of[0]);
        }
        self.typed_by_menu(ui, &of, it);
        if it.hovered || it.held {
            ui.set_cursor(MouseCursor::Hand);
            let all: Vec<String> = of.iter().map(|i| format!("{}  {}", self.name(*i), self.value_text(*i))).collect();
            self.say(format!("{}  \u{b7}  {MANNERS}", all.join("  \u{b7}  ")));
        }
    }

    /// A turn of the wheel over something that stands for parameter `index`.
    pub(super) fn wheel(&mut self, ui: &Ui, index: usize) {
        let by = f64::from(ui.input.wheel.y) * if ui.input.shift { 0.002 } else { 0.02 };
        let spec = self.spec(index);
        let position = self.position(index);
        let to = match spec.shape {
            Shape::Steps => position + f64::from(ui.input.wheel.y.signum()) / f64::from((spec.max - spec.min).max(1.0)),
            _ => position + by,
        };
        self.set(index, self.at(index, to.clamp(0.0, 1.0)));
    }

    /// A right click types the value; if there are several to choose from, it asks for which.
    pub(super) fn typed_by_menu(&mut self, ui: &mut Ui, of: &[usize], it: Interaction) {
        let id = Ui::id_n(Ui::id("type-which"), of[0]);
        if it.right_pressed {
            match of {
                [index] => self.type_value(ui, *index),
                _ => {
                    let entry = |i: &usize| format!("Type {}: {}", self.name(*i), self.value_text(*i));
                    let anchor = ui_kit::Rect::new(ui.input.mouse.x, ui.input.mouse.y, 180.0, 0.0);
                    ui.open_menu(id, anchor, of.iter().map(entry).collect(), None);
                }
            }
        }
        if let Some(i) = ui.menu_result(id) {
            if let Some(index) = of.get(i) {
                self.type_value(ui, *index);
            }
        }
    }

    /// A dot that is dragged, with all its manners.
    pub(super) fn dot<const N: usize>(
        &mut self, ui: &mut Ui, name: &str, of: [usize; N], at: Pos, to: impl Fn(Pos) -> [f32; N],
    ) -> Interaction {
        let it = ui.interact(Ui::id(name), around(at, widgets::GRIP));
        self.pull_dot(ui, of, it, at, to);
        it
    }
}

/// The square around a point.
pub fn around(at: Pos, by: f32) -> ui_kit::Rect {
    ui_kit::Rect::new(at.x - by, at.y - by, 2.0 * by, 2.0 * by)
}
