//! Buttons, and controls for things that are no parameters.

use super::{chevron, text_in};
use ui_kit::{Align, Color, MouseCursor, Painter, Pos, Rect, Slide, Text, Ui};

/// The ground of a small control.
fn plate(ui: &mut Ui, rect: Rect, lit: bool) {
    let t = ui.theme;
    ui.p.rrect(rect, t.radius - 2.0, if lit { t.control_hover } else { t.control });
}

/// A compact box showing the current choice after a faint word saying what it is, with an arrow.
/// True when clicked.
pub fn select_box(ui: &mut Ui, id: u64, rect: Rect, what: &str, text: &str, live: bool) -> bool {
    let it = ui.interact(id, rect);
    plate(ui, rect, it.hovered || it.held);
    let t = ui.theme;
    let mut room = Rect::new(rect.x + 8.0, rect.y, rect.w - 23.0, rect.h);
    if !what.is_empty() {
        let style = Text::new(10.0, t.text_dim);
        let w = ui.p.text_width(what, style);
        ui.p.text_in(room.take_left(w + 5.0), what, style);
    }
    text_in(&mut ui.p, room, text, Text::new(11.5, if live { t.text } else { t.text_dim }));
    let color = if it.hovered { t.text } else { t.text_dim };
    chevron(&mut ui.p, Pos::new(rect.right() - 10.0, rect.y + rect.h * 0.5), color);
    if it.hovered {
        ui.set_cursor(MouseCursor::Hand);
    }
    it.clicked
}

/// A small button with text. `on` lights it in the accent colour. True when clicked.
pub fn small_button(ui: &mut Ui, id: u64, rect: Rect, text: &str, on: bool) -> bool {
    let it = ui.interact(id, rect);
    let t = ui.theme;
    if on {
        ui.p.rrect(rect, t.radius - 2.0, if it.hovered { t.accent.mix(Color::WHITE, 0.2) } else { t.accent });
    } else {
        plate(ui, rect, it.hovered || it.held);
    }
    let mut style = Text::new(11.5, if on { t.bg } else { t.text }).align(Align::Center);
    style.bold = on;
    ui.p.text_in(rect, text, style);
    if it.hovered {
        ui.set_cursor(MouseCursor::Hand);
    }
    it.clicked
}

/// A sign that can be clicked, without a ground of its own until the pointer is over it. Dim and dead
/// when not `live`.
pub fn sign_button(ui: &mut Ui, id: u64, rect: Rect, live: bool, sign: impl FnOnce(&mut Painter, Pos, Color)) -> bool {
    let it = ui.interact(id, rect);
    let lit = live && (it.hovered || it.held);
    if lit {
        ui.p.rrect(rect, ui.theme.radius - 2.0, ui.theme.control);
        ui.set_cursor(MouseCursor::Hand);
    }
    let color = if !live { ui.theme.text_dim.alpha(0.4) } else if lit { ui.theme.text } else { ui.theme.text_dim };
    sign(&mut ui.p, rect.center(), color);
    live && it.clicked
}

/// One of a few, side by side. The one clicked, if it is another.
pub fn segments(ui: &mut Ui, id: u64, rect: Rect, labels: &[&str], chosen: Option<usize>, live: bool) -> Option<usize> {
    let t = ui.theme;
    let radius = (0.5 * rect.h).min(t.radius - 2.0);
    ui.p.rrect(rect, radius, t.well);
    ui.p.rrect_stroke(rect, radius, 1.0, t.border);
    let mut picked = None;
    for (i, label) in labels.iter().enumerate() {
        let cell = rect.column(i, labels.len(), 0.0);
        let it = ui.interact(Ui::id_n(id, i), cell);
        let on = chosen == Some(i);
        if on {
            ui.p.rrect(cell, radius, if live { t.accent } else { t.accent.mix(t.panel, 0.6) });
        } else if it.hovered {
            ui.p.rrect(cell, radius, t.control);
        }
        let mut style = Text::new(11.0, if on { t.bg } else if it.hovered { t.text } else { t.text_dim }).align(Align::Center);
        style.bold = on;
        text_in(&mut ui.p, cell.inset_xy(3.0, 0.0), label, style);
        if it.hovered {
            ui.set_cursor(MouseCursor::Hand);
        }
        if it.clicked && !on {
            picked = Some(i);
        }
    }
    picked
}

/// Height of a slider with its word.
pub const SLIDER: f32 = 27.0;

/// A word, a value and a bar under them, as every slider looks. The bar is returned: its width is how
/// far the pointer goes from one end to the other.
pub fn slider_face(ui: &mut Ui, rect: Rect, label: &str, value: &str, from: f32, to: f32, live: bool, hot: bool) -> Rect {
    let t = ui.theme;
    let mut words = Rect::new(rect.x, rect.y, rect.w, 16.0);
    let style = Text::new(11.5, if live { t.text } else { t.text_dim }).align(Align::Right);
    let w = (ui.p.text_width(value, style) + 1.0).min(rect.w);
    ui.p.text_in(words.take_right(w), value, style);
    words.take_right(6.0);
    text_in(&mut ui.p, words, label, Text::new(11.5, if hot { t.text } else { t.text_dim }));
    let bar = Rect::new(rect.x, rect.y + 20.0, rect.w, 5.0);
    let color = if live { t.accent } else { t.accent.mix(t.panel, 0.6) };
    super::bar(ui, bar, from, to, if hot { color.mix(Color::WHITE, 0.25) } else { color });
    if hot {
        ui.p.circle(Pos::new(bar.x + to.clamp(0.0, 1.0) * bar.w, bar.center().y), 5.0, t.text);
    }
    bar
}

/// A slider for something that is no parameter, 0..=1, with the same gestures but for typing: a drag
/// from wherever it is taken, with Shift for a fine one, the wheel, a double click for `default`.
pub fn slider(ui: &mut Ui, id: u64, rect: Rect, label: &str, text: &str, at: f64, default: f64) -> Slide {
    let it = ui.interact(id, rect);
    let bar = slider_face(ui, rect, label, text, 0.0, at as f32, true, it.hovered || it.held);
    let fine = if ui.input.shift { 0.1 } else { 1.0 };
    let mut out = Slide { began: it.pressed, ended: it.released, value: None };
    if it.pressed && it.double {
        out.value = Some(default);
    } else if it.held && it.delta.x != 0.0 {
        out.value = Some((at + f64::from(it.delta.x / bar.w.max(1.0) * fine)).clamp(0.0, 1.0));
    } else if it.hovered && !it.held && ui.input.wheel.y != 0.0 {
        out.value = Some((at + f64::from(ui.input.wheel.y * 0.02 * fine)).clamp(0.0, 1.0));
    }
    if it.hovered || it.held {
        ui.set_cursor(MouseCursor::EwResize);
    }
    out
}
