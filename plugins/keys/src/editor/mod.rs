//! The editor window.
//!
//! Top: the preset, undo, the output. In the middle the instrument itself, drawn so that what makes its
//! tone can be taken in the hand: the pickup in front of the tine, the plate around the reed, the pickups,
//! switches and foam of the strings, and the hammer of each. Beside it what the pickup makes of a swing.
//! Below: touch, preamp and tremolo, and a keyboard. The line at the bottom explains whatever is under the
//! pointer.
//!
//! Parameters are changed through [`Core::param_edit`], so the host can record them and undo knows.

mod hear;
mod keyboard;
mod look;
mod panels;
mod presets;
mod reeds;
mod strings;
mod tines;
mod top;

use crate::core::Core;
use keys_engine::params::{keys, table, KEYS, PARAMS};
use keys_engine::Telemetry;
use plugin_kit::Edit;
use std::sync::Arc;
use ui_kit::{Align, App, Interaction, Key, MouseCursor, Rect, Shortcut, Text, Ui};

pub const WIDTH: f32 = 1080.0;
pub const HEIGHT: f32 = 680.0;

const MARGIN: f32 = 10.0;
const GAP: f32 = 8.0;
const TOP_H: f32 = 44.0;
const MAIN_H: f32 = 322.0;
const KEYS_H: f32 = 62.0;
const HINT_H: f32 = 14.0;
const HEAR_W: f32 = 300.0;
/// How long a message stays, in seconds.
const NOTICE_SECONDS: f64 = 6.0;
/// Without news from the engine for this long, nothing plays any more.
const STALE_SECONDS: f64 = 0.25;
/// The key the pictures are drawn for: the parts of the others have the same proportions.
const MIDDLE: f64 = 261.63;

const MODEL: usize = KEYS.at(keys::MODEL);
const HARDNESS: usize = KEYS.at(keys::HARDNESS);

/// The window's regions.
pub struct Areas {
    pub top: Rect,
    /// The tabs of the three instruments and the picture under them.
    pub tabs: Rect,
    pub picture: Rect,
    pub hear: Rect,
    pub panels: Rect,
    pub keys: Rect,
    pub hint: Rect,
}

/// For a window of these bounds. Public for tests that drive it with a pointer.
pub fn areas(bounds: Rect) -> Areas {
    let mut area = bounds.inset(MARGIN);
    let top = area.take_top(TOP_H);
    area.take_top(GAP);
    let mut main = area.take_top(MAIN_H);
    area.take_top(GAP);
    let hint = area.take_bottom(HINT_H);
    area.take_bottom(5.0);
    let keys = area.take_bottom(KEYS_H);
    area.take_bottom(GAP);
    let hear = main.take_right(HEAR_W);
    main.take_right(GAP);
    let tabs = main.take_top(32.0);
    main.take_top(6.0);
    Areas { top, tabs, picture: main, hear, panels: area, keys, hint }
}

/// Where the pickup of the tine piano is, for a sound with this distance and height. For tests.
pub fn tine_pickup(picture: Rect, gap: f64, height: f64) -> Rect {
    tines::pickup(picture, gap, height)
}

/// Parameters in the hand, each with where it is (0..=1) and how far a pixel to the right and down takes it.
struct Hold {
    id: u64,
    params: Vec<(usize, f64, [f64; 2])>,
}

pub struct Editor {
    core: Arc<Core>,
    /// Name and category, and the revision they are from.
    title: (String, String),
    revision: Option<u64>,
    /// Which loaded sound that is.
    sound: u64,
    tel: Telemetry,
    /// A note sounds and the engine reports.
    playing: bool,
    heard_at: f64,
    /// When the last hammer flew.
    struck_at: f64,
    /// Take the last report for a living one (development snapshots).
    frozen: bool,
    /// The parameter values drawn last.
    drawn: Vec<u64>,
    /// Output level shown, falling after peaks.
    level: [f32; 2],
    time: f64,
    hint: String,
    notice: Option<(String, bool, f64)>,
    /// The preset browser, if it is open.
    browser: Option<Box<presets::Panel>>,
    /// Give the keyboard to the name of the preset to save.
    focus_name: bool,
    hold: Option<Hold>,
    /// Where the pitch wheel is held.
    bend: f32,
}

impl Editor {
    pub fn new(core: Arc<Core>) -> Self {
        Self {
            title: core.title(),
            revision: None,
            sound: core.sound_id(),
            tel: Telemetry::default(),
            playing: false,
            heard_at: f64::NEG_INFINITY,
            struck_at: f64::NEG_INFINITY,
            frozen: false,
            drawn: vec![0; PARAMS],
            level: [0.0; 2],
            time: 0.0,
            hint: String::new(),
            notice: None,
            browser: None,
            focus_name: false,
            hold: None,
            bend: 0.0,
            core,
        }
    }

    /// Opens the preset browser, ready to save if `save`.
    pub fn show_presets(&mut self, save: bool) {
        self.open_presets(save);
    }

