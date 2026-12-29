//! The selected pad's own controls, under the pads: its name, what it does with the sum of its
//! layers (knobs), and how it is voiced and routed (selectors).

use super::colors::pad_color;
use super::controls::{fit, select_box, Look, CELL_H};
use super::pads::PAD_NAME;
use super::{pad_code, Editor, BANK_NAMES};
use crate::doc::MAX_NAME;
use pads_engine::{pad_index, BANK_PADS, PADS, PAD_SPECS, VOICE_MODES};
use std::sync::Arc;
use ui_kit::{Align, MenuItem, Rect, Text, Ui};

/// Height the controls need.
pub const HEIGHT: f32 = 176.0;
const ROW_H: f32 = 26.0;
const SELECT_H: f32 = 24.0;

/// The knobs, by pad parameter key, with their short labels.
const KNOBS: [(&str, &str); 8] =
    [("level", "Level"), ("pan", "Pan"), ("tune", "Tune"), ("decay", "Decay"), ("drive", "Drive"), ("tone", "Tone"), ("send", "Room"), ("vel_curve", "Velo")];

/// The selectors, by pad parameter key, with their labels, in two rows of three.
const SELECTORS: [(&str, &str); 5] = [("voices", "Voices"), ("cut", "Cut"), ("cut_by", "Cut by"), ("output", "Output"), ("link", "Link")];

/// What a selector shows for `value`: "–" for no choke group or link, outputs by name, a linked
/// pad by its code and label.
pub fn selector_text(key: &str, value: f32, label_of: impl Fn(usize) -> String) -> String {
    let n = value.max(0.0) as usize;
    match key {
        "voices" => VOICE_MODES.get(n).copied().unwrap_or("?").to_owned(),
        "cut" | "cut_by" | "link" if n == 0 => "\u{2013}".to_owned(),
        "cut" | "cut_by" => format!("Group {n}"),
        "output" => crate::OUTPUT_NAMES.get(n.saturating_sub(1)).copied().unwrap_or("?").to_owned(),
        "link" => format!("{} {}", pad_code(n - 1), label_of(n - 1)),
        _ => String::new(),
    }
}

/// The hint of an output that the host has chosen.
const SENT: &str = "* The host has chosen this output over the one of the kit. Choosing here takes that back.";

impl Editor {
    pub(super) fn pad_strip(&mut self, ui: &mut Ui, area: Rect) {
        let t = ui.theme;
        let doc = Arc::clone(&self.doc);
        let pad = self.selected();
        let p = &doc.pads[pad];
        debug_assert!(area.h >= HEIGHT - 0.5, "the pad's controls need {HEIGHT} px");
        ui.panel(area);
        let mut inner = area.inset(10.0);

        // Name row: colour, pad and key, the name, how many layers.
        let mut row = inner.take_top(ROW_H);
        let chip = row.take_left(12.0).centered(10.0, 10.0);
        ui.p.rrect(chip, 3.0, pad_color(p).unwrap_or(t.control_hover));
        row.take_left(6.0);
        let key = doc.key_of(pad).map(dsp_kit::spec::note_name).unwrap_or_default();
        let code = format!("{} \u{b7} {key}", pad_code(pad));
        let code_style = Text::new(t.font_small, t.text_dim).bold();
        let code_w = ui.p.text_width(&code, code_style);
        ui.p.text_in(row.take_left(code_w + 10.0), &code, code_style);
        let count = row.take_right(70.0);
        let layers = p.layer_count();
        let count_text = match layers {
            0 => "empty".to_owned(),
            1 => "1 layer".to_owned(),
            n => format!("{n} layers"),
        };
        ui.p.text_in(count, &count_text, Text::new(t.font_small, t.text_faint).align(Align::Right));
        row.take_right(8.0);
        let field = row;
        let mut name = p.name.clone();
        let committed = ui.text_field(Ui::id(PAD_NAME), field, &mut name, MAX_NAME);
        if name != p.name {
            self.begin_gesture();
            self.core.edit(|d| d.rename_pad(pad, &name));
        }
        if committed {
            self.end_gesture();
        }
        if p.name.is_empty() && name.is_empty() && !ui.editing_text() {
            let placeholder = fit(&ui.p, &doc.label(pad), Text::new(t.font, t.text_faint), field.w - 16.0);
            ui.p.text_in(field.inset_xy(8.0, 0.0), &placeholder, Text::new(t.font, t.text_faint));
        }
        self.hover(ui, field, "The pad's name, shown on the pad and in the host's piano roll. Without one, the pad shows what it plays.");
        inner.take_top(8.0);

        // Knobs.
        let knobs = inner.take_top(CELL_H);
        let color = pad_color(p).unwrap_or(t.text_dim);
        let cell_w = knobs.w / KNOBS.len() as f32;
        for (i, (key, label)) in KNOBS.iter().enumerate() {
            let Some(index) = pad_index(key) else { continue };
            let spec = &PAD_SPECS[index];
            let cell = Rect::new(knobs.x + i as f32 * cell_w, knobs.y, cell_w, CELL_H);
            let change = self.knobs.spec(ui, Ui::id_n(Ui::id("pad-param"), index), cell, spec, p.values[index], Look { label, value_text: None, color });
            self.apply(change, |d, v| {
                d.pads[pad].values[index] = PAD_SPECS[index].sanitize(v);
            });
            self.hover(ui, cell, spec.hint);
        }
        inner.take_top(8.0);

        // Selectors.
        let cell_w = (inner.w - 20.0) / 3.0;
        for (i, (key, label)) in SELECTORS.iter().enumerate() {
            let Some(index) = pad_index(key) else { continue };
            let (r, c) = (i / 3, i % 3);
            let mut cell = Rect::new(inner.x + c as f32 * (cell_w + 10.0), inner.y + r as f32 * (SELECT_H + 4.0), cell_w, SELECT_H);
            let whole = cell;
            ui.p.text_in(cell.take_left(46.0), label, Text::new(t.font_small, t.text_dim));
            let value = p.values[index];
            // The host may send the pads of bank A somewhere else than the kit does.
            let sent = Some(crate::params::PAD_OUTPUT + pad).filter(|_| *key == "output" && pad < BANK_PADS);
            let sent = sent.map(|i| (i, self.core.params.get(i))).filter(|(_, v)| *v >= 1.0);
            let text = match sent {
                Some((_, v)) => format!("{} *", selector_text(key, v as f32, |_| String::new())),
                None => selector_text(key, value, |n| doc.label(n)),
            };
            let id = Ui::id_n(Ui::id("pad-select"), index);
            let accent = if value > 0.0 && *key != "voices" && *key != "output" { t.accent2 } else { t.text_dim };
            if select_box(ui, id, cell, &text, accent, false) {
                let spec = &PAD_SPECS[index];
                if *key == "link" {
                    ui.open_menu_tree(id, cell, link_items(pad, |n| doc.label(n)));
                } else {
                    let items = (spec.min as usize..=spec.max as usize).map(|n| selector_text(key, n as f32, |_| String::new())).collect();
                    let current = (value - spec.min).max(0.0) as usize;
                    ui.open_menu(id, cell, items, Some(current));
                }
            }
            let picked = if *key == "link" {
                ui.menu_tree_result(id).map(|path| match path.as_slice() {
                    [bank, k] => (bank * BANK_PADS + k + 1) as f32,
                    _ => 0.0,
                })
            } else {
                ui.menu_result(id).map(|i| PAD_SPECS[index].min + i as f32)
            };
            if let Some(v) = picked {
                if let Some((i, _)) = sent {
                    // What is chosen here is what is heard: the host's own choice is taken back.
                    self.core.param_edit(i, plugin_kit::Edit::Begin);
                    self.core.param_edit(i, plugin_kit::Edit::Value(0.0));
                    self.core.param_edit(i, plugin_kit::Edit::End);
                }
                self.core.edit(|d| d.pads[pad].values[index] = PAD_SPECS[index].sanitize(v));
            }
            let hint = if sent.is_some() { SENT } else { PAD_SPECS[index].hint };
            self.hover(ui, whole, hint);
        }
    }
}

