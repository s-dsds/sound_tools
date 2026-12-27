//! What takes hold of parameters. Everything is one thing underneath: a [grip](Editor::grip), a
//! region where dragging sideways moves one parameter and dragging up and down another. Pictures,
//! numbers and sliders are grips with different drawings.

use super::look;
use super::Editor;
use dsp_kit::spec::Shape;
use plugin_kit::Edit;
use raver_engine::params::TABLE;
use ui_kit::{Align, Color, Interaction, MouseCursor, Pos, Rect, Text, Ui};

/// One direction of a grip.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Axis {
    pub index: usize,
    /// How much of the way from least to most a pixel is.
    per_px: f32,
    /// Drawn with more room around the middle, for intervals of semitones up to many octaves.
    bowed: bool,
}

impl Axis {
    /// From least to most in `px` pixels.
    pub fn new(index: usize, px: f32) -> Self {
        Self { index, per_px: 1.0 / px.max(1.0), bowed: false }
    }

    pub fn bowed(index: usize, px: f32) -> Self {
        Self { bowed: true, ..Self::new(index, px) }
    }

    fn shown(self, n: f64) -> f64 {
        if self.bowed { bow(n) } else { n }
    }

    fn real(self, at: f64) -> f64 {
        if self.bowed {
            let x = 2.0 * at - 1.0;
            0.5 + 0.5 * x * x.abs()
        } else {
            at
        }
    }
}

/// Where the position 0..=1 of a bowed axis is drawn.
pub(super) fn bow(n: f64) -> f64 {
    let x = 2.0 * n - 1.0;
    0.5 + 0.5 * x.abs().sqrt().copysign(x)
}

/// What the mouse holds: where the two parameters would be if they did not stop at steps.
pub(super) struct Drag {
    id: u64,
    at: [f64; 2],
}

pub(super) fn param_id(index: usize) -> u64 {
    Ui::id_n(Ui::id("parameter"), index)
}

/// The next position of a control with `steps` steps (0: smooth) after a notch of the wheel.
fn notch(position: f64, wheel: f32, steps: u32, fine: bool) -> f64 {
    let by = if steps > 0 { f64::from(wheel.signum()) / f64::from(steps) } else { f64::from(wheel) * if fine { 0.002 } else { 0.02 } };
    (position + by).clamp(0.0, 1.0)
}

/// Steps of a parameter, 0 if it moves smoothly.
fn steps(index: usize) -> u32 {
    let spec = &TABLE[index].spec;
    if spec.is_stepped() { (spec.max - spec.min) as u32 } else { 0 }
}

impl Editor {
    pub(super) fn get(&self, index: usize) -> f32 {
        self.core.params.get(index) as f32
    }

    /// Where parameter `index` is between its least and most, 0..=1.
    pub(super) fn position(&self, index: usize) -> f32 {
        self.core.params.normalized(index) as f32
    }

    pub(super) fn is_on(&self, index: usize) -> bool {
        self.get(index) >= 0.5
    }

    /// A parameter's value in words.
    pub(super) fn words(&self, index: usize) -> String {
        self.core.params.def(index).text(self.core.params.get(index))
    }

    fn explain(&mut self, axes: &[Option<Axis>]) {
        let said: Vec<String> = axes.iter().flatten().map(|a| format!("{}  {}", TABLE[a.index].spec.name, self.words(a.index))).collect();
        let only = if let [Some(a), None] | [None, Some(a)] = axes { format!("  \u{b7}  {}", TABLE[a.index].spec.hint) } else { String::new() };
        self.hint = format!("{}{only}  \u{b7}  Shift: fine, double click: as it was meant", said.join("  \u{b7}  "));
    }

