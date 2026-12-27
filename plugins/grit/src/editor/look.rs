//! Drawing and controls the parts of the window share.

use super::Editor;
use crate::params;
use grit_engine::Model;
use plugin_kit::Edit;
use ui_kit::{Align, Color, MouseCursor, Pos, Rect, Text, Ui};

/// Text on a lit surface.
pub const INK: Color = Color::hex(0x14161b);

/// Each machine has a colour, which its pictures are drawn in.
pub fn color(model: Model) -> Color {
    match model {
        Model::Rack12 => Color::hex(0xff8a4a),
        Model::Drum12 => Color::hex(0xf2c14e),
        Model::Micro8 => Color::hex(0x7fb4ff),
        Model::Keys8 => Color::hex(0x6fd6a4),
    }
}

/// A rate or corner in few characters: "850 Hz", "8.29 kHz", "22.0 kHz".
pub fn hertz(hz: f64) -> String {
    match hz {
        hz if hz < 1_000.0 => format!("{hz:.0} Hz"),
        hz if hz < 10_000.0 => format!("{:.2} kHz", hz / 1_000.0),
        hz => format!("{:.1} kHz", hz / 1_000.0),
    }
}

/// Dashes from `a` to `b`, straight down.
pub fn dashes(ui: &mut Ui, x: f32, (a, b): (f32, f32), color: Color) {
    let mut y = a;
    while y < b {
        ui.p.vline(x, y, (y + 4.0).min(b), color);
        y += 7.0;
    }
}

/// A small label on a dark ground, for over a picture. Kept within `within`.
pub fn tag(ui: &mut Ui, at: Pos, text: &str, color: Color, within: Rect) {
    let style = Text::new(ui.theme.font_small, color);
    let w = ui.p.text_width(text, style) + 10.0;
    let x = (at.x - w * 0.5).min(within.right() - w - 2.0).max(within.x + 2.0);
    let rect = Rect::new(x, at.y - 8.0, w, 16.0);
    ui.p.rrect(rect, 4.0, ui.theme.well.alpha(0.85));
    ui.p.text_in(rect, text, style.align(Align::Center));
}

/// What is being dragged in a picture.
#[derive(Clone, Copy, Debug)]
pub struct Drag {
    id: u64,
    /// Which way it went first: 0 sideways, 1 up and down. It stays with that.
    axis: Option<usize>,
    /// Where that parameter was, 0..1.
    from: f64,
}

/// A parameter that a drag moves.
#[derive(Clone, Copy, Debug)]
pub struct Pull {
    pub index: usize,
    /// Movement in pixels, right or up, for the whole range; negative for the other way round.
    pub reach: f32,
    /// Steps it falls into unless Shift is held; 0 for none.
    pub snap: f64,
}

impl Editor {
    /// A flat bar with a name, a value and as much of it filled: drag sideways, wheel, double-click for
    /// the default.
    pub(super) fn bar(&mut self, ui: &mut Ui, index: usize, rect: Rect, color: Color) {
        let t = ui.theme;
        let def = self.core.params.def(index);
        let id = Ui::id_n(Ui::id("param"), index);
        let it = ui.interact(id, rect);
        let now = self.core.params.normalized(index);
        if it.pressed {
            self.core.param_edit(index, Edit::Begin);
            self.bar_from = now;
        }
        if it.double {
            self.core.param_edit(index, Edit::Value(def.default));
            self.bar_from = def.to_normalized(def.default);
        } else if it.held && it.delta.x != 0.0 {
            let slow = if ui.input.shift { 0.1 } else { 1.0 };
            self.bar_from = (self.bar_from + f64::from(it.delta.x / rect.w) * slow).clamp(0.0, 1.0);
            self.core.param_edit(index, Edit::Value(def.from_normalized(self.bar_from)));
        } else if it.hovered && !it.held && ui.input.wheel.y != 0.0 {
            let step = if ui.input.shift { 0.002 } else { 0.02 };
            self.core.param_set(index, def.from_normalized((now + f64::from(ui.input.wheel.y) * step).clamp(0.0, 1.0)));
        }
        if it.released {
            self.core.param_edit(index, Edit::End);
        }
        let lit = it.hovered || it.held;
        if lit {
            ui.set_cursor(MouseCursor::EwResize);
        }
        let at = self.core.params.normalized(index) as f32;
        // From the middle where zero is in it.
        let zero = if def.min < 0.0 && def.max > 0.0 && index != params::LEVEL { def.to_normalized(0.0) as f32 } else { 0.0 };
        ui.p.rrect(rect, 4.0, if lit { t.control_hover } else { t.control });
        let (a, b) = (zero.min(at), zero.max(at));
        if b > a {
            ui.p.rrect(Rect::new(rect.x + a * rect.w, rect.y, ((b - a) * rect.w).max(2.0), rect.h), 4.0, color.alpha(if lit { 0.5 } else { 0.36 }));
        }
        ui.p.rect(Rect::new((rect.x + at * rect.w).min(rect.right() - 2.0), rect.y, 2.0, rect.h), color);
        let inner = rect.inset_xy(8.0, 0.0);
        ui.p.text_in(inner, def.name, Text::new(t.font_small, if lit { t.text } else { t.text_dim }));
        ui.p.text_in(inner, &def.text(self.core.params.get(index)), Text::new(t.font_small, t.text).align(Align::Right));
        self.hover(ui, rect, super::param_hint(index));
    }

