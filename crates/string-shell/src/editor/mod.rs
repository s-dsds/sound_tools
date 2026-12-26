//! The editor window, one layout for four instruments.
//!
//! From the top: the preset and the output; the instrument, drawn, with its strings, fingers and
//! hand ([`stage`]), which can be played and dragged with the mouse; the twelve styles; pages of
//! controls ([`cards`]); the pattern ([`groove`]); a keyboard in three zones. The line at the
//! bottom explains whatever is under the pointer.
//!
//! Parameters are changed through [`Core::param_edit`] so the host can record them, everything
//! else through [`Core::edit`]; drags open a gesture so that one drag is one undo step.

mod cards;
mod groove;
mod keys;
mod knobs;
mod presets;
mod stage;
mod styles;
mod top;
mod units;
mod widgets;

use crate::core::Core;
use crate::looks::Look;
use plugin_kit::Edit;
use std::sync::Arc;
use string_engine::params::PARAMS;
use string_engine::{Kind, Patch, Telemetry};
use ui_kit::{Align, App, Key, Rect, Shortcut, Text, Ui};

pub const WIDTH: f32 = 1180.0;
pub const HEIGHT: f32 = 740.0;

const MARGIN: f32 = 10.0;
const GAP: f32 = 8.0;
const TOP_H: f32 = 44.0;
const STAGE_H: f32 = 204.0;
const STYLES_H: f32 = 38.0;
const PANELS_H: f32 = 170.0;
const KEYS_H: f32 = 58.0;
const HINT_H: f32 = 13.0;
/// How long a message stays, in seconds.
const NOTICE_SECONDS: f64 = 6.0;
/// How long the meter remembers that the output hit the ceiling.
const CLIP_SECONDS: f64 = 1.5;
/// Without news from the engine for this long, nothing plays any more.
const STALE_SECONDS: f64 = 0.25;

/// A message at the bottom.
struct Notice {
    text: String,
    error: bool,
}

/// What covers the controls.
enum Overlay {
    None,
    Presets(Box<presets::Panel>),
}

/// The window's regions.
struct Areas {
    top: Rect,
    /// From edge to edge: a stage has no margins.
    stage: Rect,
    styles: Rect,
    panels: Rect,
    groove: Rect,
    keys: Rect,
    hint: Rect,
}

fn areas(bounds: Rect) -> Areas {
    let mut area = bounds.inset(MARGIN);
    let top = area.take_top(TOP_H);
    area.take_top(GAP);
    let stage = area.take_top(STAGE_H);
    area.take_top(GAP);
    let styles = area.take_top(STYLES_H);
    area.take_top(GAP);
    let panels = area.take_top(PANELS_H);
    area.take_top(GAP);
    let hint = area.take_bottom(HINT_H);
    area.take_bottom(5.0);
    let keys = area.take_bottom(KEYS_H);
    area.take_bottom(GAP);
    Areas { top, stage: Rect::new(bounds.x, stage.y, bounds.w, stage.h), styles, panels, groove: area, keys, hint }
}

/// The parameters whose controls are always on screen, whatever the page.
#[cfg(test)]
fn always_there(kind: Kind) -> Vec<usize> {
    use string_engine::params::{bass, chord, groove, master, play, BASS, CHORD, GROOVE, MASTER, PLAY};
    let mut all = vec![
        PLAY.at(play::STYLE), PLAY.at(play::WHEEL), PLAY.at(play::PRESS), PLAY.at(play::BEND), MASTER.at(master::VOLUME),
    ];
    all.extend((0..groove::COUNT).map(|i| GROOVE.at(i)));
    if kind.is_guitar() {
        all.extend([chord::KEYS, chord::QUALITY, chord::KEY, chord::SCALE].map(|i| CHORD.at(i)));
    } else {
        all.extend([bass::VOICES, bass::CHORD].map(|i| BASS.at(i)));
    }
    all
}

/// Where things are in a window of the default size, for tests that drive it with a pointer.
pub mod spots {
    use super::*;

    fn areas() -> Areas {
        super::areas(Rect::new(0.0, 0.0, WIDTH, HEIGHT))
    }
    /// The first knob of the first page.
    pub fn first_knob(kind: Kind) -> Rect {
        let cards = &cards::pages(kind)[0].cards;
        let row = cards::layout(cards::card_rects(areas().panels, cards)[0], &cards[0]).rows[0];
        row.column(0, 4, 0.0)
    }
    /// The striking hand, for a Place of 0..=1.
    pub fn hand(kind: Kind, place: f32) -> Rect {
        let x = stage::Board::new(kind, areas().stage).place(place);
        Rect::new(x + 40.0, areas().stage.center().y + 30.0, 20.0, 20.0)
    }
    /// A pad with a style.
    pub fn style(i: usize) -> Rect {
        styles::pad(areas().styles, i)
    }
    /// The lane with the steps of the pattern.
    pub fn lane() -> Rect {
        groove::parts(areas().groove).lane
    }
    /// A key of the keyboard.
    pub fn key(kind: Kind, key: u8) -> Rect {
        keys::Board::new(keys::keys_in(keys::split(areas().keys).1), kind).key(key)
    }
}

