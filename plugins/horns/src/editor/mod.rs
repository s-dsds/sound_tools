//! The editor window.
//!
//! The section stands on a stage: three bells one drags to their places. Beside it the chosen
//! player's dynamics, from the softest to the loudest velocity. Below, how notes are played: one
//! note drawn as a band whose height is its pitch and whose thickness is the breath, with a handle
//! wherever there is something to shape. Then what the section does together, and a keyboard.
//!
//! Parameters are changed through [`Core::param_edit`], so the host can record them; one drag is
//! one undo step.

mod controls;
mod dynamics;
mod keys;
mod note;
mod stage;
mod top;

use crate::core::{Core, PresetId};
use dsp_kit::spec::Spec;
use horns_engine::gesture::{Lead, Style};
use horns_engine::params::{self, table, Values, PLAYERS};
use horns_engine::Telemetry;
use plugin_kit::Edit;
use std::sync::Arc;
use ui_kit::{Align, App, Color, Key, Pos, Rect, Shortcut, Text, Ui};

pub const WIDTH: f32 = 1040.0;
pub const HEIGHT: f32 = 760.0;

const MARGIN: f32 = 12.0;
const GAP: f32 = 8.0;
/// Without news from the engine for this long, nothing plays any more.
const STALE_SECONDS: f64 = 0.25;
/// How long a message stays.
const NOTICE_SECONDS: f64 = 6.0;

/// Brass, darker brass, reed.
const COLORS: [Color; PLAYERS] = [Color::hex(0xf5c04a), Color::hex(0xe8824a), Color::hex(0x5cc8a8)];

/// The window's regions.
struct Areas {
    top: Rect,
    stage: Rect,
    player: Rect,
    note: Rect,
    section: Rect,
    keys: Rect,
    hint: Rect,
}

fn areas(bounds: Rect) -> Areas {
    let mut area = bounds.inset(MARGIN);
    let top = area.take_top(36.0);
    area.take_top(GAP);
    let mut upper = area.take_top(252.0);
    area.take_top(GAP);
    let player = upper.take_right(392.0);
    upper.take_right(GAP);
    let hint = area.take_bottom(14.0);
    area.take_bottom(6.0);
    let keys = area.take_bottom(50.0);
    area.take_bottom(GAP);
    let section = area.take_bottom(112.0);
    area.take_bottom(GAP);
    Areas { top, stage: upper, player, note: area, section, keys, hint }
}

pub struct Editor {
    core: Arc<Core>,
    /// Everything as it is in this frame.
    values: Values,
    tel: Telemetry,
    heard_at: f64,
    playing: bool,
    /// Take the last report for a living one (development snapshots).
    hold: bool,
    revision: Option<u64>,
    level: [f32; 2],
    time: f64,
    hint: String,
    notice: Option<(String, f64)>,
    /// The player whose settings are shown.
    chosen: usize,
    /// Parameters whose gesture with the host is open.
    held: Vec<usize>,
    /// The name being typed to save a preset, and the preset it was started from.
    saving: Option<String>,
    named: Option<PresetId>,
}

impl Editor {
    pub fn new(core: Arc<Core>) -> Self {
        let mut editor = Self {
            values: params::defaults(),
            tel: Telemetry::default(),
            heard_at: f64::NEG_INFINITY,
            playing: false,
            hold: false,
            revision: None,
            level: [0.0; 2],
            time: 0.0,
            hint: String::new(),
            notice: None,
            chosen: 0,
            held: Vec::new(),
            saving: None,
            named: core.preset(),
            core,
        };
        editor.read();
        editor.chosen = (0..PLAYERS).find(|who| editor.style(*who).on).unwrap_or(0);
        editor
    }

    /// Shows player `who` (0..3), as if clicked. For development snapshots.
    pub fn choose(&mut self, who: usize) {
        self.chosen = who.min(PLAYERS - 1);
    }

    /// Goes on showing the engine's last report as if a note were held.
    pub fn hold_report(&mut self) {
        self.hold = true;
    }

    fn read(&mut self) {
        crate::params::read(&self.core.params, &mut self.values);
    }

    fn style(&self, who: usize) -> Style {
        Style::read(&self.values, who)
    }

    fn lead(&self) -> Lead {
        Lead::read(&self.values)
    }

