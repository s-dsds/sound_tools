//! The editor window.
//!
//! Top: the preset, undo, resample, the output. Below it one of three pages: the sound sources
//! and filters, the effects, or the modulation matrix. Always there: the dock with every
//! modulation source, the macros, and a keyboard with the wheels and the playing controls. The
//! line at the bottom explains whatever is under the pointer.
//!
//! Sources are dragged from the dock (or the macros) onto knobs, see `wiring`. Parameters are
//! changed through [`Core::param_edit`] so the host can record them, everything else through
//! [`Core::edit`]; drags open a gesture so that one drag is one undo step.

mod chaos_view;
mod curve_edit;
mod curve_view;
mod dock;
mod effects;
mod env_view;
mod filters;
mod fx_views;
mod import;
mod keys;
mod knobs;
mod lane_edit;
mod lane_view;
mod links;
mod look;
mod macros;
mod matrix;
mod osc;
mod presets;
mod response;
mod steps_view;
mod tables;
mod top;
mod wiring;

use crate::core::{Core, Notice};
use bass_engine::params::PARAMS;
use bass_engine::patch::{Fx, LFOS};
use bass_engine::{Patch, Source, Telemetry};
use plugin_kit::Edit;
use std::sync::Arc;
use ui_kit::{Align, App, Key, Rect, Shortcut, Text, Ui};

pub const WIDTH: f32 = 1280.0;
pub const HEIGHT: f32 = 800.0;

const MARGIN: f32 = 10.0;
const GAP: f32 = 8.0;
const TOP_H: f32 = 46.0;
const PAGE_H: f32 = 378.0;
const KEYS_H: f32 = 56.0;
const HINT_H: f32 = 16.0;
const MACROS_W: f32 = 236.0;
/// How long a message stays, in seconds.
const NOTICE_SECONDS: f64 = 6.0;
/// How long the meter remembers that the output hit the ceiling.
const CLIP_SECONDS: f64 = 1.5;
/// Without news from the engine for this long, nothing plays any more.
const STALE_SECONDS: f64 = 0.25;

/// What fills the middle of the window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    Sound,
    Effects,
    Matrix,
}

/// Which modulation source the dock shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tab {
    Wobble,
    Steps,
    /// 0..4.
    Lfo(usize),
    /// 0..3.
    Env(usize),
    Chaos,
}

impl Tab {
    pub const ALL: [Tab; 10] =
        [Tab::Wobble, Tab::Steps, Tab::Lfo(0), Tab::Lfo(1), Tab::Lfo(2), Tab::Lfo(3), Tab::Env(0), Tab::Env(1), Tab::Env(2), Tab::Chaos];

    pub fn source(self) -> Source {
        match self {
            Tab::Wobble => Source::Wobble,
            Tab::Steps => Source::Steps,
            Tab::Lfo(i) => [Source::Lfo1, Source::Lfo2, Source::Lfo3, Source::Lfo4][i % LFOS],
            Tab::Env(i) => [Source::Env1, Source::Env2, Source::Env3][i % 3],
            Tab::Chaos => Source::Chaos,
        }
    }
}

/// What covers the page (or more).
enum Overlay {
    None,
    Presets(Box<presets::Panel>),
    /// The wavetables, for this oscillator.
    Tables(tables::Picker),
    /// An audio file to make a wavetable of, for this oscillator.
    Import(Box<import::Panel>),
}

/// The window's regions.
struct Areas {
    top: Rect,
    page: Rect,
    dock: Rect,
    macros: Rect,
    keys: Rect,
    hint: Rect,
}

fn areas(bounds: Rect) -> Areas {
    let mut area = bounds.inset(MARGIN);
    let top = area.take_top(TOP_H);
    area.take_top(GAP);
    let page = area.take_top(PAGE_H);
    area.take_top(GAP);
    let hint = area.take_bottom(HINT_H - 4.0);
    area.take_bottom(6.0);
    let keys = area.take_bottom(KEYS_H);
    area.take_bottom(GAP);
    let macros = area.take_right(MACROS_W);
    area.take_right(GAP);
    Areas { top, page, dock: area, macros, keys, hint }
}

/// Where things are in a window of the default size, for tests that drive it with a pointer.
pub mod spots {
    use super::*;

