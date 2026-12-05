//! The key pads: the modifier keys, the rate keys and the tone keys, as they sit on the
//! keyboard. Pressing a pad plays its key; the pads light up while their keys are held.

use super::{note_name, Editor};
use crate::core::Command;
use crate::doc::NO_TONES;
use repeater_engine::{Role, Source, DIVISIONS, MODIFIERS, RATE_KEYS};
use ui_kit::{Align, Color, MouseCursor, Pos, Rect, Text, Ui};

const CAPTION_H: f32 = 16.0;
const PAD_GAP: f32 = 4.0;
const GROUP_GAP: f32 = 14.0;
const MOD_W: f32 = 48.0;
const RATE_W: f32 = 38.0;
/// The corner of a rate pad that opens its length menu.
const ARROW_W: f32 = 15.0;
const ARROW_H: f32 = 16.0;

const MODIFIER_HINTS: [&str; MODIFIERS.len()] = [
    "Reverse: hold to play the repeats backwards. On its own it repeats at the Rate length.",
    "Half speed: hold for an octave down and twice as long. On its own it repeats at the Rate length.",
    "Double speed: hold for an octave up and half as long. On its own it repeats at the Rate length.",
    "Fresh: hold to grab new audio at every repeat. On its own it repeats at the Rate length.",
    "Chop: hold to halve the gate and cut each repeat short. On its own it repeats at the Rate length.",
    "Brake: hold to slow the tape down to a stop, like a turntable switched off.",
];

/// The key `base + i`, if it is on the keyboard.
fn key_at(base: u8, i: usize) -> Option<u8> {
    u8::try_from(usize::from(base) + i).ok().filter(|k| *k < 128)
}

/// "C1–F1" for the `count` keys from `base`.
fn range_text(base: u8, count: usize) -> String {
    match (key_at(base, 0), key_at(base, count - 1).or(Some(127))) {
        (Some(first), Some(last)) if last > first => format!("{}\u{2013}{}", note_name(first), note_name(last)),
        (Some(first), _) => note_name(first),
        _ => "off the keyboard".to_owned(),
    }
}

#[derive(Clone, Copy, PartialEq)]
enum PadState {
    Idle,
    Lit,
    /// The key does something else (another zone covers it) or does not exist.
    Disabled,
}