    /// A region to take hold of: sideways moves `across`, up moves `up`. The wheel moves `up`, or
    /// `across` if there is only that.
    pub(super) fn grip(&mut self, ui: &mut Ui, id: u64, rect: Rect, across: Option<Axis>, up: Option<Axis>) -> Interaction {
        let it = ui.interact(id, rect);
        let axes = [across, up];
        if it.pressed && it.double {
            let home: Vec<(usize, f64)> = axes.iter().flatten().map(|a| (a.index, self.core.params.def(a.index).default)).collect();
            self.core.params_set(&home);
        } else if it.pressed {
            axes.iter().flatten().for_each(|a| self.core.param_edit(a.index, Edit::Begin));
            let at = axes.map(|a| a.map_or(0.0, |a| a.shown(self.core.params.normalized(a.index))));
            self.drag = Some(Drag { id, at });
        }
        if let Some(mut drag) = self.drag.take_if(|d| d.id == id) {
            let fine = if ui.input.shift { 0.1 } else { 1.0 };
            for (n, by) in [it.delta.x, -it.delta.y].into_iter().enumerate() {
                let Some(axis) = axes[n].filter(|_| by != 0.0) else { continue };
                drag.at[n] = (drag.at[n] + f64::from(by * fine * axis.per_px)).clamp(0.0, 1.0);
                let def = self.core.params.def(axis.index);
                let value = def.from_normalized(axis.real(drag.at[n]));
                if value != self.core.params.get(axis.index) {
                    self.core.param_edit(axis.index, Edit::Value(value));
                }
            }
            if it.released {
                axes.iter().flatten().for_each(|a| self.core.param_edit(a.index, Edit::End));
            } else {
                self.drag = Some(drag);
            }
        } else if let (true, Some(axis)) = (it.hovered && ui.input.wheel.y != 0.0, up.or(across)) {
            let to = notch(self.core.params.normalized(axis.index), ui.input.wheel.y, steps(axis.index), ui.input.shift);
            self.core.param_set(axis.index, self.core.params.def(axis.index).from_normalized(to));
        }
        if it.hovered || it.held {
            ui.set_cursor(match (across, up) {
                (Some(_), Some(_)) => MouseCursor::Move,
                (Some(_), None) => MouseCursor::EwResize,
                _ => MouseCursor::NsResize,
            });
            self.explain(&axes);
        }
        it
    }

    /// A number with a label over it, dragged up and down.
    pub(super) fn number(&mut self, ui: &mut Ui, index: usize, rect: Rect, label: &str) {
        let it = self.grip(ui, param_id(index), rect, None, Some(Axis::new(index, 220.0)));
        let t = ui.theme;
        let lit = it.hovered || it.held;
        look::plate(ui, rect, lit);
        let mut inner = rect.inset_xy(4.0, 2.0);
        let head = inner.take_top(inner.h * 0.44);
        ui.p.text_in(head, label, Text::new(9.0, t.text_faint).align(Align::Center));
        let text = self.words(index);
        look::text_in(&mut ui.p, inner, &text, Text::new(11.0, if lit { Color::WHITE } else { t.text }).align(Align::Center));
    }

    /// A slider with its name in it, filled from the middle if it goes both ways.
    pub(super) fn slider(&mut self, ui: &mut Ui, index: usize, rect: Rect, label: &str, color: Color) {
        let it = self.grip(ui, param_id(index), rect, Some(Axis::new(index, rect.w)), None);
        let t = ui.theme;
        let lit = it.hovered || it.held;
        look::plate(ui, rect, lit);
        let spec = &TABLE[index].spec;
        let zero = if spec.min < 0.0 && spec.max > 0.0 { spec.to_normalized(0.0) } else { 0.0 };
        let (a, b) = (zero.min(self.position(index)), zero.max(self.position(index)));
        let bar = Rect::new(rect.x + a * rect.w, rect.y, (b - a) * rect.w, rect.h);
        ui.p.clipped(bar, |p| p.rrect(rect, t.radius - 1.0, color.alpha(if lit { 0.5 } else { 0.34 })));
        let edge = (rect.x + self.position(index) * rect.w).clamp(rect.x + 1.0, rect.right() - 1.0);
        // Above and under the words, not through them.
        let tick = (0.5 * rect.h - 5.5).max(2.0);
        ui.p.rect(Rect::new(edge - 1.0, rect.y + 1.0, 2.0, tick), color);
        ui.p.rect(Rect::new(edge - 1.0, rect.bottom() - 1.0 - tick, 2.0, tick), color);
        let inner = rect.inset_xy(6.0, 0.0);
        let value = self.words(index);
        let (name, style) = (Text::new(10.5, t.text_dim), Text::new(10.5, t.text).align(Align::Right));
        let w = ui.p.text_width(&value, style);
        let fits = label.is_empty() || ui.p.text_width(label, name) + w + 8.0 <= inner.w;
        if fits || lit {
            ui.p.text_in(inner, &value, style);
        }
        let room = Rect { w: if lit { inner.w - w - 4.0 } else { inner.w }, ..inner };
        look::text_in(&mut ui.p, room, label, name);
    }

