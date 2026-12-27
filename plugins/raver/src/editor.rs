//! The editor window. Everything is on one page: the sound runs through it from the waves at the
//! top left to the keyboard at the bottom, and whatever is drawn is what is dragged.
//!
//! Parameters are changed through [`Core::param_edit`] only, so the host can record them and one
//! drag is one undo step. The line at the bottom explains whatever is under the pointer.

mod controls;
mod curves;
mod effects;
mod keys;
mod look;
mod moving;
mod oscs;
mod top;

use crate::core::{Core, SoundId};
use raver_engine::params::COUNT;
use raver_engine::Telemetry;
use std::sync::Arc;
use ui_kit::{Align, App, Key, Rect, Shortcut, Text, Ui};

pub const WIDTH: f32 = 1180.0;
pub const HEIGHT: f32 = 780.0;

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
    oscs: [Rect; 3],
    sub: Rect,
    cross: Rect,
    unison: Rect,
    filter: Rect,
    env: Rect,
    path: Rect,
    lfos: [Rect; 2],
    matrix: Rect,
    dist: Rect,
    ensemble: Rect,
    chord: Rect,
    playing: Rect,
    keyboard: Rect,
    hint: Rect,
    /// The three rows in the middle, which the list of sounds covers.
    middle: Rect,
}

fn areas(bounds: Rect) -> Areas {
    let mut rest = bounds.inset(MARGIN);
    let top = rest.take_top(36.0);
    rest.take_top(GAP);
    let hint = rest.take_bottom(16.0);
    rest.take_bottom(4.0);
    let mut low = rest.take_bottom(94.0);
    rest.take_bottom(GAP);
    let middle = rest;
    let next = |row: &mut Rect, w: f32| {
        let part = row.take_left(w);
        row.take_left(GAP);
        part
    };
    let mut one = rest.take_top(178.0);
    rest.take_top(GAP);
    let two = rest.take_top(216.0);
    rest.take_top(GAP);
    let mut three = rest;
    let oscs = std::array::from_fn(|_| next(&mut one, 194.0));
    let (sub, cross) = (next(&mut one, 116.0), next(&mut one, 122.0));
    let lfos = std::array::from_fn(|_| next(&mut three, 158.0));
    let matrix = next(&mut three, 430.0);
    let dist = next(&mut three, 192.0);
    let (chord, playing) = (next(&mut low, 316.0), next(&mut low, 210.0));
    Areas {
        top,
        oscs,
        sub,
        cross,
        unison: one,
        filter: two.column(0, 3, GAP),
        env: two.column(1, 3, GAP),
        path: two.column(2, 3, GAP),
        lfos,
        matrix,
        dist,
        ensemble: three,
        chord,
        playing,
        keyboard: low,
        hint,
        middle,
    }
}

/// Places for tests that use the mouse.
pub mod spots {
    use super::*;

    /// The filter's picture without its edges: sideways the cutoff, up the resonance.
    pub fn filter() -> Rect {
        let mut card = super::areas(Rect::new(0.0, 0.0, WIDTH, HEIGHT)).filter;
        card.take_top(50.0);
        card.take_bottom(55.0);
        card.inset(8.0)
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
    /// The envelope shown.
    env: usize,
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
            env: 0,
            browsing: false,
            deleting: None,
        }
    }

    /// Opens the list of sounds.
    pub fn show_sounds(&mut self) {
        self.open_browser(true);
    }

    /// Shows envelope `n` (from 0: loudness, filter, free).
    pub fn show_envelope(&mut self, n: usize) {
        self.env = n;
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
        self.playing = self.tel.voices > 0 && (self.hold || self.time - self.heard_at < STALE_SECONDS);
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
        const IDLE: &str = "Drag what you see: waves up for louder, curves by their handles, the filter by its peak  \u{b7}  Ctrl+Z undoes";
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
        for (n, rect) in a.oscs.into_iter().enumerate() {
            self.osc_card(ui, rect, n);
        }
        self.sub_card(ui, a.sub);
        self.cross_card(ui, a.cross);
        self.unison_card(ui, a.unison);
        self.filter_card(ui, a.filter);
        self.env_card(ui, a.env);
        self.path_card(ui, a.path);
        for (n, rect) in a.lfos.into_iter().enumerate() {
            self.lfo_card(ui, rect, n);
        }
        self.matrix_card(ui, a.matrix);
        self.dist_card(ui, a.dist);
        self.ensemble_card(ui, a.ensemble);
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
        let tel = self.core.telemetry.load();
        self.revision != Some(self.core.revision())
            || (self.playing && !self.hold)
            || ((tel.voices > 0 || self.tel.voices > 0) && tel != self.tel)
            || (self.level.iter().any(|l| *l > 0.0) && !self.hold)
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
            self.page(ui, &a);
        }
        self.chord_card(ui, a.chord);
        self.playing_card(ui, a.playing);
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
            a.top, a.oscs[0], a.oscs[1], a.oscs[2], a.sub, a.cross, a.unison, a.filter, a.env, a.path, a.lfos[0], a.lfos[1], a.matrix, a.dist,
            a.ensemble, a.chord, a.playing, a.keyboard, a.hint,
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
        drop(editor);
        assert_eq!(core.pointer_key(), None);
        assert!(core.can_undo(), "the drag has become a step");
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
