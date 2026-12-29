//! Settings, over the right-hand side: where the pads sit on the keyboard, whether notes select
//! the pad they play, the sample folder; the macros; then the keys and a word on the host's pad trims.

use super::controls::{caption, fit, wrap_with, CELL_H};
use super::{Editor, Overlay};
use crate::doc::MAX_BASE_KEY;
use crate::params::{DEFS, MACRO};
use dsp_kit::spec::note_name;
use pads_engine::{MACROS, PADS};
use ui_kit::{Align, KnobStyle, Pos, Rect, Text, Ui};

const ROW_H: f32 = 30.0;
const LABEL_W: f32 = 150.0;

/// The keys, and what they do.
const KEYS: [(&str, &str); 7] = [
    ("Click a pad", "plays it: higher on the pad is harder; it is selected"),
    ("Drag a pad", "onto another swaps them; with Ctrl, copies"),
    ("Right-click a pad", "rename, copy, paste, clear, colour, new drum, add sample"),
    ("Ctrl+Z", "undo"),
    ("Ctrl+Shift+Z, Ctrl+Y", "redo"),
    ("Wheel on a waveform", "zoom; with Shift, or a middle-button drag, scroll"),
    ("Shift", "fine moves on knobs and handles; an octave on the base key"),
];

const TRIMS: &str = "Hosts can automate four trims (Level, Pan, Tune, Decay) and the Output of each pad of bank A, on top of the pad's own settings. They belong to the pad positions 1 to 16, not to what plays there: swapping, copying or slicing pads leaves them where they are.";

/// The base key after a step of `by` (an octave with Shift), kept so all pads stay on the
/// keyboard.
pub fn step_key(key: u8, by: i32, octave: bool) -> u8 {
    let step = if octave { by * 12 } else { by };
    (i32::from(key) + step).clamp(0, i32::from(MAX_BASE_KEY)) as u8
}