pub struct Editor {
    core: Arc<Core>,
    kind: Kind,
    look: &'static Look,
    /// The sound without its parameter values, and the revision it is from.
    doc: Arc<Patch>,
    revision: Option<u64>,
    /// Which loaded sound that is.
    sound: u64,
    tel: Telemetry,
    /// Something sounds and the engine reports.
    playing: bool,
    heard_at: f64,
    /// Take the last report for a living one (development snapshots), and the time it is from.
    hold: bool,
    rehearsed: f64,
    /// The parameter values drawn last.
    drawn: Vec<u64>,
    /// Output level shown, falling after peaks.
    level: [f32; 2],
    /// When the output last hit the ceiling.
    clipped_at: Option<f64>,
    time: f64,
    hint: String,
    notice: Option<(Notice, f64)>,
    pages: Vec<cards::Page>,
    page: usize,
    overlay: Overlay,
    /// An undo gesture is open.
    gesture: bool,
    /// Parameters whose gesture with the host is open.
    param_drag: Vec<usize>,
    turn: Option<knobs::Turn>,
    typing: Option<knobs::Typing>,
    groove: groove::View,
    stage: stage::Stage,
    /// The throw is held down with the mouse.
    throwing: bool,
    /// Give the keyboard to the name of the preset to save.
    focus_name: bool,
    wheels: keys::Wheels,
}

/// Whether the engine's report is of something that sounds or moves.
fn sounds(tel: &Telemetry) -> bool {
    tel.groove.is_some() || tel.strings.iter().any(|s| s.held || s.level > 1e-3) || tel.peak.iter().any(|p| *p > 1e-4)
}

impl Editor {
    pub fn new(core: Arc<Core>, look: &'static Look) -> Self {
        let kind = core.kind();
        Self {
            kind,
            look,
            doc: core.doc(),
            revision: None,
            sound: core.sound_id(),
            tel: Telemetry::default(),
            playing: false,
            heard_at: f64::NEG_INFINITY,
            hold: false,
            rehearsed: 0.0,
            drawn: vec![0; PARAMS],
            level: [0.0; 2],
            clipped_at: None,
            time: 0.0,
            hint: String::new(),
            notice: None,
            pages: cards::pages(kind),
            page: 0,
            overlay: Overlay::None,
            gesture: false,
            param_drag: Vec::new(),
            turn: None,
            typing: None,
            groove: groove::View::default(),
            stage: stage::Stage::new(kind, look, areas(Rect::new(0.0, 0.0, WIDTH, HEIGHT)).stage),
            throwing: false,
            focus_name: false,
            wheels: keys::Wheels::default(),
            core,
        }
    }

    // ---- for development snapshots ------------------------------------------------------------

    /// Shows page `page` of the controls, counted from 0.
    pub fn show_page(&mut self, page: usize) {
        self.page = page.min(self.pages.len() - 1);
    }

    /// Opens the preset browser, ready to save if `save`.
    pub fn show_presets(&mut self, save: bool) {
        self.open_presets(save);
    }

    /// Watches what an engine told, a report every `dt` seconds, and shows the last moment of it from
    /// then on.
    pub fn rehearse(&mut self, told: &[Telemetry], dt: f32) {
        self.hold = true;
        for tel in told {
            self.playing = sounds(tel);
            self.rehearsed += f64::from(dt);
            self.stage.follow(self.playing.then_some(tel), self.rehearsed, dt);
        }
        if let Some(last) = told.last() {
            self.core.store_telemetry(last);
        }
    }

    // ---- shared helpers -----------------------------------------------------------------------

    /// Changes the sound other than by a parameter, and sees the result at once.
    fn change<R>(&mut self, edit: impl FnOnce(&mut Patch) -> R) -> R {
        let result = self.core.edit(edit);
        self.reload();
        result
    }

    fn reload(&mut self) {
        self.doc = self.core.doc();
    }

    fn begin_gesture(&mut self) {
        if !self.gesture {
            self.core.begin_gesture();
            self.gesture = true;
        }
    }

    fn end_gesture(&mut self) {
        if self.gesture {
            self.core.end_gesture();
            self.gesture = false;
        }
    }

    /// The user takes hold of parameter `index`: the host hears of it until [`Editor::let_go`].
    fn grab(&mut self, index: usize) {
        self.core.param_edit(index, Edit::Begin);
        self.param_drag.push(index);
    }

