//! The settings panel: where the keys, ranges and controllers of the instrument are set.

use super::note_name;
use crate::doc::Settings;
use ui_kit::{Align, Key, Rect, Text, Ui};

const ROW: f32 = 35.0;
const LABEL_W: f32 = 540.0;
const CONTROL_W: f32 = 300.0;
const STEP_W: f32 = 32.0;
const HAND_RANGE_MS: (f32, f32, f32) = (10.0, 10_000.0, 500.0);
const POSITION_RANGE_MS: (f32, f32, f32) = (10.0, 60_000.0, 1000.0);
/// Hand controller choices: Off, then CC 0 ..= CC 119.
const CC_STEPS: i32 = 121;

pub struct SettingsAction {
    pub close: bool,
    /// The settings after the user's change this frame, if any.
    pub changed: Option<Settings>,
}

/// Position of `value` on a logarithmic scale from `lo` to `hi`, as 0..=1.
fn log_to_norm(value: f32, (lo, hi, _): (f32, f32, f32)) -> f64 {
    f64::from(((value / lo).ln() / (hi / lo).ln()).clamp(0.0, 1.0))
}

/// Inverse of [`log_to_norm`], rounded to whole milliseconds.
fn log_from_norm(norm: f64, (lo, hi, _): (f32, f32, f32)) -> f32 {
    (lo * (hi / lo).powf(norm.clamp(0.0, 1.0) as f32)).round().clamp(lo, hi)
}

/// Moves a key number by `delta` semitones, staying on the keyboard.
fn step_key(key: u8, delta: i32) -> u8 {
    (i32::from(key) + delta).clamp(0, 127) as u8
}

/// Moves the hand controller along Off, CC 0, CC 1 ... CC 119 by `delta` steps.
fn step_cc(cc: Option<u8>, delta: i32) -> Option<u8> {
    let index = cc.map_or(0, |n| i32::from(n) + 1);
    match (index + delta).clamp(0, CC_STEPS - 1) {
        0 => None,
        i => Some((i - 1) as u8),
    }
}

/// Whether the cue keys (`cue_base ..` for `cues` keys) and the move keys share a key.
fn zones_overlap(cue_base: u8, cues: usize, move_base: u8, moves: usize) -> bool {
    let (c0, m0) = (usize::from(cue_base), usize::from(move_base));
    cues > 0 && moves > 0 && c0 < m0 + moves && m0 < c0 + cues
}

