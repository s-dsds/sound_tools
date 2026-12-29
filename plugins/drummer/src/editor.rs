//! The editor window: a card of sliders for each part of the kit, for how it is played and for the microphones, and
//! a pad for every key at the bottom.
//!
//! Parameters are changed through [`Core::param_edit`] only, so the host can record them and one drag is one undo
//! step. The line at the bottom explains whatever is under the pointer.

mod controls;
mod kit;
mod look;
mod top;

use crate::core::{Core, SoundId};
use drummer_engine::params::COUNT;
use drummer_engine::pieces::PIECES;
use drummer_engine::Telemetry;
use std::sync::Arc;
use ui_kit::{Align, App, Key, Rect, Shortcut, Text, Ui};

pub const WIDTH: f32 = 1080.0;
pub const HEIGHT: f32 = 612.0;

const MARGIN: f32 = 10.0;
const GAP: f32 = 8.0;
/// How long a message stays, in seconds.
const NOTICE_SECONDS: f64 = 5.0;

/// Where everything is.
#[derive(Clone, Copy, Debug)]
struct Areas {
    top: Rect,
    /// In the order of [`kit::CARDS`].
    cards: [Rect; 7],
    output: Rect,
    pads: Rect,
    hint: Rect,
    /// All the cards, which the list of kits covers.
    middle: Rect,
}

fn areas(bounds: Rect) -> Areas {
    let mut rest = bounds.inset(MARGIN);
    let top = rest.take_top(36.0);
    rest.take_top(GAP);
    let hint = rest.take_bottom(16.0);
    rest.take_bottom(4.0);
    let pads = rest.take_bottom(100.0);
    rest.take_bottom(GAP);
    let middle = rest;
    let mut low = rest.take_bottom(104.0);
    rest.take_bottom(GAP);
    let output = low.take_right(160.0);
    low.take_right(GAP);
    let cards = std::array::from_fn(|i| if i < 5 { rest.column(i, 5, GAP) } else { low.column(i - 5, 2, GAP) });
    Areas { top, cards, output, pads, hint, middle }
}

/// Places for tests that use the mouse.
pub mod spots {
    use super::*;

    /// The middle of the slider of parameter `index`.
    pub fn slider(index: usize) -> ui_kit::Pos {
        let a = super::areas(Rect::new(0.0, 0.0, WIDTH, HEIGHT));
        let module = drummer_engine::params::TABLE[index].module;
        let card = kit::CARDS.iter().position(|c| c.0 == module).expect("it has a card");
        kit::slider_of(a.cards[card], module, index).expect("it is in it")
    }
}

pub struct Editor {
    core: Arc<Core>,
    revision: Option<u64>,
    /// The parameter values last drawn, as bits.
    drawn: [u64; COUNT],
    tel: Telemetry,
    /// Seconds, by the clock of the frames.
    time: f64,
    last_frame: std::time::Instant,
    /// Shows the last report for good, for pictures.
    hold: bool,
    /// How brightly each piece still glows from its last stroke.
    lit: [f32; PIECES],
    level: [f32; 2],
    hint: String,
    notice: Option<(String, f64)>,
    drag: Option<controls::Drag>,
    browsing: bool,
    /// The name in the field for saving, and the kit it was last taken from.
    typed: String,
    named: Option<SoundId>,
    /// The kit that goes with the next click on the same button.
    deleting: Option<SoundId>,
}

impl Editor {
    pub fn new(core: Arc<Core>) -> Self {
        Self {
            typed: core.name(),
            named: core.sound_id(),
            tel: core.telemetry.load(),
            core,
            revision: None,
            drawn: [0; COUNT],
            time: 0.0,
            last_frame: std::time::Instant::now(),
            hold: false,
            lit: [0.0; PIECES],
            level: [0.0; 2],
            hint: String::new(),
            notice: None,
            drag: None,
            browsing: false,
            deleting: None,
        }
    }

    /// Opens the list of kits.
    pub fn show_sounds(&mut self) {
        self.open_browser(true);
    }

    /// Goes on showing the last report of an engine that has stopped.
    pub fn hold_report(&mut self) {
        self.hold = true;
        self.lit = std::array::from_fn(|i| self.tel.strokes[i].1);
    }

    fn notify(&mut self, text: &str) {
        self.notice = Some((text.to_owned(), self.time + NOTICE_SECONDS));
    }

    /// Fetches what has changed since the last frame.
    fn refresh(&mut self) {
        let now = std::time::Instant::now();
        let dt = now.duration_since(self.last_frame).as_secs_f64().min(0.25);
        (self.last_frame, self.time) = (now, self.time + dt);
        let revision = self.core.revision();
        if self.revision != Some(revision) {
            self.revision = Some(revision);
            let sound = self.core.sound_id();
            if self.deleting != sound {
                self.deleting = None;
            }
            // A host or undo loads kits too: saving under the old name would write over another one.
            if self.named != sound {
                (self.typed, self.named) = (self.core.name(), sound);
            }
        }
        let tel = self.core.telemetry.load();
        if !self.hold {
            for (lit, (new, old)) in self.lit.iter_mut().zip(tel.strokes.iter().zip(&self.tel.strokes)) {
                *lit = if new.0 != old.0 { 0.3 + 0.7 * new.1 } else { *lit * (-9.0 * dt).exp() as f32 };
                if *lit < 0.01 {
                    *lit = 0.0;
                }
            }
        }
        self.tel = tel;
        let peaks = if self.hold { self.tel.peak } else { self.core.take_peaks() };
        let fall = (-4.0 * dt).exp() as f32;
        for (shown, peak) in self.level.iter_mut().zip(peaks) {
            *shown = (*shown * fall).max(if peak.is_finite() { peak } else { 0.0 });
            if *shown < 1e-4 {
                *shown = 0.0;
            }
        }
        if self.notice.as_ref().is_some_and(|(_, until)| *until < self.time) {
            self.notice = None;
        }
        for (i, drawn) in self.drawn.iter_mut().enumerate() {
            *drawn = self.core.params.get(i).to_bits();
        }
    }