/// The link menu: none, or a pad, bank by bank.
fn link_items(own: usize, label_of: impl Fn(usize) -> String) -> Vec<MenuItem> {
    let mut items = vec![MenuItem::new("None")];
    for (bank, name) in BANK_NAMES.iter().enumerate() {
        let pads = (0..BANK_PADS)
            .map(|k| {
                let pad = bank * BANK_PADS + k;
                MenuItem::new(format!("{} {}", pad_code(pad), label_of(pad))).with_disabled(pad == own)
            })
            .collect();
        items.push(MenuItem::submenu(format!("Bank {name}"), pads));
    }
    debug_assert_eq!(items.len(), 1 + PADS / BANK_PADS);
    items
}

#[cfg(test)]
mod tests {
    use super::*;
    use pads_engine::OUTPUTS;

    #[test]
    fn selectors_say_none_with_a_dash_and_name_outputs_and_pads() {
        let label = |n: usize| format!("Pad {}", n + 1);
        assert_eq!(selector_text("cut", 0.0, label), "\u{2013}");
        assert_eq!(selector_text("cut_by", 3.0, label), "Group 3");
        assert_eq!(selector_text("output", 1.0, label), "Main");
        assert_eq!(selector_text("output", OUTPUTS as f32, label), "Out 16");
        assert_eq!(selector_text("link", 0.0, label), "\u{2013}");
        assert_eq!(selector_text("link", 17.0, label), "B1 Pad 17");
        assert_eq!(selector_text("voices", 0.0, label), "Mono");
        for (key, _) in KNOBS.iter().chain(&SELECTORS) {
            assert!(pad_index(key).is_some(), "{key}");
        }
        let links = link_items(3, label);
        assert_eq!(links.len(), 5);
        assert!(links[1].children[3].disabled, "a pad cannot link to itself");
        assert_eq!(links[2].children[0].label, "B1 Pad 17");
    }

    #[test]
    fn the_pads_own_controls_fit_their_panel() {
        let needed = 20.0 + ROW_H + 8.0 + CELL_H + 8.0 + 2.0 * SELECT_H + 4.0;
        assert!(needed <= HEIGHT, "{needed}");
        // Every pad parameter has a place here, except the layer mode, which heads the layer list.
        for spec in &PAD_SPECS {
            let placed = KNOBS.iter().chain(&SELECTORS).filter(|(key, _)| *key == spec.key).count();
            assert_eq!(placed, usize::from(spec.key != "mode"), "{}", spec.key);
        }
    }
}