    fn spec(index: usize) -> &'static Spec {
        &table()[index].spec
    }

    /// Where a value is in its range, 0..=1.
    fn place(&self, index: usize) -> f32 {
        Self::spec(index).to_normalized(self.values[index])
    }

    fn text(&self, index: usize) -> String {
        self.core.params.def(index).text(f64::from(self.values[index]))
    }

    // ---- changing -----------------------------------------------------------------------------

    /// The user takes hold of a parameter: the host hears of it until [`Editor::let_go`].
    fn grab(&mut self, index: usize) {
        self.core.param_edit(index, Edit::Begin);
        self.held.push(index);
    }

    fn turn(&mut self, index: usize, value: f32) {
        self.values[index] = Self::spec(index).sanitize(value);
        self.core.param_edit(index, Edit::Value(f64::from(self.values[index])));
    }

    fn let_go(&mut self) {
        for index in self.held.drain(..) {
            self.core.param_edit(index, Edit::End);
        }
    }

    /// A single click or turn of the wheel.
    fn set(&mut self, index: usize, value: f32) {
        self.values[index] = Self::spec(index).sanitize(value);
        self.core.param_set(index, f64::from(self.values[index]));
    }

    fn hover(&mut self, ui: &Ui, rect: Rect, hint: &str) {
        if self.held.is_empty() && ui.hovers(rect) {
            hint.clone_into(&mut self.hint);
        }
    }

    fn notify(&mut self, text: impl Into<String>) {
        self.notice = Some((text.into(), self.time + NOTICE_SECONDS));
    }

    // ---- each frame ---------------------------------------------------------------------------

    fn refresh(&mut self, ui: &Ui) {
        self.time = ui.input.time;
        self.revision = Some(self.core.revision());
        self.read();
        self.follow();
        let tel = self.core.telemetry.load();
        if tel != self.tel {
            self.tel = tel;
            self.heard_at = self.time;
        }
        self.playing = self.tel.players.iter().any(|p| p.key.is_some()) && (self.hold || self.time - self.heard_at < STALE_SECONDS);
        let mut peaks = self.core.take_peaks();
        if self.hold {
            peaks = self.tel.peak;
        }
        let fall = (-4.0 * ui.input.dt.clamp(0.0, 0.5)).exp();
        for (shown, peak) in self.level.iter_mut().zip(peaks) {
            *shown = (*shown * fall).max(if peak.is_finite() { peak } else { 0.0 });
            if *shown < 1e-4 {
                *shown = 0.0;
            }
        }
        if self.notice.as_ref().is_some_and(|(_, until)| *until < self.time) {
            self.notice = None;
        }
    }

    /// A host or undo loads sounds too: saving under the old name would write over another one.
    fn follow(&mut self) {
        let sound = self.core.preset();
        if self.named != sound {
            self.named = sound;
            if let Some(name) = &mut self.saving {
                *name = self.core.name().0;
            }
        }
    }

    fn shortcuts(&mut self, ui: &Ui) {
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
        self.read();
    }

    fn hint_line(&self, ui: &mut Ui, rect: Rect) {
        const IDLE: &str = "Drag the bells to place the players, and the handles to shape how they play  \u{b7}  Double click a handle to reset it  \u{b7}  Ctrl+Z undoes";
        let t = ui.theme;
        if let Some((notice, _)) = &self.notice {
            ui.p.text_in(rect, notice, Text::new(11.0, t.accent).bold().align(Align::Right));
        }
        let (text, color) = if self.hint.is_empty() { (IDLE, t.text_faint) } else { (self.hint.as_str(), t.text_dim) };
        ui.p.text_in(rect, text, Text::new(11.0, color));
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
            || self.playing && !self.hold
            || !self.hold && self.core.telemetry.load() != self.tel
            || !self.hold && self.level.iter().any(|l| *l > 0.0)
            || self.notice.is_some()
            || self.values.iter().enumerate().any(|(i, v)| self.core.params.get(i) as f32 != *v)
    }

    fn frame(&mut self, ui: &mut Ui) {
        ui.p.rect(ui.bounds, ui.theme.bg);
        self.refresh(ui);
        self.hint.clear();
        self.shortcuts(ui);
        let a = areas(ui.bounds);
        self.top_bar(ui, a.top);
        self.stage(ui, a.stage);
        self.player_card(ui, a.player);
        self.note_card(ui, a.note);
        self.section_card(ui, a.section);
        self.keyboard(ui, a.keys);
        self.hint_line(ui, a.hint);
        // Nothing holds the button any more: whatever was being dragged has ended, even if the
        // control it was on is no longer there to notice.
        if !ui.input.down {
            self.let_go();
        }
    }
}

/// A round handle to drag. The parts under it must ask for the pointer after it.
fn draw_handle(ui: &mut Ui, at: Pos, color: Color, active: bool) {
    ui.p.circle(at, if active { 8.0 } else { 6.5 }, ui.theme.bg);
    ui.p.circle(at, if active { 6.5 } else { 5.0 }, if active { Color::WHITE } else { color });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sound_loaded_from_outside_brings_its_name_for_saving() {
        let core = Core::with_folder(None);
        let mut editor = Editor::new(Arc::clone(&core));
        editor.saving = Some("half a na".into());
        editor.follow();
        assert_eq!(editor.saving.as_deref(), Some("half a na"), "what is being typed stays");
        core.load_preset(&PresetId::Factory(3)).unwrap();
        editor.follow();
        assert_eq!(editor.saving, Some(core.name().0));
        core.shutdown();
    }

    #[test]
    fn the_regions_fill_the_window_without_overlapping() {
        let a = areas(Rect::new(0.0, 0.0, WIDTH, HEIGHT));
        let regions = [a.top, a.stage, a.player, a.note, a.section, a.keys, a.hint];
        for (n, r) in regions.iter().enumerate() {
            assert!(r.x >= MARGIN - 0.01 && r.right() <= WIDTH - MARGIN + 0.01 && r.bottom() <= HEIGHT - MARGIN + 0.01, "{r:?}");
            for s in &regions[n + 1..] {
                let overlap = r.intersect(s);
                assert!(overlap.w * overlap.h == 0.0, "{r:?} and {s:?}");
            }
        }
        assert!(a.note.h > 200.0, "room for the note: {}", a.note.h);
    }

    #[test]
    fn it_opens_on_a_player_who_plays_and_closing_ends_a_drag() {
        let core = Core::with_folder(None);
        let at = |key| params::index_of(key).unwrap();
        core.param_set(at("trumpet_on"), 0.0);
        let mut editor = Editor::new(Arc::clone(&core));
        assert_eq!(editor.chosen, 1);
        editor.grab(at("air"));
        editor.turn(at("air"), 0.9);
        drop(editor);
        assert!(core.undo(), "the drag has become a step");
        assert_eq!(core.params.get(at("air")) as f32, params::defaults()[at("air")]);
    }
}