    fn areas() -> Areas {
        super::areas(Rect::new(0.0, 0.0, WIDTH, HEIGHT))
    }
    /// The knob of the first filter's cutoff.
    pub fn cutoff() -> Rect {
        filters::layout(areas().page).cards[0].knob(0)
    }
    /// The dock's tab of a source.
    pub fn tab(tab: Tab) -> Rect {
        dock::tab_rect(areas().dock, tab)
    }
}

pub struct Editor {
    core: Arc<Core>,
    /// The sound without its parameter values, and the revision it is from.
    doc: Arc<Patch>,
    revision: Option<u64>,
    /// Which loaded sound that is.
    sound: u64,
    /// For every parameter, the slots that move it.
    links: Vec<Vec<usize>>,
    tel: Telemetry,
    /// A note sounds and the engine reports.
    playing: bool,
    heard_at: f64,
    /// Take the last report for a living one (development snapshots).
    hold: bool,
    /// The parameter values drawn last.
    drawn: Vec<u64>,
    /// Output level shown, falling after peaks.
    level: [f32; 2],
    /// When the output last hit the ceiling.
    clipped_at: Option<f64>,
    time: f64,
    hint: String,
    notice: Option<(Notice, f64)>,
    page: Page,
    tab: Tab,
    overlay: Overlay,
    /// An undo gesture is open.
    gesture: bool,
    /// Parameters whose gesture with the host is open.
    param_drag: Vec<usize>,
    turn: Option<knobs::Turn>,
    typing: Option<knobs::Typing>,
    wire: Option<wiring::Wire>,
    menu: Option<wiring::KnobMenu>,
    /// What the menu open on the matrix page is for.
    picking: Option<matrix::Picking>,
    /// The slot whose amount was changed last.
    touched: Option<usize>,
    lane: lane_view::View,
    curve: curve_view::View,
    steps_last: Option<usize>,
    chaos: chaos_view::View,
    tables: tables::Drawings,
    /// The effect being dragged to another place.
    moving_fx: Option<Fx>,
    /// The macro name being typed.
    macro_name: Option<(usize, String)>,
    /// Give the keyboard to the name of the preset to save.
    focus_name: bool,
    /// How much Randomize changes.
    randomness: f32,
    seed: u64,
    wheels: keys::Wheels,
}