    fn let_go(&mut self) {
        for index in self.param_drag.drain(..) {
            self.core.param_edit(index, Edit::End);
        }
    }

    /// Everything in the hand was for a sound that is gone: puts it down where it is.
    fn drop_all(&mut self) {
        self.turn = None;
        self.typing = None;
        self.groove.drop_all();
        self.stage.drag = None;
        self.throwing = false;
        self.let_go();
        self.end_gesture();
    }

    fn hovering(&self, ui: &Ui, rect: Rect) -> bool {
        ui.input.mouse_in && rect.contains(ui.input.mouse) && !ui.menu_is_open()
    }

    /// Shows `hint` in the hint line while the pointer is over `rect`.
    fn hover(&mut self, ui: &Ui, rect: Rect, hint: &str) {
        if self.turn.is_none() && self.hovering(ui, rect) {
            hint.clone_into(&mut self.hint);
        }
    }

    fn notify(&mut self, text: impl Into<String>, error: bool) {
        self.notice = Some((Notice { text: text.into(), error }, self.time + NOTICE_SECONDS));
    }

    // ---- each frame ---------------------------------------------------------------------------

    fn refresh(&mut self, ui: &mut Ui) {
        let dt = ui.input.dt.clamp(0.0, 0.5);
        self.time = ui.input.time;
        let revision = self.core.revision();
        if self.revision != Some(revision) {
            self.revision = Some(revision);
            self.reload();
        }
        let sound = self.core.sound_id();
        if self.sound != sound {
            self.sound = sound;
            self.drop_all();
            ui.cancel_drag();
        }
        let tel = self.core.telemetry.load();
        if tel != self.tel {
            self.tel = tel;
            self.heard_at = self.time;
        }
        self.playing = sounds(&self.tel) && (self.hold || self.time - self.heard_at < STALE_SECONDS);
        let mut peaks = self.core.take_peaks();
        if self.hold {
            peaks = self.tel.peak;
        }
        let fall = (-4.0 * dt).exp();
        for (shown, peak) in self.level.iter_mut().zip(peaks) {
            *shown = (*shown * fall).max(if peak.is_finite() { peak } else { 0.0 });
            if *shown < 1e-4 {
                *shown = 0.0;
            }
            if peak >= 0.999 {
                self.clipped_at = Some(self.time);
            }
        }
        if self.notice.as_ref().is_some_and(|(_, until)| *until < self.time) {
            self.notice = None;
        }
        if self.clipped_at.is_some_and(|at| self.time - at > CLIP_SECONDS) {
            self.clipped_at = None;
        }
        for (drawn, i) in self.drawn.iter_mut().zip(0..) {
            *drawn = self.core.params.get(i).to_bits();
        }
        let tel = self.playing.then_some(&self.tel);
        if self.hold {
            self.stage.follow(tel, self.rehearsed, 0.0);
        } else {
            self.stage.follow(tel, self.time, dt);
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
            self.reload();
        } else if undo || (input.ctrl && input.key(Key::Char('y'))) {
            self.core.redo();
            self.reload();
        }
        if input.key(Key::Escape) {
            self.overlay = Overlay::None;
        }
    }

    fn hint_line(&self, ui: &mut Ui, rect: Rect) {
        let t = ui.theme;
        let mut rect = rect;
        if let Some((notice, _)) = &self.notice {
            let style = Text::new(11.0, if notice.error { t.danger } else { t.accent2 }).bold();
            let shown = widgets::fit(&ui.p, &notice.text, style, rect.w * 0.55);
            let w = ui.p.text_width(&shown, style);
            ui.p.text_in(rect.take_right(w + 2.0), &shown, style.align(Align::Right));
            rect.take_right(16.0);
        }
        if self.hint.is_empty() {
            let idle = format!(
                "{}  \u{b7}  Hold a key {} to change the style for a moment  \u{b7}  Ctrl+Z undoes", self.look.words,
                if self.kind.is_guitar() { "from C1 to B1" } else { "from C0 to B0" },
            );
            widgets::text_in(&mut ui.p, rect, &idle, Text::new(11.0, t.text_faint));
        } else {
            widgets::text_in(&mut ui.p, rect, &self.hint, Text::new(11.0, t.text_dim));
        }
    }

    /// Something moves by itself. `poll` then has a frame drawn 30 times a second, which looks
    /// smooth and costs a laptop half of what every refresh of the screen would.
    fn animating(&self) -> bool {
        !self.hold && (self.playing || self.level.iter().any(|l| *l > 0.0) || self.stage.is_moving())
    }
}

