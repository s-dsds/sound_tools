//! The editor window: the kick as it will sound over the whole width, and under it the chain it runs
//! through, card by card from left to right. Every card can be asked to be the last one heard.
//!
//! Parameters are changed through [`Core::param_edit`] only, so the host can record them and one
//! drag is one undo step. The line at the bottom explains whatever is under the pointer.

mod chain;
mod controls;
mod keys;
mod look;
mod moves;
mod stages;
mod top;
mod wave;

use crate::core::{Core, SoundId};
use stomp_engine::params::COUNT;
use stomp_engine::{Cut, Telemetry};
use std::sync::Arc;
use ui_kit::{Align, App, Key, Rect, Shortcut, Text, Ui};

pub const WIDTH: f32 = 1180.0;
pub const HEIGHT: f32 = 720.0;

const MARGIN: f32 = 10.0;
const GAP: f32 = 8.0;
/// How long a message stays, in seconds.
const NOTICE_SECONDS: f64 = 5.0;
/// Without news from the engine for this long, nothing plays any more.
const STALE_SECONDS: f64 = 0.25;

/// Where everything is.
#[derive(Clone, Copy, Debug)]
struct Areas {
    top: Rect,
    wave: Rect,
    punch: Rect,
    click: Rect,
    stages: [Rect; 3],
    tail: Rect,
    out: Rect,
    pitch: Rect,
    scream: Rect,
    bend: Rect,
    chop: Rect,
    playing: Rect,
    keyboard: Rect,
    hint: Rect,
    /// The rows in the middle, which the list of sounds covers.
    middle: Rect,
}

fn areas(bounds: Rect) -> Areas {
    let mut rest = bounds.inset(MARGIN);
    let top = rest.take_top(36.0);
    rest.take_top(GAP);
    let hint = rest.take_bottom(16.0);
    rest.take_bottom(4.0);
    let keyboard = rest.take_bottom(70.0);
    rest.take_bottom(GAP);
    let middle = rest;
    let next = |row: &mut Rect, w: f32| {
        let part = row.take_left(w);
        row.take_left(GAP);
        part
    };
    let mut moves = rest.take_bottom(122.0);
    rest.take_bottom(GAP);
    let mut chain = rest.take_bottom(238.0);
    rest.take_bottom(GAP);
    let (punch, click) = (next(&mut chain, 140.0), next(&mut chain, 122.0));
    let stages = std::array::from_fn(|_| next(&mut chain, 196.0));
    let tail = next(&mut chain, 134.0);
    let pitch = next(&mut moves, 240.0);
    let scream = next(&mut moves, 300.0);
    let bend = next(&mut moves, 150.0);
    let chop = next(&mut moves, 128.0);
    Areas { top, wave: rest, punch, click, stages, tail, out: chain, pitch, scream, bend, chop, playing: moves, keyboard, hint, middle }
}

/// Places for tests that use the mouse.
pub mod spots {
    use super::*;

    /// The equaliser of stage 2: sideways the bell's frequency, up its gain.
    pub fn bell() -> Rect {
        super::stages::parts(super::areas(Rect::new(0.0, 0.0, WIDTH, HEIGHT)).stages[1]).equaliser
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
    /// When the engine last had something new to say.
    heard_at: f64,
    playing: bool,
    /// Shows the last report for good, for pictures.
    hold: bool,
    level: [f32; 2],
    hint: String,
    notice: Option<(String, f64)>,
    drag: Option<controls::Drag>,
    wave: wave::Wave,
    browsing: bool,
    /// The name in the field for saving, and the sound it was last taken from.
    typed: String,
    named: Option<SoundId>,
    /// The sound that goes with the next click on the same button.
    deleting: Option<SoundId>,
}

impl Editor {
    pub fn new(core: Arc<Core>) -> Self {
        Self {
            typed: core.name(),
            named: core.sound_id(),
            core,
            revision: None,
            drawn: [0; COUNT],
            tel: Telemetry::default(),
            time: 0.0,
            last_frame: std::time::Instant::now(),
            heard_at: -1.0,
            playing: false,
            hold: false,
            level: [0.0; 2],
            hint: String::new(),
            notice: None,
            drag: None,
            wave: wave::Wave::default(),
            browsing: false,
            deleting: None,
        }
    }

    /// Opens the list of sounds.
    pub fn show_sounds(&mut self) {
        self.open_browser(true);
    }

    /// Goes on showing the last report of an engine that has stopped.
    pub fn hold_report(&mut self) {
        self.hold = true;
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
            // A host or undo loads sounds too: saving under the old name would write over another one.
            if self.named != sound {
                (self.typed, self.named) = (self.core.name(), sound);
            }
        }
        let tel = self.core.telemetry.load();
        if tel != self.tel {
            self.tel = tel;
            self.heard_at = self.time;
        }
        self.playing = self.tel.key.is_some() && (self.hold || self.time - self.heard_at < STALE_SECONDS);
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
        const IDLE: &str = "Left to right: what the kick runs through. Drag the bells and the bent waves; Hear cuts the chain after a card  \u{b7}  Ctrl+Z undoes";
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

    fn page(&mut self, ui: &mut Ui, a: &Areas) {
        self.wave_card(ui, a.wave);
        self.punch_card(ui, a.punch);
        self.click_card(ui, a.click);
        for (n, rect) in a.stages.into_iter().enumerate() {
            self.stage_card(ui, rect, n);
        }
        self.tail_card(ui, a.tail);
        self.out_card(ui, a.out);
        self.pitch_card(ui, a.pitch);
        self.scream_card(ui, a.scream);
        self.bend_card(ui, a.bend);
        self.chop_card(ui, a.chop);
        self.playing_card(ui, a.playing);
    }
}

impl Drop for Editor {
    fn drop(&mut self) {
        // The window is closing in the middle of something: its end will never come.
        self.core.release_pointer();
        self.core.end_gestures();
        self.core.hear(Cut::Out);
    }
}

impl App for Editor {
    fn own_keys(&self) -> &'static [Shortcut] {
        Shortcut::UNDO_AND_REDO
    }

    fn poll(&mut self) -> bool {
        let tel = self.core.telemetry.load();
        self.revision != Some(self.core.revision())
            || (self.playing && !self.hold)
            || ((tel.key.is_some() || self.tel.key.is_some()) && tel != self.tel)
            || (self.level.iter().any(|l| *l > 0.0) && !self.hold)
            || self.drawn.iter().enumerate().any(|(i, drawn)| self.core.params.get(i).to_bits() != *drawn)
            || self.notice.is_some()
            || self.wave.waits()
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
            self.page(ui, &a);
        }
        self.keyboard(ui, a.keyboard);
        self.hint_line(ui, a.hint);
        // Nothing holds the button any more: whatever was being dragged has ended, even if the
        // picture it was on is no longer there to notice.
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
        let all = [
            a.top, a.wave, a.punch, a.click, a.stages[0], a.stages[1], a.stages[2], a.tail, a.out, a.pitch, a.scream, a.bend, a.chop,
            a.playing, a.keyboard, a.hint,
        ];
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
        core.param_edit(0, plugin_kit::Edit::Value(3.0));
        core.hear(Cut::Punch);
        drop(editor);
        assert_eq!(core.pointer_key(), None);
        assert!(core.can_undo(), "the drag has become a step");
        assert_eq!(core.heard(), Cut::Out, "and the whole chain is heard again");
    }

    #[test]
    fn a_sound_loaded_from_outside_brings_its_name_for_saving() {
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