impl Editor {
    pub fn new(core: Arc<Core>) -> Self {
        // Any start will do, as long as it is not always the same.
        let seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |d| d.as_nanos() as u64);
        Self {
            doc: core.doc(),
            revision: None,
            sound: core.sound_id(),
            links: vec![Vec::new(); PARAMS],
            tel: Telemetry::default(),
            playing: false,
            heard_at: f64::NEG_INFINITY,
            hold: false,
            drawn: vec![0; PARAMS],
            level: [0.0; 2],
            clipped_at: None,
            time: 0.0,
            hint: String::new(),
            notice: None,
            page: Page::Sound,
            tab: Tab::Wobble,
            overlay: Overlay::None,
            gesture: false,
            param_drag: Vec::new(),
            turn: None,
            typing: None,
            wire: None,
            menu: None,
            picking: None,
            touched: None,
            lane: lane_view::View::default(),
            curve: curve_view::View::default(),
            steps_last: None,
            chaos: chaos_view::View::default(),
            tables: tables::Drawings::default(),
            moving_fx: None,
            macro_name: None,
            focus_name: false,
            randomness: 0.35,
            seed,
            wheels: keys::Wheels::default(),
            core,
        }
    }

    // ---- for development snapshots ------------------------------------------------------------

    pub fn show_page(&mut self, page: Page) {
        self.page = page;
    }

    pub fn show_tab(&mut self, tab: Tab) {
        self.tab = tab;
    }

    /// Opens the preset browser, ready to save if `save`.
    pub fn show_presets(&mut self, save: bool) {
        self.open_presets(save);
    }

    /// Opens the wavetables for an oscillator.
    pub fn show_tables(&mut self, osc: usize) {
        self.overlay = Overlay::Tables(tables::Picker::new(osc));
    }

    /// Opens the file browser for an oscillator's wavetable.
    pub fn show_import(&mut self, osc: usize) {
        self.overlay = Overlay::Import(Box::new(import::Panel::new(osc)));
    }

    /// Goes on showing the engine's last report as if a note were held.
    pub fn hold_report(&mut self) {
        self.hold = true;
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
        self.links = links::by_param(&self.doc.slots);
        if self.touched.is_some_and(|i| i >= self.doc.slots.len()) {
            self.touched = None;
        }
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
        self.wire = None;
        self.menu = None;
        self.picking = None;
        self.touched = None;
        self.lane.drag = None;
        self.curve.hold = None;
        self.steps_last = None;
        self.moving_fx = None;
        self.macro_name = None;
        self.let_go();
        self.end_gesture();
    }

    fn hovering(&self, ui: &Ui, rect: Rect) -> bool {
        ui.input.mouse_in && rect.contains(ui.input.mouse) && !ui.menu_is_open() && !self.wiring()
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

    /// The value (0..=1, or -1..=1) of a source now; None while nothing plays.
    fn source_now(&self, source: Source) -> Option<f32> {
        self.playing.then(|| self.tel.sources[source.index()]).filter(|v| v.is_finite())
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
        if let Some(notice) = self.core.take_notice() {
            self.notify(notice.text, notice.error);
        }
        let tel = self.core.telemetry.load();
        if tel != self.tel {
            self.tel = tel;
            self.heard_at = self.time;
        }
        self.playing = self.tel.voices > 0 && (self.hold || self.time - self.heard_at < STALE_SECONDS);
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
        const IDLE: &str = "Drag a coloured tab onto a knob to modulate it  \u{b7}  Right click a knob for its connections  \u{b7}  Keys C6 to B6 play the wobble speed  \u{b7}  Ctrl+Z undoes";
        let t = ui.theme;
        let mut rect = rect;
        if let Some((notice, _)) = &self.notice {
            let style = Text::new(11.0, if notice.error { t.danger } else { look::LIME }).bold();
            let shown = look::fit(&ui.p, &notice.text, style, rect.w * 0.55);
            let w = ui.p.text_width(&shown, style);
            ui.p.text_in(rect.take_right(w + 2.0), &shown, style.align(Align::Right));
            rect.take_right(16.0);
        }
        let (text, color) = if self.hint.is_empty() { (IDLE, t.text_faint) } else { (self.hint.as_str(), t.text_dim) };
        look::text_in(&mut ui.p, rect, text, Text::new(11.0, color));
    }

    /// Something moves by itself. `poll` then has a frame drawn 30 times a second, which looks
    /// smooth and costs a laptop half of what every refresh of the screen would.
    fn animating(&self) -> bool {
        (self.playing && !self.hold) || self.level.iter().any(|l| *l > 0.0) && !self.hold || self.core.task().is_some()
    }

    fn middle(&mut self, ui: &mut Ui, a: &Areas) {
        if !matches!(self.overlay, Overlay::None) {
            ui.own_keys(&[Key::Escape]);
        }
        match self.overlay {
            Overlay::Presets(_) => {
                let area = Rect::new(a.page.x, a.page.y, a.page.w, a.dock.bottom() - a.page.y);
                self.presets_panel(ui, area);
                return;
            }
            Overlay::Tables(_) => self.table_picker(ui, a.page),
            Overlay::Import(_) => self.import_panel(ui, a.page),
            Overlay::None => match self.page {
                Page::Sound => self.sound_page(ui, a.page),
                Page::Effects => self.effects_page(ui, a.page),
                Page::Matrix => self.matrix_page(ui, a.page),
            },
        }
        self.dock(ui, a.dock);
        self.macros_panel(ui, a.macros);
    }

    /// Oscillators, sub and noise, filters.
    fn sound_page(&mut self, ui: &mut Ui, area: Rect) {
        let mut rest = area;
        rest.take_right(filters::WIDTH);
        rest.take_right(GAP);
        let small = rest.take_right(osc::SMALL_W);
        rest.take_right(GAP);
        for i in 0..bass_engine::patch::OSCS {
            self.osc_card(ui, rest.column(i, bass_engine::patch::OSCS, GAP), i);
        }
        self.sub_card(ui, small.row(0, 2, GAP));
        self.noise_card(ui, small.row(1, 2, GAP));
        self.filters(ui, area);
    }
}