    pub(super) fn switch(&mut self, ui: &mut Ui, index: usize, rect: Rect, color: Color) {
        let on = self.core.params.get(index) >= 0.5;
        if ui.toggle(Ui::id_n(Ui::id("param"), index), rect, self.core.params.def(index).name, on, color) {
            self.core.param_set(index, if on { 0.0 } else { 1.0 });
        }
        self.hover(ui, rect, super::param_hint(index));
    }

    /// Lets a picture be dragged: sideways for one parameter, up and down for another. Returns whether it
    /// is hovered or held, and which way it is dragged.
    pub(super) fn pull(&mut self, ui: &mut Ui, id: u64, rect: Rect, pulls: [Option<Pull>; 2]) -> (bool, Option<usize>) {
        let it = ui.interact(id, rect);
        if it.pressed {
            self.drag = Some(Drag { id, axis: None, from: 0.0 });
            if it.double {
                for pull in pulls.into_iter().flatten() {
                    self.back_to_default(pull.index);
                }
            }
        }
        let Some(mut drag) = self.drag.filter(|drag| drag.id == id) else { return (it.hovered, None) };
        let moved = [it.from_press.x, -it.from_press.y];
        if drag.axis.is_none() && moved[0].abs().max(moved[1].abs()) > 3.0 {
            let axis = usize::from(moved[1].abs() > moved[0].abs());
            // The other way round if only that one leads anywhere.
            let axis = if pulls[axis].is_some() { axis } else { 1 - axis };
            if let Some(pull) = pulls[axis] {
                self.take_over(pull.index);
                self.core.param_edit(pull.index, Edit::Begin);
                drag.axis = Some(axis);
                drag.from = self.core.params.normalized(pull.index);
            }
        }
        if let Some((axis, pull)) = drag.axis.and_then(|axis| Some((axis, pulls[axis]?))) {
            if it.delta != Pos::default() {
                let slow = if ui.input.shift { 0.1 } else { 1.0 };
                let to = (drag.from + f64::from(moved[axis] / pull.reach) * slow).clamp(0.0, 1.0);
                let mut value = self.core.params.def(pull.index).from_normalized(to);
                if pull.snap > 0.0 && !ui.input.shift {
                    value = (value / pull.snap).round() * pull.snap;
                }
                if value != self.core.params.get(pull.index) {
                    self.core.param_edit(pull.index, Edit::Value(value));
                }
            }
            if it.released {
                self.core.param_edit(pull.index, Edit::End);
            }
        }
        self.drag = if it.released { None } else { Some(drag) };
        (it.hovered || it.held, drag.axis)
    }

    /// Before a parameter is dragged that the machine decides so far: it begins where the machine has it.
    fn take_over(&mut self, index: usize) {
        let core = &self.core;
        let s = core.settings();
        if index == params::RATE && s.rate.is_none() {
            core.param_set(params::RATE, s.machine_rate());
            core.param_set(params::OWN_RATE, 1.0);
        }
        if index == params::CUTOFF && !matches!(s.filter, grit_engine::Filter::Own(..)) {
            let (slope, corner) = s.output_filter().unwrap_or((grit_engine::filter::Slope::Db24, params::DEFS[params::CUTOFF].max));
            let place = grit_engine::filter::Slope::ALL.iter().position(|x| *x == slope).unwrap_or(2);
            core.param_set(params::CUTOFF, corner);
            core.param_set(params::FILTER, (place + 2) as f64);
        }
    }

    /// A double click: the machine decides again, or the default.
    fn back_to_default(&mut self, index: usize) {
        match index {
            params::RATE => self.core.param_set(params::OWN_RATE, 0.0),
            params::CUTOFF => self.core.param_set(params::FILTER, 0.0),
            _ => self.core.param_set(index, self.core.params.def(index).default),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frequencies_are_short() {
        assert_eq!((hertz(850.0), hertz(8_287.0), hertz(22_050.0)), ("850 Hz".into(), "8.29 kHz".into(), "22.1 kHz".into()));
    }
}