fn cc_text(cc: Option<u8>) -> String {
    cc.map_or_else(|| "Off".to_owned(), |n| format!("CC {n}"))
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

/// Draws the panel in `rect`. `cues` and `moves` are how many keys each zone spans.
pub fn frame(ui: &mut Ui, rect: Rect, settings: &Settings, cues: usize, moves: usize) -> SettingsAction {
    let t = ui.theme;
    let mut next = settings.clone();
    ui.panel(rect);
    let mut inner = rect.inset(12.0);
    let mut bar = inner.take_top(28.0);
    ui.own_keys(&[Key::Escape]);
    let close = ui.button(Ui::id("settings-close"), bar.take_right(70.0), "Close") || ui.input.key(Key::Escape);
    ui.p.text_in(bar, "Settings", Text::new(t.font_large, t.text).bold());
    inner.take_top(8.0);

    let shift = ui.input.shift;
    let key_step = |dir: i32| dir * if shift { 12 } else { 1 };
    let mut row = |ui: &mut Ui, label: &str, description: &str| {
        let mut row = inner.take_top(ROW);
        ui.p.rect(Rect::new(row.x, row.y, row.w, 1.0), t.border.alpha(0.35));
        row.take_top(2.0);
        let mut text = row.take_left(LABEL_W);
        ui.p.text_in(text.take_top(17.0), label, Text::new(t.font, t.text));
        ui.p.text_in(text, description, Text::new(t.font_small, t.text_faint));
        row.take_left(12.0);
        row.take_left(CONTROL_W).centered(CONTROL_W, 28.0)
    };

    let control = row(ui, "Cue keys start at", "The lowest key that jumps to a cue; each cue takes the next key up.");
    let dir = stepper(ui, "cue-base", control, &format!("{} ({})", note_name(settings.cue_base), settings.cue_base));
    next.cue_base = step_key(settings.cue_base, key_step(dir));

    let control = row(ui, "Move keys start at", "The lowest key that plays a move; each move takes the next key up.");
    let dir = stepper(ui, "move-base", control, &format!("{} ({})", note_name(settings.move_base), settings.move_base));
    next.move_base = step_key(settings.move_base, key_step(dir));

    for (label, description, id, field, range) in [
        ("Hand range", "How much audio the record covers when the hand control is pushed all the way.", "hand-range", &mut next.hand_range_ms, HAND_RANGE_MS),
        ("Position range", "How much audio the Position knob can move you through, end to end.", "position-range", &mut next.position_range_ms, POSITION_RANGE_MS),
    ] {
        let mut control = row(ui, label, description);
        let value = control.take_right(70.0);
        let slide = ui.slider(Ui::id(id), control, log_to_norm(*field, range), log_to_norm(range.2, range), t.accent);
        if let Some(v) = slide.value {
            *field = log_from_norm(v, range);
        }
        ui.p.text_in(value, &format!("{:.0} ms", *field), Text::new(t.font, t.text_dim).align(Align::Right));
    }

    let control = row(ui, "Hand controller", "The MIDI controller (a mod wheel, usually) that pushes the record like a hand.");
    let dir = stepper(ui, "hand-cc", control, &cc_text(settings.hand_cc));
    next.hand_cc = step_cc(settings.hand_cc, dir * if shift { 10 } else { 1 });

    let control = row(ui, "Pitch wheel moves the record", "Bending the pitch wheel pushes the record instead of changing pitch.");
    let mut switch = control;
    let value = switch.take_right(70.0);
    if ui.toggle(Ui::id("settings-bend-hand"), switch.take_left(40.0), "", settings.bend_hand, t.accent) {
        next.bend_hand = !settings.bend_hand;
    }
    ui.p.text_in(value, if next.bend_hand { "On" } else { "Off" }, Text::new(t.font, t.text_dim).align(Align::Right));

    let control = row(
        ui,
        "Motor runs while the host is stopped",
        "Off: the record only spins while the host is playing. On: it spins whenever Motor is on.",
    );
    let mut switch = control;
    let value = switch.take_right(70.0);
    if ui.toggle(Ui::id("settings-motor-stopped"), switch.take_left(40.0), "", settings.motor_when_stopped, t.accent) {
        next.motor_when_stopped = !settings.motor_when_stopped;
    }
    ui.p.text_in(value, if next.motor_when_stopped { "On" } else { "Off" }, Text::new(t.font, t.text_dim).align(Align::Right));

    if zones_overlap(next.cue_base, cues, next.move_base, moves) {
        // In the title bar: the rows leave no room below them.
        ui.p.text_in(bar, "Cue keys and move keys overlap: overlapping keys fire the move.", Text::new(t.font, t.danger).align(Align::Right));
    }

    SettingsAction { close, changed: (next != *settings).then_some(next) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn log_mapping_hits_the_ends_and_round_trips() {
        for range in [HAND_RANGE_MS, POSITION_RANGE_MS] {
            assert_eq!(log_to_norm(range.0, range), 0.0);
            assert!((log_to_norm(range.1, range) - 1.0).abs() < 1e-9);
            assert_eq!(log_from_norm(0.0, range), range.0);
            assert_eq!(log_from_norm(1.0, range), range.1);
            assert_eq!(log_from_norm(2.0, range), range.1);
            assert_eq!(log_from_norm(-1.0, range), range.0);
            assert_eq!(log_from_norm(log_to_norm(range.2, range), range), range.2);
            for ms in [10.0f32, 37.0, 250.0, 500.0, 1000.0, 9999.0] {
                let ms = ms.clamp(range.0, range.1);
                assert!((log_from_norm(log_to_norm(ms, range), range) - ms).abs() <= 1.0, "{ms}");
            }
        }
    }

    #[test]
    fn keys_step_and_clamp_at_both_ends() {
        assert_eq!(step_key(36, 1), 37);
        assert_eq!(step_key(36, -12), 24);
        assert_eq!(step_key(0, -1), 0);
        assert_eq!(step_key(5, -12), 0);
        assert_eq!(step_key(127, 1), 127);
        assert_eq!(step_key(120, 12), 127);
    }

    #[test]
    fn hand_controller_steps_through_off_and_clamps() {
        assert_eq!(step_cc(None, 1), Some(0));
        assert_eq!(step_cc(Some(0), -1), None);
        assert_eq!(step_cc(None, -1), None);
        assert_eq!(step_cc(Some(1), 1), Some(2));
        assert_eq!(step_cc(Some(118), 1), Some(119));
        assert_eq!(step_cc(Some(119), 1), Some(119));
        assert_eq!(step_cc(Some(115), 10), Some(119));
        assert_eq!(step_cc(Some(5), -10), None);
        assert_eq!(step_cc(None, 10), Some(9));
        assert_eq!(step_cc(Some(7), 0), Some(7));
        assert_eq!(cc_text(None), "Off");
        assert_eq!(cc_text(Some(1)), "CC 1");
    }

    #[test]
    fn zones_overlap_only_when_they_share_a_key() {
        assert!(!zones_overlap(36, 24, 60, 8));
        assert!(zones_overlap(36, 25, 60, 8));
        assert!(zones_overlap(60, 1, 60, 1));
        assert!(zones_overlap(62, 1, 60, 8));
        assert!(!zones_overlap(52, 8, 60, 8));
        assert!(zones_overlap(53, 8, 60, 8));
        assert!(zones_overlap(0, 128, 127, 1));
        assert!(!zones_overlap(60, 0, 60, 8));
        assert!(!zones_overlap(60, 8, 60, 0));
    }
}