    /// A list: click for the menu, wheel for the next.
    pub(super) fn choice(&mut self, ui: &mut Ui, index: usize, rect: Rect, color: Option<Color>) {
        let Shape::Choice(labels) = TABLE[index].spec.shape else { return };
        let current = self.get(index) as usize;
        let id = param_id(index);
        let it = ui.interact(id, rect);
        look::plate(ui, rect, it.hovered || it.held);
        let style = Text::new(10.5, color.unwrap_or(ui.theme.text));
        look::text_in(&mut ui.p, Rect::new(rect.x + 6.0, rect.y, rect.w - 18.0, rect.h), labels.get(current).copied().unwrap_or(""), style);
        look::chevron(&mut ui.p, Pos::new(rect.right() - 8.0, rect.center().y), if it.hovered { ui.theme.text } else { ui.theme.text_faint });
        if it.clicked {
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
        if it.hovered {
            ui.set_cursor(MouseCursor::Hand);
        }
        self.say(ui, rect, index);
    }

    /// All the choices side by side, named by `labels`, each as wide as its name asks for.
    pub(super) fn segments(&mut self, ui: &mut Ui, index: usize, rect: Rect, labels: &[&str], color: Color) {
        const BETWEEN: f32 = 2.0;
        let current = self.get(index) as usize;
        let widths: Vec<f32> = labels.iter().map(|l| ui.p.text_width(l, Text::new(11.0, Color::WHITE).bold())).collect();
        let spare = rect.w - widths.iter().sum::<f32>() - BETWEEN * (labels.len() - 1) as f32;
        let mut rest = rect;
        for (i, label) in labels.iter().enumerate() {
            let cell = rest.take_left(widths[i] + spare / labels.len() as f32);
            rest.take_left(BETWEEN);
            if look::button(ui, Ui::id_n(param_id(index), i + 1), cell, label, (i == current).then_some(color)) && i != current {
                self.core.param_set(index, i as f64);
            }
        }
        self.say(ui, rect, index);
    }

    /// A switch that is a button.
    pub(super) fn switch(&mut self, ui: &mut Ui, index: usize, rect: Rect, label: &str, color: Color) {
        let on = self.is_on(index);
        if look::button(ui, param_id(index), rect, label, on.then_some(color)) {
            self.core.param_set(index, if on { 0.0 } else { 1.0 });
        }
        self.say(ui, rect, index);
    }

    /// Explains parameter `index` while the pointer is over `rect`.
    pub(super) fn say(&mut self, ui: &Ui, rect: Rect, index: usize) {
        if ui.hovers(rect) {
            self.hint = format!("{}  {}  \u{b7}  {}", TABLE[index].spec.name, self.words(index), TABLE[index].spec.hint);
        }
    }

    /// The panel of a part of the sound, with its name; returns what is left of it.
    pub(super) fn card(&mut self, ui: &mut Ui, rect: Rect, name: &str, color: Color) -> Rect {
        ui.panel(rect);
        let mut inner = rect.inset_xy(8.0, 6.0);
        let head = inner.take_top(14.0);
        ui.p.circle(Pos::new(head.x + 3.5, head.center().y), 3.0, color);
        ui.p.text_in(Rect::new(head.x + 11.0, head.y, head.w - 11.0, head.h), name, Text::new(10.5, ui.theme.text_dim).bold());
        inner.take_top(4.0);
        inner
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bowed_axis_goes_there_and_back() {
        let axis = Axis::bowed(0, 100.0);
        for n in [0.0, 0.1, 0.45, 0.5, 0.55, 0.9, 1.0] {
            assert!((axis.real(axis.shown(n)) - n).abs() < 1e-12);
        }
        assert!(axis.shown(0.6) > 0.7, "more room around the middle");
    }

    #[test]
    fn a_notch_of_the_wheel_is_one_step_or_a_fiftieth() {
        assert!((notch(0.5, 1.0, 0, false) - 0.52).abs() < 1e-9);
        assert!((notch(0.5, 0.3, 8, false) - 0.625).abs() < 1e-9, "a touchpad's small notch too");
        assert_eq!(notch(1.0, 1.0, 8, false), 1.0);
    }
}