impl Drop for Editor {
    fn drop(&mut self) {
        // The window is closing in the middle of something: its end will never come.
        self.release_throw();
        self.release_bend();
        self.core.release_pointer();
        self.core.let_ring();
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
            || ((sounds(&tel) || sounds(&self.tel)) && tel != self.tel)
            || self.animating()
            || self.drawn.iter().zip(0..).any(|(drawn, i)| self.core.params.get(i).to_bits() != *drawn)
            || self.notice.as_ref().is_some_and(|(_, until)| *until < self.time + 0.05)
            || self.clipped_at.is_some()
    }

    fn frame(&mut self, ui: &mut Ui) {
        ui.theme = &self.look.theme;
        ui.p.rect(ui.bounds, ui.theme.bg);
        self.refresh(ui);
        self.hint.clear();
        if let Some(typing) = &mut self.typing {
            typing.seen = false;
        }
        self.shortcuts(ui);
        let a = areas(ui.bounds);
        self.top_bar(ui, a.top);
        self.stage(ui, a.stage);
        if matches!(self.overlay, Overlay::Presets(_)) {
            self.presets_panel(ui, Rect::new(a.styles.x, a.styles.y, a.styles.w, a.groove.bottom() - a.styles.y));
        } else {
            self.style_pads(ui, a.styles);
            self.panels(ui, a.panels);
            self.groove_panel(ui, a.groove);
        }
        self.keys_strip(ui, a.keys);
        self.hint_line(ui, a.hint);
        if self.typing.as_ref().is_some_and(|typing| !typing.seen) {
            self.typing = None;
        }
        // Nothing holds the button any more: whatever was being dragged has ended, even if the
        // control it was on is no longer there to notice.
        if !ui.input.down {
            self.turn = None;
            self.groove.drag = None;
            self.stage.drag = None;
            self.release_throw();
            self.release_bend();
            if self.core.pointer_key().is_some() {
                self.core.release_pointer();
            }
            self.let_go();
            if !ui.editing_text() {
                self.end_gesture();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::looks;
    use string_engine::params::{echo, ECHO};

    #[test]
    fn the_regions_fill_the_window_without_overlapping() {
        let a = areas(Rect::new(0.0, 0.0, WIDTH, HEIGHT));
        let regions = [a.top, a.stage, a.styles, a.panels, a.groove, a.keys, a.hint];
        for (n, r) in regions.iter().enumerate() {
            assert!(r.x >= 0.0 && r.right() <= WIDTH, "{r:?}");
            assert!(r.y >= MARGIN - 0.01 && r.bottom() <= HEIGHT - 5.0, "{r:?}");
            for s in &regions[n + 1..] {
                let overlap = r.intersect(s);
                assert!(overlap.w * overlap.h == 0.0, "{r:?} and {s:?}");
            }
        }
        assert!(a.groove.h >= 140.0, "room for the steps: {}", a.groove.h);
    }

    fn editor(kind: Kind) -> (Arc<Core>, Editor) {
        let core = Core::with_folder(kind, None);
        (core.clone(), Editor::new(core, looks::of(kind)))
    }

    #[test]
    fn closing_the_window_lets_go_of_everything() {
        let (core, mut editor) = editor(Kind::Roots);
        core.pitch_bend(0.7);
        editor.wheels.bend = 0.7;
        core.press_pointer(40, 1.0);
        core.hold_keys(&[33]);
        let throw = ECHO.at(echo::THROW);
        editor.grab(throw);
        core.param_edit(throw, Edit::Value(1.0));
        editor.throwing = true;
        drop(editor);
        let mut commands = Vec::new();
        core.take_commands(&mut commands);
        use crate::core::Command::*;
        for end in [Bend(0.0), NoteOff(40), LetRing] {
            assert!(commands.contains(&end), "{end:?} in {commands:?}");
        }
        assert!(core.params.get(throw) == 0.0 && !core.is_holding() && core.pointer_key().is_none());
        assert!(!core.can_undo(), "a throw leaves nothing to undo");
        core.shutdown();
    }

    #[test]
    fn a_new_sound_takes_the_old_one_out_of_the_hand() {
        let (core, mut editor) = editor(Kind::Wacka);
        editor.grab(3);
        editor.begin_gesture();
        editor.throwing = true;
        editor.typing = Some(knobs::Typing { index: 3, text: String::new(), seen: true });
        editor.groove.name = Some("x".into());
        editor.groove.drag = Some(groove::Drag::Length(1));
        editor.stage.drag = Some(stage::Drag::Palm);
        editor.drop_all();
        assert!(editor.param_drag.is_empty() && !editor.gesture && !editor.throwing);
        assert!(editor.typing.is_none() && editor.groove.name.is_none() && editor.groove.drag.is_none() && editor.stage.drag.is_none());
        core.shutdown();
    }
}