    /// Keyboard shortcuts, unless a text field has the keyboard.
    fn shortcuts(&mut self, ui: &mut Ui) {
        if self.browsing {
            ui.own_keys(&[Key::Escape]);
        }
        if ui.editing_text() || ui.menu_is_open() || ui.is_dragging() {
            return;
        }
        let input = ui.input;
        let undo = input.ctrl && input.key(Key::Char('z'));
        if undo && !input.shift {
            self.core.undo();
        } else if undo || (input.ctrl && input.key(Key::Char('y'))) {
            self.core.redo();
        }
        if input.key(Key::Escape) {
            self.browsing = false;
        }
    }

    fn hint_line(&self, ui: &mut Ui, rect: Rect) {
        const IDLE: &str = "What belongs to a drum itself counts from the next stroke, levels and microphones at once  \u{b7}  Ctrl+Z undoes";
        let t = ui.theme;
        let mut rect = rect;
        if let Some((notice, _)) = &self.notice {
            let style = Text::new(11.0, t.accent).bold();
            let shown = look::fit(&ui.p, notice, style, rect.w * 0.5);
            let w = ui.p.text_width(&shown, style);
            ui.p.text_in(rect.take_right(w + 2.0), &shown, style.align(Align::Right));
            rect.take_right(16.0);
        }
        let (text, color) = if self.hint.is_empty() { (IDLE, t.text_faint) } else { (self.hint.as_str(), t.text_dim) };
        look::text_in(&mut ui.p, rect, text, Text::new(11.0, color));
    }
}

impl Drop for Editor {
    fn drop(&mut self) {
        // The window is closing in the middle of something: its end will never come.
        self.core.release_pointer();
        self.core.end_gestures();
    }
}

impl App for Editor {
    fn own_keys(&self) -> &'static [Shortcut] {
        Shortcut::UNDO_AND_REDO
    }

    fn poll(&mut self) -> bool {
        self.revision != Some(self.core.revision())
            || self.core.telemetry.load().strokes != self.tel.strokes
            || (self.level.iter().chain(&self.lit).any(|l| *l > 0.0) && !self.hold)
            || self.drawn.iter().enumerate().any(|(i, drawn)| self.core.params.get(i).to_bits() != *drawn)
            || self.notice.is_some()
    }

    fn frame(&mut self, ui: &mut Ui) {
        ui.theme = &look::THEME;
        ui.p.rect(ui.bounds, ui.theme.bg);
        self.refresh();
        self.hint.clear();
        self.shortcuts(ui);
        let a = areas(ui.bounds);
        self.top_bar(ui, a.top);
        if self.browsing {
            self.browser(ui, a.middle);
        } else {
            for (card, rect) in kit::CARDS.into_iter().zip(a.cards) {
                self.group_card(ui, rect, card);
            }
            self.output_card(ui, a.output);
        }
        self.pads(ui, a.pads);
        self.hint_line(ui, a.hint);
        // Nothing holds the button any more: whatever was being dragged has ended, even if the
        // slider it was on is no longer there to notice.
        if !ui.input.down && self.drag.take().is_some() {
            self.core.end_gestures();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_regions_fill_the_window_without_overlapping() {
        let a = areas(Rect::new(0.0, 0.0, WIDTH, HEIGHT));
        let all: Vec<Rect> = a.cards.into_iter().chain([a.top, a.output, a.pads, a.hint]).collect();
        for (n, r) in all.iter().enumerate() {
            assert!(r.w > 80.0 && r.h > 10.0, "{n}: {r:?}");
            assert!(r.x >= MARGIN - 0.01 && r.right() <= WIDTH - MARGIN + 0.01, "{n}: {r:?}");
            assert!(r.y >= MARGIN - 0.01 && r.bottom() <= HEIGHT - MARGIN + 0.01, "{n}: {r:?}");
            for s in &all[n + 1..] {
                let overlap = r.intersect(s);
                assert!(overlap.w * overlap.h == 0.0, "{r:?} and {s:?}");
            }
        }
    }

    #[test]
    fn closing_the_window_lets_go_of_the_key_and_of_the_drag() {
        let core = Core::with_folder(None);
        let editor = Editor::new(Arc::clone(&core));
        core.press_pointer(60, 1.0);
        core.param_edit(0, plugin_kit::Edit::Begin);
        core.param_edit(0, plugin_kit::Edit::Value(17.0));
        drop(editor);
        assert_eq!(core.pointer_key(), None);
        assert!(core.can_undo(), "the drag has become a step");
    }

    #[test]
    fn a_kit_loaded_from_outside_brings_its_name_for_saving() {
        let core = Core::with_folder(None);
        let mut editor = Editor::new(Arc::clone(&core));
        editor.refresh();
        editor.typed = "half a na".into();
        editor.refresh();
        assert_eq!(editor.typed, "half a na", "what is being typed stays");
        core.load_sound(&SoundId::Factory(3)).unwrap();
        editor.refresh();
        assert_eq!(editor.typed, core.name());
        core.shutdown();
    }
}