    /// Goes on showing the engine's last report as if a note were held.
    pub fn hold_report(&mut self) {
        self.frozen = true;
    }

    // ---- parameters ---------------------------------------------------------------------------

    fn get(&self, index: usize) -> f64 {
        self.core.params.get(index)
    }

    fn is_on(&self, index: usize) -> bool {
        self.get(index) >= 0.5
    }

    fn text(&self, index: usize) -> String {
        self.core.params.def(index).text(self.get(index))
    }

    fn flip(&self, index: usize) {
        self.core.param_set(index, if self.is_on(index) { 0.0 } else { 1.0 });
    }

    /// Something on screen that is dragged: each parameter with how far (of its whole range) a pixel to the
    /// right and a pixel down take it. Shift is ten times finer, a double click brings the defaults back, the
    /// wheel turns the last one.
    fn handle(&mut self, ui: &mut Ui, id: u64, rect: Rect, moves: &[(usize, [f64; 2])]) -> Interaction {
        let it = ui.interact(id, rect);
        let input = ui.input;
        if it.pressed && it.double {
            for (index, _) in moves {
                self.core.param_set(*index, self.core.params.def(*index).default);
            }
        } else if it.pressed {
            self.let_go();
            for (index, _) in moves {
                self.core.param_edit(*index, Edit::Begin);
            }
            let params = moves.iter().map(|(index, way)| (*index, self.core.params.normalized(*index), *way)).collect();
            self.hold = Some(Hold { id, params });
        } else if let Some(hold) = self.hold.as_mut().filter(|hold| hold.id == id && it.held) {
            let fine = if input.shift { 0.1 } else { 1.0 };
            for (index, at, way) in &mut hold.params {
                let by = fine * (f64::from(it.delta.x) * way[0] + f64::from(it.delta.y) * way[1]);
                if by != 0.0 {
                    *at = (*at + by).clamp(0.0, 1.0);
                    self.core.param_edit(*index, Edit::Value(self.core.params.def(*index).from_normalized(*at)));
                }
            }
        } else if let (true, false, Some((index, _))) = (it.hovered, it.held, moves.last()) {
            if input.wheel.y != 0.0 {
                let step = if input.shift { 0.002 } else { 0.02 };
                let to = (self.core.params.normalized(*index) + f64::from(input.wheel.y) * step).clamp(0.0, 1.0);
                self.core.param_set(*index, self.core.params.def(*index).from_normalized(to));
            }
        }
        if it.hovered || it.held {
            let sideways = moves.iter().any(|(_, way)| way[0] != 0.0);
            let upward = moves.iter().any(|(_, way)| way[1] != 0.0);
            ui.set_cursor(match (sideways, upward) {
                (true, true) => MouseCursor::Move,
                (true, false) => MouseCursor::EwResize,
                _ => MouseCursor::NsResize,
            });
        }
        it
    }

    fn let_go(&mut self) {
        if let Some(hold) = self.hold.take() {
            for (index, ..) in hold.params {
                self.core.param_edit(index, Edit::End);
            }
        }
    }

    /// Shows `hint` in the hint line while the pointer is over `rect`.
    fn hover(&mut self, ui: &Ui, rect: Rect, hint: &str) {
        if self.hold.is_none() && self.hovering(ui, rect) {
            hint.clone_into(&mut self.hint);
        }
    }

    /// What the table says about a parameter, with its value.
    fn hover_param(&mut self, ui: &Ui, rect: Rect, index: usize) {
        let held = self.hold.as_ref().is_some_and(|hold| hold.params.iter().any(|(i, ..)| *i == index));
        if held || self.hold.is_none() && self.hovering(ui, rect) {
            let p = &table()[index];
            self.hint = format!("{}: {}  \u{b7}  {}", p.name, self.text(index), p.spec.hint);
        }
    }

    fn hovering(&self, ui: &Ui, rect: Rect) -> bool {
        ui.input.mouse_in && rect.contains(ui.input.mouse) && !ui.menu_is_open()
    }

    fn notify(&mut self, text: impl Into<String>, error: bool) {
        self.notice = Some((text.into(), error, self.time + NOTICE_SECONDS));
    }

    // ---- each frame ---------------------------------------------------------------------------

    fn refresh(&mut self, ui: &mut Ui) {
        self.time = ui.input.time;
        let revision = self.core.revision();
        if self.revision != Some(revision) {
            self.revision = Some(revision);
            self.title = self.core.title();
        }
        let sound = self.core.sound_id();
        if self.sound != sound {
            // What is in the hand was for a sound that is gone.
            self.sound = sound;
            self.let_go();
            ui.cancel_drag();
        }
        let tel = self.core.telemetry.load();
        if tel.strikes != self.tel.strikes && tel.strikes != 0 {
            self.struck_at = self.time;
        }
        if tel != self.tel {
            self.tel = tel;
            self.heard_at = self.time;
        }
        self.playing = self.tel.voices > 0 && (self.frozen || self.time - self.heard_at < STALE_SECONDS);
        let peaks = if self.frozen { self.tel.peak } else { self.core.take_peaks() };
        let fall = (-4.0 * ui.input.dt.clamp(0.0, 0.5)).exp();
        for (shown, peak) in self.level.iter_mut().zip(peaks) {
            *shown = (*shown * fall).max(if peak.is_finite() { peak } else { 0.0 });
            if *shown < 1e-4 {
                *shown = 0.0;
            }
        }
        if self.notice.as_ref().is_some_and(|(.., until)| *until < self.time) {
            self.notice = None;
        }
        for (i, drawn) in self.drawn.iter_mut().enumerate() {
            *drawn = self.core.params.get(i).to_bits();
        }
    }