impl Drop for Editor {
    fn drop(&mut self) {
        // The window is closing in the middle of something: its end will never come.
        self.release_bend();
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
            || self.playing
            || ((tel.voices > 0 || self.tel.voices > 0) && tel != self.tel)
            || self.animating()
            || self.drawn.iter().zip(0..).any(|(drawn, i)| self.core.params.get(i).to_bits() != *drawn)
            || self.notice.as_ref().is_some_and(|(_, until)| *until < self.time + 0.05)
            || self.clipped_at.is_some()
    }

    fn frame(&mut self, ui: &mut Ui) {
        ui.theme = &look::THEME;
        ui.p.rect(ui.bounds, ui.theme.bg);
        self.refresh(ui);
        self.hint.clear();
        if let Some(typing) = &mut self.typing {
            typing.seen = false;
        }
        self.start_wiring_frame();
        self.shortcuts(ui);
        let a = areas(ui.bounds);
        self.top_bar(ui, a.top);
        self.middle(ui, &a);
        self.keys_strip(ui, a.keys);
        self.knob_menu_result(ui);
        self.finish_wiring(ui);
        self.hint_line(ui, a.hint);
        if self.typing.as_ref().is_some_and(|typing| !typing.seen) {
            self.typing = None;
        }
        if !ui.editing_text() {
            self.macro_name = None;
        }
        // Nothing holds the button any more: whatever was being dragged has ended, even if the
        // control it was on is no longer there to notice.
        if !ui.input.down {
            self.turn = None;
            self.wire = None;
            self.moving_fx = None;
            self.lane.drag = None;
            self.curve.hold = None;
            self.release_bend();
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

    #[test]
    fn the_regions_fill_the_window_without_overlapping() {
        let a = areas(Rect::new(0.0, 0.0, WIDTH, HEIGHT));
        let regions = [a.top, a.page, a.dock, a.macros, a.keys, a.hint];
        for (n, r) in regions.iter().enumerate() {
            assert!(r.x >= MARGIN - 0.01 && r.right() <= WIDTH - MARGIN + 0.01, "{r:?}");
            assert!(r.y >= MARGIN - 0.01 && r.bottom() <= HEIGHT - MARGIN + 0.01, "{r:?}");
            for s in &regions[n + 1..] {
                let overlap = r.intersect(s);
                assert!(overlap.w * overlap.h == 0.0, "{r:?} and {s:?}");
            }
        }
        assert!(a.dock.h >= 250.0, "room for the wobble lane: {}", a.dock.h);
    }

    #[test]
    fn closing_the_window_lets_go_of_the_pitch_wheel() {
        let core = Core::with_folder(None);
        let mut editor = Editor::new(Arc::clone(&core));
        core.pitch_bend(0.7);
        editor.wheels.bend = 0.7;
        drop(editor);
        let mut commands = Vec::new();
        core.take_commands(&mut commands);
        assert_eq!(commands.last(), Some(&crate::core::Command::Bend(0.0)));
        core.shutdown();
    }

    #[test]
    fn a_new_sound_takes_the_old_one_out_of_the_hand() {
        let core = Core::with_folder(None);
        let mut editor = Editor::new(Arc::clone(&core));
        editor.grab(3);
        editor.begin_gesture();
        editor.touched = Some(0);
        editor.typing = Some(knobs::Typing { index: 3, text: String::new(), seen: true });
        editor.macro_name = Some((0, "x".into()));
        editor.lane.drag = Some((0, lane_edit::Edge::High));
        editor.drop_all();
        assert!(editor.param_drag.is_empty() && !editor.gesture && editor.touched.is_none());
        assert!(editor.typing.is_none() && editor.macro_name.is_none() && editor.lane.drag.is_none());
        core.shutdown();
    }

    #[test]
    fn every_tab_shows_a_source_of_its_own() {
        let mut sources: Vec<usize> = Tab::ALL.iter().map(|t| t.source().index()).collect();
        sources.dedup();
        assert_eq!(sources.len(), Tab::ALL.len());
        assert_eq!(Tab::Lfo(9).source(), Source::Lfo2, "whatever the number");
    }
}