impl Editor {
    pub(super) fn keys(&mut self, ui: &mut Ui, rect: Rect) {
        let layout = self.doc.layout;
        let mut area = rect;
        let mods = area.take_left(MODIFIERS.len() as f32 * (MOD_W + PAD_GAP) - PAD_GAP);
        area.take_left(GROUP_GAP);
        let rates = area.take_left(RATE_KEYS as f32 * (RATE_W + PAD_GAP) - PAD_GAP);
        area.take_left(GROUP_GAP);
        let tones = area;

        let pads = |ui: &mut Ui, group: Rect, caption: &str, keys: String, count: usize, width: f32| {
            let mut group = group;
            let top = group.take_top(CAPTION_H);
            group.take_top(4.0);
            let t = ui.theme;
            let caption_w = ui.p.text_width(caption, Text::new(t.font_small, t.text_faint).bold());
            ui.p.text_in(top, caption, Text::new(t.font_small, t.text_faint).bold());
            ui.p.text_in(Rect::new(top.x + caption_w + 8.0, top.y, (top.w - caption_w - 8.0).max(0.0), top.h), &keys, Text::new(t.font_small, t.text_faint));
            (0..count).map(|i| Rect::new(group.x + i as f32 * (width + PAD_GAP), group.y, width, group.h)).collect::<Vec<_>>()
        };
        let mod_pads = pads(ui, mods, "MODIFIERS", range_text(layout.mod_base, MODIFIERS.len()), MODIFIERS.len(), MOD_W);
        let rate_pads = pads(ui, rates, "RATES", range_text(layout.rate_base, RATE_KEYS), RATE_KEYS, RATE_W);
        let tone_text = if layout.tone_base >= NO_TONES { "off".to_owned() } else { format!("{} up", note_name(layout.tone_base)) };
        let tone_pad = pads(ui, tones, "TONES", tone_text, 1, tones.w)[0];

        for (i, pad) in mod_pads.into_iter().enumerate() {
            let key = key_at(layout.mod_base, i);
            let state = match key {
                None => PadState::Disabled,
                Some(k) if self.telemetry.modifiers & (1 << i) != 0 || self.pad == Some(k) => PadState::Lit,
                Some(_) => PadState::Idle,
            };
            self.pad_press(ui, Ui::id_n(Ui::id("mod-pad"), i), pad, key, state);
            draw_pad(ui, pad, state, key);
            let t = ui.theme;
            let words: Vec<&str> = MODIFIERS[i].split(' ').collect();
            let style = Text::new(t.font_small, label_color(ui, state)).bold().align(Align::Center);
            let fits = ui.p.text_width(MODIFIERS[i], style) <= pad.w - 6.0;
            let lines: Vec<&str> = if fits { vec![MODIFIERS[i]] } else { words };
            let mid = pad.y + pad.h * 0.42;
            for (n, line) in lines.iter().enumerate() {
                let y = mid + (n as f32 - (lines.len() - 1) as f32 * 0.5) * 13.0;
                ui.p.text(Pos::new(pad.x + pad.w * 0.5, y), line, style);
            }
            self.hover(ui, pad, MODIFIER_HINTS[i]);
        }

        // One size for every length label, the largest the widest one fits at.
        let t = ui.theme;
        let label_size = [t.font, t.font - 1.0, t.font_small]
            .into_iter()
            .find(|&size| ui.p.text_width("1/32T", Text::new(size, t.text).bold()) <= RATE_W - 4.0)
            .unwrap_or(t.font_small);
        for (i, pad) in rate_pads.into_iter().enumerate() {
            let key = key_at(layout.rate_base, i);
            let division = usize::from(layout.rates[i]).min(DIVISIONS.len() - 1);
            let playing = self.telemetry.active && self.telemetry.source == Source::Division(division);
            let state = match key {
                Some(k) if layout.role(k) == Some(Role::Rate(division)) => {
                    if playing || self.pad == Some(k) {
                        PadState::Lit
                    } else {
                        PadState::Idle
                    }
                }
                _ => PadState::Disabled,
            };
            // The arrow first: it sits on top of the pad.
            let menu = Ui::id_n(Ui::id("rate-menu"), i);
            let arrow = Rect::new(pad.right() - ARROW_W, pad.y, ARROW_W, ARROW_H);
            let it = ui.interact(Ui::id_n(Ui::id("rate-arrow"), i), arrow);
            let arrow_hot = it.hovered || it.held;
            if it.hovered {
                ui.set_cursor(MouseCursor::Hand);
            }
            let pad_it = self.pad_press(ui, Ui::id_n(Ui::id("rate-pad"), i), pad, key, state);
            if it.clicked || it.right_pressed || pad_it.right_pressed {
                let items = DIVISIONS.iter().map(|(label, _)| (*label).to_owned()).collect();
                ui.open_menu(menu, pad, items, Some(division));
            }
            if let Some(choice) = ui.menu_result(menu) {
                let choice = choice.min(DIVISIONS.len() - 1) as u8;
                self.doc.layout.rates[i] = choice;
                self.core.edit(|d| d.layout.rates[i] = choice);
            }
            draw_pad(ui, pad, state, key);
            let t = ui.theme;
            let label = DIVISIONS[division].0;
            let style = Text::new(label_size, label_color(ui, state)).bold().align(Align::Center);
            ui.p.text(Pos::new(pad.x + pad.w * 0.5, pad.y + pad.h * 0.45), label, style);
            let c = Pos::new(arrow.x + arrow.w * 0.5 - 1.5, arrow.y + arrow.h * 0.5 + 1.0);
            let arrow_color = if arrow_hot { t.text } else if state == PadState::Lit { Color::hex(0x14161b) } else { t.text_faint };
            ui.p.polygon(&[Pos::new(c.x - 3.5, c.y - 2.0), Pos::new(c.x + 3.5, c.y - 2.0), Pos::new(c.x, c.y + 2.5)], arrow_color);
            let hint = match key {
                Some(k) if state != PadState::Disabled => {
                    format!("{}: hold to repeat at {label}. Right-click it, or click its arrow, to change the length.", note_name(k))
                }
                Some(k) => format!("{} is covered by another zone; change the zones in Settings.", note_name(k)),
                None => "This rate key is off the keyboard; move the rate keys down in Settings.".to_owned(),
            };
            self.hover(ui, pad, &hint);
        }

        // Tones: one pad that plays the lowest tone key.
        let tone_key = key_at(layout.tone_base, 0).filter(|k| layout.role(*k) == Some(Role::Tone));
        let tone_playing = match self.telemetry.source {
            Source::Tone(k) if self.telemetry.active => Some(k),
            _ => None,
        };
        let state = match tone_key {
            None => PadState::Disabled,
            Some(k) if tone_playing.is_some() || self.pad == Some(k) => PadState::Lit,
            Some(_) => PadState::Idle,
        };
        self.pad_press(ui, Ui::id("tone-pad"), tone_pad, tone_key, state);
        draw_pad(ui, tone_pad, state, None);
        let t = ui.theme;
        let color = label_color(ui, state);
        let (big, small) = match (tone_playing, tone_key) {
            (Some(k), _) => (note_name(k), "tone".to_owned()),
            (None, Some(k)) => (note_name(k), "and up".to_owned()),
            (None, None) => ("\u{2014}".to_owned(), "off".to_owned()),
        };
        ui.p.text(Pos::new(tone_pad.x + tone_pad.w * 0.5, tone_pad.y + tone_pad.h * 0.4), &big, Text::new(t.font_large, color).bold().align(Align::Center));
        let small_color = if state == PadState::Lit { color } else { t.text_faint };
        ui.p.text(Pos::new(tone_pad.x + tone_pad.w * 0.5, tone_pad.bottom() - 11.0), &small, Text::new(t.font_small, small_color).align(Align::Center));
        let hint = match tone_key {
            Some(k) => format!("Keys from {} up repeat so fast the repeats buzz at the key's pitch. Press here to try {}.", note_name(k), note_name(k)),
            None => "The tone keys are off; turn them on in Settings.".to_owned(),
        };
        self.hover(ui, tone_pad, &hint);
    }

