//! Small controls the parts of the window share.

use super::Editor;
use layers_engine::Layer;
use plugin_kit::Edit;
use ui_kit::{Align, Color, MouseCursor, Rect, Slide, Text, Ui};

/// The bar in the hand: how far it stands, before rounding.
#[derive(Default)]
pub(super) struct Grab {
    at: f64,
}

/// Each layer has its colour, in the list and on the keys.
pub(super) fn color(layer: usize) -> Color {
    const HUES: [u32; 8] = [0xf2a541, 0x4fc1b0, 0xe36a5c, 0x7fa7e8, 0xb9cc5a, 0xc98be0, 0xe9d27a, 0x62c46b];
    let c = Color::hex(HUES[layer % HUES.len()]);
    if layer < HUES.len() {
        c
    } else {
        c.mix(Color::WHITE, 0.4)
    }
}

/// How a [`bar`] looks.
pub(super) struct Look<'a> {
    pub label: &'a str,
    pub text: &'a str,
    /// Filled from the middle.
    pub bipolar: bool,
}

/// A value written on a bar as long as it is high: drag it sideways (Shift for fine), wheel to nudge,
/// double-click for the default.
pub(super) fn bar(ui: &mut Ui, grab: &mut Grab, id: u64, r: Rect, value: f64, default: f64, look: Look) -> Slide {
    let it = ui.interact(id, r);
    let theme = ui.theme;
    let mut slide = Slide { began: it.pressed, ended: it.released, value: None };
    if it.pressed {
        grab.at = value;
        slide.value = it.double.then_some(default);
        grab.at = slide.value.unwrap_or(value);
    } else if it.held && it.delta.x != 0.0 {
        grab.at = (grab.at + f64::from(it.delta.x / r.w) * if ui.input.shift { 0.1 } else { 1.0 }).clamp(0.0, 1.0);
        slide.value = Some(grab.at);
    } else if it.hovered && ui.input.wheel.y != 0.0 && !it.held {
        let nudge = if ui.input.shift { 0.002 } else { 0.02 };
        slide = Slide { began: true, ended: true, value: Some((value + nudge * f64::from(ui.input.wheel.y.signum())).clamp(0.0, 1.0)) };
    }
    if it.hovered || it.held {
        ui.set_cursor(MouseCursor::EwResize);
    }
    let shown = slide.value.unwrap_or(value).clamp(0.0, 1.0) as f32;
    let (from, to) = if look.bipolar { (shown.min(0.5), shown.max(0.5)) } else { (0.0, shown) };
    ui.p.rrect(r, 3.0, if it.hovered || it.held { theme.control_hover } else { theme.control });
    ui.p.rect(Rect::new(r.x + r.w * from, r.bottom() - 3.0, (r.w * (to - from)).max(1.0), 3.0), theme.accent);
    let inner = r.inset_xy(6.0, 0.0);
    ui.p.text_in(inner, look.label, ui.dim_style());
    ui.p.text_in(inner, look.text, Text::new(theme.font_small, theme.text).align(Align::Right));
    slide
}

/// A number of a layer: how it is shown and where it is.
pub(super) struct Field {
    pub label: &'static str,
    pub range: [f32; 2],
    pub default: f32,
    /// Moves in whole steps.
    pub whole: bool,
    /// In equal ratios rather than equal steps.
    pub log: bool,
    pub get: fn(&Layer) -> f32,
    pub set: fn(&mut Layer, f32),
    pub text: fn(f32) -> String,
}

impl Field {
    pub(super) const PLAIN: Self = Self {
        label: "",
        range: [0.0, 1.0],
        default: 0.0,
        whole: false,
        log: false,
        get: |_| 0.0,
        set: |_, _| {},
        text: |v| format!("{:.0} %", v * 100.0),
    };

    fn at(&self, v: f32) -> f64 {
        let [lo, hi] = self.range.map(f64::from);
        let v = f64::from(v);
        if self.log {
            (v / lo).ln() / (hi / lo).ln()
        } else {
            (v - lo) / (hi - lo)
        }
    }

    fn value(&self, at: f64) -> f32 {
        let [lo, hi] = self.range.map(f64::from);
        let v = if self.log { lo * (hi / lo).powf(at) } else { lo + (hi - lo) * at };
        (if self.whole { v.round() } else { v }) as f32
    }
}

impl Editor {
    /// A bar for a parameter.
    pub(super) fn param_bar(&mut self, ui: &mut Ui, r: Rect, index: usize, label: &str) {
        let p = &self.core.params;
        let def = p.def(index);
        let look = Look { label, text: &def.text(p.get(index)), bipolar: def.min < 0.0 && def.min == -def.max };
        let id = Ui::id_n(Ui::id("param"), index);
        let slide = bar(ui, &mut self.grab, id, r, p.normalized(index), def.to_normalized(def.default), look);
        if slide.began {
            self.core.param_edit(index, Edit::Begin);
        }
        if let Some(v) = slide.value {
            self.core.param_edit(index, Edit::Value(def.sanitize(def.from_normalized(v))));
        }
        if slide.ended {
            self.core.param_edit(index, Edit::End);
        }
    }

    /// A menu for a parameter that is a choice.
    pub(super) fn param_menu(&mut self, ui: &mut Ui, r: Rect, index: usize) {
        let p = &self.core.params;
        let def = p.def(index);
        let items: Vec<String> = (0..=(def.max - def.min) as usize).map(|i| def.text(def.min + i as f64)).collect();
        let items: Vec<&str> = items.iter().map(String::as_str).collect();
        let id = Ui::id_n(Ui::id("param"), index);
        if let Some(i) = ui.dropdown(id, r, &items, (p.get(index) - def.min) as usize) {
            self.core.param_set(index, def.min + i as f64);
        }
    }

    /// A bar for a number of layer `index`.
    pub(super) fn field(&mut self, ui: &mut Ui, r: Rect, index: usize, layer: &Layer, field: &Field) {
        let value = (field.get)(layer);
        let look = Look { label: field.label, text: &(field.text)(value), bipolar: field.range[0] == -field.range[1] };
        let id = Ui::id(field.label) ^ 0x5a5a;
        let slide = bar(ui, &mut self.grab, id, r, field.at(value), field.at(field.default), look);
        if slide.began {
            self.core.begin_gesture();
        }
        if let Some(v) = slide.value {
            self.core.edit_layer(index, |l| (field.set)(l, field.value(v)));
        }
        if slide.ended {
            self.core.end_gesture();
        }
    }

    /// A menu for a choice of layer `index`.
    pub(super) fn choice<T: Copy + PartialEq>(
        &mut self,
        ui: &mut Ui,
        r: Rect,
        index: usize,
        now: T,
        all: &[(T, &str)],
        set: impl FnOnce(&mut Layer, T),
    ) {
        let items: Vec<&str> = all.iter().map(|a| a.1).collect();
        // One menu per choice: its first item tells them apart.
        let id = Ui::id(items[0]) ^ 0xa5a5;
        if let Some(i) = ui.dropdown(id, r, &items, all.iter().position(|a| a.0 == now).unwrap_or(0)) {
            self.core.edit_layer(index, |l| set(l, all[i].0));
        }
    }

    /// Whether a part of the instrument is this layer's own or shared by all: true when clicked.
    pub(super) fn own_switch(&mut self, ui: &mut Ui, r: Rect, name: &str, own: bool) -> bool {
        let label = if own { "This layer" } else { "All layers" };
        ui.button_ex(Ui::id(name) ^ 0x77, r, label, own, ui.theme.accent2)
    }
}
