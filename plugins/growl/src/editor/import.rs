//! The file browser for making a wavetable of a recording.

use super::{Editor, Overlay};
use bass_engine::patch::OSCS;
use plugin_kit::browser::{Browser, BrowserAction};
use ui_kit::{Rect, Text, Ui};

pub(super) struct Panel {
    osc: usize,
    browser: Browser,
}

impl Panel {
    pub fn new(osc: usize) -> Self {
        let mut browser = Browser::new(None);
        browser.pick_on_click = false;
        Self { osc: osc.min(OSCS - 1), browser }
    }
}

impl Editor {
    pub(super) fn import_panel(&mut self, ui: &mut Ui, area: Rect) {
        let mut rest = area;
        let note = rest.take_bottom(24.0);
        let Overlay::Import(panel) = &mut self.overlay else { return };
        let osc = panel.osc;
        let action = panel.browser.frame(ui, rest);
        let text = format!("Double click a wavetable or any recording to make the table of Osc {}. A single note, a vowel or a growl works best.", osc + 1);
        ui.p.text_in(note.inset_xy(12.0, 0.0), &text, Text::new(11.0, ui.theme.text_dim));
        match action {
            BrowserAction::Close => self.overlay = Overlay::None,
            BrowserAction::Pick(files) => {
                if let Some(file) = files.first() {
                    self.core.import_table(osc, file);
                }
                self.overlay = Overlay::None;
            }
            BrowserAction::None | BrowserAction::Highlight(_) => {}
        }
    }
}
