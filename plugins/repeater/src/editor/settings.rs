//! The settings panel: where the key zones sit on the keyboard.

use super::note_name;
use crate::doc::NO_TONES;
use repeater_engine::{Layout, Role, MODIFIERS, RATE_KEYS};
use ui_kit::{Align, Key, Pos, Rect, Text, Ui};

const ROW: f32 = 40.0;
const LABEL_W: f32 = 560.0;
const CONTROL_W: f32 = 260.0;
const STEP_W: f32 = 32.0;

pub struct SettingsAction {
    pub close: bool,
    /// The layout after the user's change this frame, if any.
    pub changed: Option<Layout>,
}

/// Moves a key number by `delta` semitones, staying within `0..=max`.
fn step_key(key: u8, delta: i32, max: u8) -> u8 {
    (i32::from(key) + delta).clamp(0, i32::from(max)) as u8
}

fn key_text(key: u8) -> String {
    if key >= NO_TONES {
        "Off".to_owned()
    } else {
        format!("{} ({key})", note_name(key))
    }
}

/// The keys each zone covers on the keyboard, as half-open ranges.
fn zones(layout: &Layout) -> [(&'static str, u32, u32); 3] {
    let span = |base: u8, n: usize| (u32::from(base), (u32::from(base) + n as u32).min(128));
    let (m0, m1) = span(layout.mod_base, MODIFIERS.len());
    let (r0, r1) = span(layout.rate_base, RATE_KEYS);
    [("modifier", m0, m1), ("rate", r0, r1), ("tone", u32::from(layout.tone_base).min(128), 128)]
}

/// Which zones share keys, in the order they win: "modifier and rate keys overlap; ...".
fn overlap_warning(layout: &Layout) -> Option<String> {
    let z = zones(layout);
    let mut pairs = Vec::new();
    for i in 0..z.len() {
        for j in i + 1..z.len() {
            let ((a, a0, a1), (b, b0, b1)) = (z[i], z[j]);
            if a0 < a1 && b0 < b1 && a0 < b1 && b0 < a1 {
                pairs.push(format!("{a} and {b} keys"));
            }
        }
    }
    (!pairs.is_empty()).then(|| {
        format!("Overlap: {}. Shared keys go to modifiers first, then rates, then tones.", pairs.join(", "))
    })
}

/// A "-", value text, "+" stepper. Returns the direction clicked (-1, 0, 1).
fn stepper(ui: &mut Ui, id: &str, rect: Rect, text: &str) -> i32 {
    let t = ui.theme;
    let mut rect = rect;
    let mut dir = 0;
    if ui.button(Ui::id(&format!("{id}-down")), rect.take_left(STEP_W), "\u{2212}") {
        dir = -1;
    }
    if ui.button(Ui::id(&format!("{id}-up")), rect.take_right(STEP_W), "+") {
        dir = 1;
    }
    ui.p.text_in(rect, text, Text::new(t.font, t.text).align(Align::Center));
    dir
}

/// Draws the panel in `rect`.
pub fn frame(ui: &mut Ui, rect: Rect, layout: &Layout) -> SettingsAction {
    let t = ui.theme;
    let mut next = *layout;
    ui.panel(rect);
    let mut inner = rect.inset(14.0);
    let mut bar = inner.take_top(28.0);
    let close = ui.button(Ui::id("settings-close"), bar.take_right(70.0), "Close") || ui.input.key(Key::Escape);
    ui.p.text_in(bar, "Settings", Text::new(t.font_large, t.text).bold());
    inner.take_top(10.0);

    let octave = ui.input.shift;
    let step = |dir: i32| dir * if octave { 12 } else { 1 };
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

    let control = row(ui, "Modifier keys start at", "Six keys: Reverse, Half speed, Double speed, Fresh, Chop and Brake. Shift: an octave.");
    let dir = stepper(ui, "mod-base", control, &key_text(layout.mod_base));
    next.mod_base = step_key(layout.mod_base, step(dir), 127);

    let control = row(ui, "Rate keys start at", "Twelve keys, each with its own repeat length (set it on its pad). Shift: an octave.");
    let dir = stepper(ui, "rate-base", control, &key_text(layout.rate_base));
    next.rate_base = step_key(layout.rate_base, step(dir), 127);

    let control = row(ui, "Tone keys start at", "Every key from here up repeats at its own pitch. Above G9 the tones are off.");
    let dir = stepper(ui, "tone-base", control, &key_text(layout.tone_base));
    next.tone_base = step_key(layout.tone_base, step(dir), NO_TONES);

    let control = row(ui, "Default keys", "Modifiers from C1, rates from C2 with their usual lengths, tones from C3.");
    if ui.button(Ui::id("settings-defaults"), control, "Restore the default keys") {
        next = Layout::default();
    }

    keyboard_map(ui, inner.take_bottom(MAP_H), &next);
    if let Some(warning) = overlap_warning(&next) {
        inner.take_top(6.0);
        ui.p.text_in(inner.take_top(18.0), &warning, Text::new(t.font, t.danger));
    }

    SettingsAction { close, changed: (next != *layout).then_some(next) }
}

const MAP_H: f32 = 64.0;

/// All 128 keys, coloured by what they do, with a legend.
fn keyboard_map(ui: &mut Ui, rect: Rect, layout: &Layout) {
    let t = ui.theme;
    let mut area = rect;
    let mut legend = area.take_top(16.0);
    let label = Text::new(t.font_small, t.text_faint);
    let title = "The whole keyboard";
    let title_w = ui.p.text_width(title, label.bold());
    ui.p.text_in(legend.take_left(title_w + 16.0), title, label.bold());
    let colors = [("Modifiers", t.accent2), ("Rates", t.accent), ("Tones", t.text_dim)];
    for (name, color) in colors {
        let mut item = legend.take_left(90.0);
        ui.p.rrect(item.take_left(10.0).centered(10.0, 10.0), 2.0, color);
        item.take_left(5.0);
        ui.p.text_in(item, name, label);
    }
    area.take_top(4.0);
    let names = area.take_bottom(14.0);
    let keys = area;
    let w = keys.w / 128.0;
    for key in 0..128u8 {
        let x = keys.x + f32::from(key) * w;
        let black = matches!(key % 12, 1 | 3 | 6 | 8 | 10);
        let color = match layout.role(key) {
            Some(Role::Modifier(_)) => t.accent2,
            Some(Role::Rate(_)) => t.accent,
            Some(Role::Tone) => t.text_dim,
            None => t.control,
        };
        let color = if black { color.mix(t.well, 0.45) } else { color };
        ui.p.rect(Rect::new(x + 0.5, keys.y, (w - 1.0).max(1.0), keys.h), color);
        if key % 12 == 0 {
            ui.p.text(Pos::new(x, names.y + names.h * 0.5), &note_name(key), label);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_step_and_clamp() {
        assert_eq!(step_key(36, 1, 127), 37);
        assert_eq!(step_key(36, -12, 127), 24);
        assert_eq!(step_key(5, -12, 127), 0);
        assert_eq!(step_key(127, 1, 127), 127);
        assert_eq!(step_key(127, 1, NO_TONES), NO_TONES);
        assert_eq!(key_text(48), "C3 (48)");
        assert_eq!(key_text(NO_TONES), "Off");
    }

    #[test]
    fn overlaps_are_named_with_who_wins() {
        assert_eq!(overlap_warning(&Layout::default()), None);
        let warning = overlap_warning(&Layout { mod_base: 40, ..Layout::default() }).unwrap();
        assert!(warning.starts_with("Overlap: modifier and rate keys."), "{warning}");
        let warning = overlap_warning(&Layout { tone_base: 0, ..Layout::default() }).unwrap();
        assert!(warning.contains("modifier and tone keys, rate and tone keys"), "{warning}");
        assert_eq!(overlap_warning(&Layout { tone_base: NO_TONES, rate_base: 120, ..Layout::default() }), None);
        assert!(overlap_warning(&Layout { tone_base: 47, ..Layout::default() }).is_some(), "one shared key is enough");
    }
}
