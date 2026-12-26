//! The settings panel: where the pad keys sit, the pad the host can hold, the factory pads.

use super::{kind_color, Editor};
use crate::doc::{pad_at, Document, MAX_PAD_BASE};
use crate::params;
use glitch_engine::{note_name, Kind, PADS};
use ui_kit::{Key, Pos, Rect, Text, Ui};

const ROW: f32 = 40.0;
const LABEL_W: f32 = 560.0;
const CONTROL_W: f32 = 260.0;
const MAP_H: f32 = 64.0;

/// Moves the first pad key by `delta` semitones, keeping every pad on the keyboard.
fn step_base(base: u8, delta: i32) -> u8 {
    (i32::from(base) + delta).clamp(0, i32::from(MAX_PAD_BASE)) as u8
}

fn key_text(key: u8) -> String {
    format!("{} ({key})", note_name(key))
}

/// "C2 to B3" for the pad keys from `base`.
fn range_text(base: u8) -> String {
    let last = base.saturating_add(PADS as u8 - 1);
    format!("{} to {}", note_name(base), note_name(last))
}

impl Editor {
    pub(super) fn settings(&mut self, ui: &mut Ui, rect: Rect) {
        let t = ui.theme;
        ui.panel(rect);
        let mut inner = rect.inset(14.0);
        let mut bar = inner.take_top(28.0);
        ui.own_keys(&[Key::Escape]);
        if ui.button(Ui::id("settings-close"), bar.take_right(70.0), "Close") || ui.input.key(Key::Escape) {
            self.settings_open = false;
        }
        ui.p.text_in(bar, "Settings", Text::new(t.font_large, t.text).bold());
        inner.take_top(10.0);

        let mut row = |ui: &mut Ui, label: &str, description: &str| {
            let mut row = inner.take_top(ROW);
            ui.p.rect(Rect::new(row.x, row.y, row.w, 1.0), t.border.alpha(0.35));
            row.take_top(3.0);
            let mut text = row.take_left(LABEL_W);
            ui.p.text_in(text.take_top(18.0), label, Text::new(t.font, t.text));
            ui.p.text_in(text, description, Text::new(t.font_small, t.text_faint));
            row.take_left(12.0);
            row.take_left(CONTROL_W).centered(CONTROL_W, 28.0)
        };

        let base = self.doc.pad_base;
        let description = format!("{}: pads 1 to 12, then 13 to 24, one key each. Shift: an octave.", range_text(base));
        let control = row(ui, "Pad keys start at", &description);
        let dir = ui.stepper(Ui::id("pad-base"), control, &key_text(base));
        let octave = if ui.input.shift { 12 } else { 1 };
        let next = step_base(base, dir * octave);
        if next != base {
            self.doc.pad_base = next;
            self.core.edit(|d| d.pad_base = next);
        }
        self.hover(ui, control, "The key that plays pad 1. Pads 2 to 24 take the keys above it.");

        let control = row(ui, "Pad the host holds", "For hosts that cannot send notes to an effect: the Play Pad parameter holds this pad.");
        let played = self.core.params.get(params::PLAY).max(0.0) as usize;
        let text = match played {
            0 => "None".to_owned(),
            n => format!("{n} \u{b7} {}", self.doc.label(n - 1)),
        };
        let dir = ui.stepper(Ui::id("play-pad"), control, &text);
        if dir != 0 {
            let next = (played as i32 + dir).clamp(0, PADS as i32);
            self.core.param_set(params::PLAY, f64::from(next));
        }
        self.hover(ui, control, super::param_hint(params::PLAY));

        let control = row(ui, "Factory pads", "All 24 pads as they came: tricks, settings and names. The keys stay where they are.");
        let label = if self.restore_armed { "Click again to restore" } else { "Restore the factory pads" };
        let clicked = ui.button_ex(Ui::id("settings-factory"), control, label, self.restore_armed, t.danger);
        if clicked && self.restore_armed {
            self.core.edit(|d| d.pads = Document::default().pads);
            self.restore_armed = false;
        } else if clicked {
            self.restore_armed = true;
        } else if ui.input.pressed && !control.contains(ui.input.mouse) {
            self.restore_armed = false;
        }
        self.hover(ui, control, "Replaces every pad with the factory one. Click twice: it cannot be undone.");

        let mut map = inner.take_top(MAP_H + 20.0);
        map.take_top(20.0);
        self.keyboard_map(ui, map);
    }

    /// All 128 keys, the pad keys in their trick's colour, with a legend.
    fn keyboard_map(&mut self, ui: &mut Ui, rect: Rect) {
        let t = ui.theme;
        let mut area = rect;
        let mut legend = area.take_top(16.0);
        let label = Text::new(t.font_small, t.text_faint);
        let title = "The whole keyboard";
        let title_w = ui.p.text_width(title, label.bold());
        ui.p.text_in(legend.take_left(title_w + 16.0), title, label.bold());
        for kind in Kind::ALL {
            let mut item = legend.take_left(76.0);
            ui.p.rrect(item.take_left(10.0).centered(10.0, 10.0), 2.0, kind_color(kind));
            item.take_left(5.0);
            ui.p.text_in(item, kind.name(), label);
        }
        area.take_top(4.0);
        let names = area.take_bottom(14.0);
        let keys = area;
        let w = keys.w / 128.0;
        for key in 0..128u8 {
            let x = keys.x + f32::from(key) * w;
            let black = matches!(key % 12, 1 | 3 | 6 | 8 | 10);
            let color = match pad_at(self.doc.pad_base, key) {
                Some(pad) => kind_color(self.doc.pads[pad].pad.kind),
                None => t.control,
            };
            let color = if black { color.mix(t.well, 0.45) } else { color };
            ui.p.rect(Rect::new(x + 0.5, keys.y, (w - 1.0).max(1.0), keys.h), color);
            if key % 12 == 0 {
                ui.p.text(Pos::new(x, names.y + names.h * 0.5), &note_name(key), label);
            }
        }
        self.hover(ui, rect, "Every key of the keyboard; the pad keys are in the colour of their pad's trick.");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pad_keys_step_and_stay_on_the_keyboard() {
        assert_eq!(step_base(36, 1), 37);
        assert_eq!(step_base(36, -12), 24);
        assert_eq!(step_base(5, -12), 0);
        assert_eq!(step_base(100, 12), MAX_PAD_BASE);
        assert_eq!(key_text(36), "C2 (36)");
        assert_eq!(range_text(36), "C2 to B3");
        assert_eq!(range_text(MAX_PAD_BASE), "G#7 to G9");
    }
}