impl Editor {
    pub(super) fn settings(&mut self, ui: &mut Ui, area: Rect) {
        let t = ui.theme;
        ui.panel(area);
        let mut inner = area.inset(18.0);
        let mut head = inner.take_top(28.0);
        let close = head.take_right(70.0);
        ui.own_keys(&[ui_kit::Key::Escape]);
        if ui.button(Ui::id("settings-close"), close, "Close") || (ui.input.key(ui_kit::Key::Escape) && !ui.editing_text()) {
            self.overlay = Overlay::None;
        }
        ui.p.text_in(head, "Settings", Text::new(t.font_large + 2.0, t.text).bold());
        inner.take_top(14.0);

        // The keyboard.
        caption(ui, inner.take_top(18.0), "KEYBOARD");
        inner.take_top(6.0);
        let mut row = inner.take_top(ROW_H);
        ui.p.text_in(row.take_left(LABEL_W), "Pad A1 plays", Text::new(t.font, t.text_dim));
        let base = self.doc.base_key;
        let down = row.take_left(30.0);
        row.take_left(4.0);
        let shown = row.take_left(96.0);
        row.take_left(4.0);
        let up = row.take_left(30.0);
        let octave = ui.input.shift;
        let mut key = base;
        if ui.button(Ui::id("base-down"), down, "\u{2212}") {
            key = step_key(base, -1, octave);
        }
        if ui.button(Ui::id("base-up"), up, "+") {
            key = step_key(base, 1, octave);
        }
        if key != base {
            self.core.edit(|d| d.base_key = key);
        }
        ui.p.rrect(shown, t.radius, t.well);
        ui.p.text_in(shown, &format!("{}  ({base})", note_name(base)), Text::new(t.font, t.text).bold().align(Align::Center));
        row.take_left(14.0);
        let last = usize::from(base) + PADS - 1;
        let span = format!("D16 plays {}", note_name(last.min(127) as u8));
        ui.p.text_in(row, &span, Text::new(t.font_small, t.text_faint));
        self.hover(ui, Rect::new(down.x, down.y, up.right() - down.x, down.h), "The key of pad A1; each pad after it is one key higher, through D16. Shift steps an octave.");
        inner.take_top(6.0);
        let mut row = inner.take_top(ROW_H);
        ui.p.text_in(row.take_left(LABEL_W), "Follow the keys", Text::new(t.font, t.text_dim));
        let toggle = row.take_left(200.0);
        let follow = self.doc.view.follow_keys;
        if ui.toggle(Ui::id("follow-keys"), toggle, if follow { "On" } else { "Off" }, follow, t.accent2) {
            self.core.set_view(|v| v.follow_keys = !follow);
        }
        self.hover(ui, toggle, "When on, every note from the host selects the pad it plays, so the editor follows what you play.");
        inner.take_top(18.0);

        // The samples.
        caption(ui, inner.take_top(18.0), "SAMPLES");
        inner.take_top(6.0);
        let mut row = inner.take_top(ROW_H);
        ui.p.text_in(row.take_left(LABEL_W), "Sample folder", Text::new(t.font, t.text_dim));
        let clear = row.take_right(64.0);
        row.take_right(6.0);
        let use_browser = row.take_right(150.0);
        row.take_right(10.0);
        let folder = self.doc.view.sample_dir.clone();
        let text = folder.as_ref().map_or_else(|| "Not set: the browser starts in your home folder".to_owned(), |d| d.display().to_string());
        let style = Text::new(t.font, if folder.is_some() { t.text } else { t.text_faint });
        let shown = fit(&ui.p, &text, style, row.w);
        ui.p.text_in(row, &shown, style);
        let browser_dir = self.doc.view.browser_dir.clone();
        if ui.button(Ui::id("sample-dir-use"), use_browser, "Use browser's folder") {
            if let Some(dir) = browser_dir.clone() {
                self.core.set_view(|v| v.sample_dir = Some(dir));
            } else {
                self.notify("Open the browser and go to a folder first", true);
            }
        }
        if ui.button(Ui::id("sample-dir-clear"), clear, "Clear") && folder.is_some() {
            self.core.set_view(|v| v.sample_dir = None);
        }
        let browser_text = browser_dir.as_ref().map_or_else(|| "none yet".to_owned(), |d| d.display().to_string());
        self.hover(ui, use_browser, &format!("Makes the folder the browser was last in your sample folder (now: {browser_text})."));
        self.hover(ui, row, "Where the browser opens the first time, and where its Samples button goes.");
        inner.take_top(18.0);

        // What is inside the drums.
        caption(ui, inner.take_top(18.0), "INSIDE THE DRUMS OF BANK A");
        inner.take_top(4.0);
        let row = inner.take_top(CELL_H);
        for i in 0..MACROS {
            let cell = Rect::new(row.x + i as f32 * row.w / MACROS as f32, row.y, row.w / MACROS as f32, row.h);
            let (index, def) = (MACRO + i, &DEFS[MACRO + i]);
            let value = self.core.params.get(index);
            let style = KnobStyle { label: def.name, value_text: &def.text(value), bipolar: true, color: t.accent };
            let slide = ui.knob(Ui::id_n(Ui::id("param"), index), cell, def.to_normalized(value), def.to_normalized(def.default), style);
            self.param_slide(index, slide);
            self.hover(ui, cell, "Turns this in every synthesized drum that has it, from what the kit says (0 %) to either end; heard from the next hit on.");
        }
        inner.take_top(14.0);

        // The keys.
        caption(ui, inner.take_top(18.0), "KEYS AND MOUSE");
        inner.take_top(4.0);
        for (keys, does) in KEYS {
            let mut row = inner.take_top(22.0);
            ui.p.text_in(row.take_left(LABEL_W + 30.0), keys, Text::new(t.font_small, t.text).bold());
            let style = Text::new(t.font_small, t.text_dim);
            let shown = fit(&ui.p, does, style, row.w);
            ui.p.text_in(row, &shown, style);
        }
        inner.take_top(18.0);

        // The trims.
        caption(ui, inner.take_top(18.0), "HOST AUTOMATION");
        inner.take_top(6.0);
        let style = Text::new(t.font_small, t.text_dim);
        let lines = wrap_with(TRIMS, inner.w, 6, |s| ui.p.text_width(s, style));
        for line in lines {
            let row = inner.take_top(18.0);
            ui.p.text(Pos::new(row.x, row.center().y), &line, style);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_base_key_steps_by_keys_or_octaves_and_keeps_every_pad_on_the_keyboard() {
        assert_eq!(step_key(36, 1, false), 37);
        assert_eq!(step_key(36, -1, true), 24);
        assert_eq!(step_key(5, -1, true), 0);
        assert_eq!(step_key(MAX_BASE_KEY, 1, false), MAX_BASE_KEY);
        assert_eq!(usize::from(MAX_BASE_KEY) + PADS - 1, 127, "D16 on the top key at most");
    }
}