    /// Plays `key` while the pad is pressed. The release is handled by [`Editor::release_pad`],
    /// wherever the pointer is by then.
    fn pad_press(&mut self, ui: &mut Ui, id: u64, pad: Rect, key: Option<u8>, state: PadState) -> ui_kit::Interaction {
        let it = ui.interact(id, pad);
        if state == PadState::Disabled {
            return it;
        }
        if let (true, Some(key)) = (it.pressed, key) {
            if let Some(previous) = self.pad.replace(key) {
                self.core.send(Command::NoteOff(previous));
            }
            self.core.send(Command::NoteOn(key));
        }
        if it.hovered {
            ui.set_cursor(MouseCursor::Hand);
        }
        it
    }

    /// Releases the pad held with the mouse once the button is up, wherever it was let go.
    pub(super) fn release_pad(&mut self, ui: &Ui) {
        if let Some(key) = self.pad.filter(|_| ui.input.released || !ui.input.down) {
            self.core.send(Command::NoteOff(key));
            self.pad = None;
        }
    }
}

fn label_color(ui: &Ui, state: PadState) -> Color {
    let t = ui.theme;
    match state {
        PadState::Lit => Color::hex(0x14161b),
        PadState::Idle => t.text,
        PadState::Disabled => t.text_faint,
    }
}

/// The pad's body, with the key's name at the bottom.
fn draw_pad(ui: &mut Ui, pad: Rect, state: PadState, key: Option<u8>) {
    let t = ui.theme;
    let hovered = ui.hovers(pad) && state != PadState::Disabled;
    match state {
        PadState::Lit => {
            ui.p.shadow(pad, t.radius, 10.0, t.accent.alpha(0.45));
            ui.p.rrect(pad, t.radius, t.accent);
        }
        PadState::Idle => ui.p.rrect_gradient(pad, t.radius, if hovered { t.control_hover } else { t.control }, t.panel),
        PadState::Disabled => {
            ui.p.rrect(pad, t.radius, t.panel);
            ui.p.rrect_stroke(pad, t.radius, 1.0, t.border.alpha(0.6));
        }
    }
    if let Some(key) = key {
        let color = if state == PadState::Lit { Color::hex(0x14161b).alpha(0.75) } else { t.text_faint };
        ui.p.text(Pos::new(pad.x + 6.0, pad.bottom() - 9.0), &note_name(key), Text::new(t.font_small - 1.0, color));
    } else if state == PadState::Disabled {
        ui.p.text(Pos::new(pad.x + 6.0, pad.bottom() - 9.0), "\u{2014}", Text::new(t.font_small - 1.0, t.text_faint));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranges_and_keys_stay_on_the_keyboard() {
        assert_eq!(range_text(24, 6), "C1\u{2013}F1");
        assert_eq!(range_text(36, 12), "C2\u{2013}B2");
        assert_eq!(range_text(124, 12), "E9\u{2013}G9");
        assert_eq!(range_text(127, 6), "G9");
        assert_eq!(key_at(127, 0), Some(127));
        assert_eq!(key_at(127, 1), None);
        assert!(MODIFIER_HINTS.iter().all(|h| h.chars().count() <= 120));
    }
}