    /// Keyboard shortcuts, unless a text field has the keyboard.
    fn shortcuts(&mut self, ui: &mut Ui) {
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
        if self.browser.is_some() {
            ui.own_keys(&[Key::Escape]);
            if input.key(Key::Escape) {
                self.browser = None;
            }
        }
        self.title = self.core.title();
    }

    /// How far (0..=1) the hammer still is from its rest.
    fn flight(&self) -> f32 {
        if self.playing && !self.frozen { (-(self.time - self.struck_at) / 0.09).exp() as f32 } else { 0.0 }
    }

    fn hint_line(&self, ui: &mut Ui, rect: Rect) {
        const IDLE: &str = "Drag what you see  \u{b7}  Shift is finer  \u{b7}  Double click brings the default back  \u{b7}  Ctrl+Z undoes";
        let t = ui.theme;
        let mut rect = rect;
        if let Some((text, error, _)) = &self.notice {
            let style = Text::new(11.0, if *error { t.danger } else { t.accent2 }).bold();
            let shown = look::fit(&ui.p, text, style, rect.w * 0.55);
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
        self.core.pitch_bend(0.0);
        self.core.end_gestures();
    }
}

impl App for Editor {
    fn own_keys(&self) -> &'static [Shortcut] {
        Shortcut::UNDO_AND_REDO
    }

    fn poll(&mut self) -> bool {
        self.revision != Some(self.core.revision())
            || (self.playing && !self.frozen)
            || self.core.telemetry.load() != self.tel
            || (self.level.iter().any(|l| *l > 0.0) && !self.frozen)
            || self.drawn.iter().enumerate().any(|(i, drawn)| self.core.params.get(i).to_bits() != *drawn)
            || self.notice.as_ref().is_some_and(|(.., until)| *until < self.time + 0.05)
    }

    fn frame(&mut self, ui: &mut Ui) {
        ui.theme = &look::THEME;
        ui.p.rect(ui.bounds, ui.theme.bg);
        self.refresh(ui);
        self.hint.clear();
        self.shortcuts(ui);
        let a = areas(ui.bounds);
        self.top_bar(ui, a.top);
        if self.browser.is_some() {
            self.presets_panel(ui, Rect::new(a.tabs.x, a.tabs.y, a.top.w, a.panels.bottom() - a.tabs.y));
        } else {
            self.tabs(ui, a.tabs);
            ui.well(a.picture);
            let inside = a.picture.inset(1.0);
            match self.get(MODEL) as usize {
                0 => self.tine_picture(ui, inside),
                1 => self.reed_picture(ui, inside),
                _ => self.string_picture(ui, inside),
            }
            self.hear(ui, a.hear);
            self.panels(ui, a.panels);
        }
        self.keyboard(ui, a.keys);
        self.hint_line(ui, a.hint);
        // Nothing holds the button any more: whatever was being dragged has ended, even if what it was on is
        // no longer there to notice.
        if !ui.input.down {
            self.let_go();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_regions_fill_the_window_without_overlapping() {
        let a = areas(Rect::new(0.0, 0.0, WIDTH, HEIGHT));
        let regions = [a.top, a.tabs, a.picture, a.hear, a.panels, a.keys, a.hint];
        for (n, r) in regions.iter().enumerate() {
            assert!(r.x >= MARGIN - 0.01 && r.right() <= WIDTH - MARGIN + 0.01, "{r:?}");
            assert!(r.y >= MARGIN - 0.01 && r.bottom() <= HEIGHT - MARGIN + 0.01, "{r:?}");
            for s in &regions[n + 1..] {
                let overlap = r.intersect(s);
                assert!(overlap.w * overlap.h == 0.0, "{r:?} and {s:?}");
            }
        }
        assert!(a.panels.h >= 170.0, "{}", a.panels.h);
    }

    #[test]
    fn a_closing_window_lets_go_of_what_it_held() {
        let core = Core::with_folder(None);
        let editor = Editor::new(Arc::clone(&core));
        core.param_edit(HARDNESS, Edit::Begin);
        core.param_edit(HARDNESS, Edit::Value(0.9));
        core.press_pointer(60, 0.5);
        drop(editor);
        assert!(core.can_undo() && core.pointer_key().is_none());
    }
}
