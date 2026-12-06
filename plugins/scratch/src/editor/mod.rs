//! The editor window.
//!
//! Top to bottom: header, the sample with its cues, the move list beside the move editor, and
//! the row of live controls.

mod lanes;
mod settings;
mod wave;

use crate::core::{Command, Core, Loaded, SampleStatus};
use crate::doc::{Document, MAX_MOVES};
use crate::params;
use plugin_kit::browser::{is_audio_file, Browser, BrowserAction};
use plugin_kit::Edit;
use scratch_engine::{pass_seconds, preview, Preview, KeyMode, MoveDef, Shape, Telemetry};
use std::path::PathBuf;
use std::sync::Arc;
use ui_kit::{Align, App, Color, KnobStyle, MouseCursor, Pos, Rect, Slide, Text, Ui};
use wave::View;

pub const WIDTH: f32 = 980.0;
pub const HEIGHT: f32 = 680.0;

const LENGTHS: [(&str, f32); 7] = [("1/4 beat", 0.25), ("1/2 beat", 0.5), ("1 beat", 1.0), ("2 beats", 2.0), ("4 beats", 4.0), ("8 beats", 8.0), ("16 beats", 16.0)];
const MODES: [(&str, KeyMode); 3] = [("Loop while held", KeyMode::Loop), ("Play once", KeyMode::OneShot), ("Stop on release", KeyMode::Gate)];
const STROKE_RANGE: (f32, f32) = (10.0, 2000.0);

/// Points in the ghost lines; the lanes are a few hundred pixels wide.
const GHOST_POINTS: usize = 400;

/// The move preview for one combination of move and knobs, so it is only recomputed on change.
struct Ghost {
    key: (MoveDef, scratch_engine::Controls, f64),
    preview: Preview,
    seconds: f64,
}

pub struct Editor {
    core: Arc<Core>,
    /// Copy of the document, refreshed whenever the core's revision changes.
    doc: Document,
    revision: Option<u64>,
    sample: Option<Loaded>,
    status: SampleStatus,
    sample_path: Option<PathBuf>,
    telemetry: Telemetry,
    view: View,
    selected: usize,
    browser: Option<Browser>,
    /// The settings panel is open in place of the move editor.
    settings_open: bool,
    last_dir: Option<PathBuf>,
    /// Key of the move being auditioned with the mouse.
    audition: Option<u8>,
    /// Help for whatever is under the pointer, collected while the frame is built.
    hint: &'static str,
    ghost: Option<Ghost>,
    /// Parameter values and tempo as of the last frame drawn.
    drawn_params: [u64; params::DEFS.len() + 1],
    /// Waveform window to show instead of the whole file (development snapshots).
    pinned_view: Option<(f64, f64)>,
    /// The hint collected by the previous frame; this is what the hint line draws.
    shown_hint: &'static str,
}

impl Editor {
    pub fn new(core: Arc<Core>) -> Self {
        Self {
            doc: Document::default(),
            revision: None,
            sample: None,
            status: SampleStatus::Empty,
            sample_path: None,
            telemetry: Telemetry::default(),
            view: View { start: 0.0, span: 1.0 },
            selected: 0,
            browser: None,
            settings_open: false,
            last_dir: None,
            audition: None,
            hint: "",
            ghost: None,
            drawn_params: [0; params::DEFS.len() + 1],
            pinned_view: None,
            shown_hint: "",
            core,
        }
    }

    /// Shows `span` seconds of the sample from `start` once it is loaded.
    pub fn pin_view(&mut self, start: f64, span: f64) {
        self.pinned_view = Some((start, span));
    }

    /// Everything the host can change behind the editor's back: parameter values and the tempo.
    fn param_state(&self) -> [u64; params::DEFS.len() + 1] {
        let mut state = [0; params::DEFS.len() + 1];
        for (i, slot) in state.iter_mut().enumerate().take(params::DEFS.len()) {
            *slot = self.core.params.get(i).to_bits();
        }
        state[params::DEFS.len()] = self.core.live_bpm().to_bits();
        state
    }

    /// Selects the move shown in the move editor.
    pub fn select_move(&mut self, index: usize) {
        self.selected = index;
    }

    /// Opens the settings panel (closing the file browser).
    pub fn show_settings(&mut self) {
        self.browser = None;
        self.settings_open = true;
    }

    /// Pulls the latest document and sample from the core if anything changed.
    fn refresh(&mut self) {
        let revision = self.core.revision();
        if self.revision == Some(revision) {
            return;
        }
        self.revision = Some(revision);
        self.doc = self.core.document();
        self.status = self.core.status();
        self.sample = self.core.sample();
        let path = self.sample.as_ref().map(|s| s.path.clone());
        if path != self.sample_path {
            self.sample_path = path;
            // A new sample: show all of it.
            self.view = View { start: 0.0, span: self.sample.as_ref().map_or(1.0, |s| s.data.duration().max(0.01)) };
        }
        self.selected = self.selected.min(self.doc.moves.len().saturating_sub(1));
        if let (Some((start, span)), Some(_)) = (self.pinned_view, &self.sample) {
            self.view = View { start, span };
        }
    }

    fn apply(&self, index: usize, slide: Slide) {
        if slide.began {
            self.core.param_edit(index, Edit::Begin);
        }
        if let Some(v) = slide.value {
            self.core.param_edit(index, Edit::Value(self.core.params.def(index).from_normalized(v)));
        }
        if slide.ended {
            self.core.param_edit(index, Edit::End);
        }
    }

    fn param_knob(&self, ui: &mut Ui, index: usize, rect: Rect, color: Color, bipolar: bool) {
        let p = &self.core.params;
        let def = p.def(index);
        let text = def.text(p.get(index));
        let style = KnobStyle { label: def.name, value_text: &text, bipolar, color };
        let slide = ui.knob(Ui::id_n(Ui::id("param"), index), rect, p.normalized(index), def.to_normalized(def.default), style);
        self.apply(index, slide);
    }

    fn param_toggle(&self, ui: &mut Ui, index: usize, rect: Rect, color: Color) {
        let on = self.core.params.get(index) >= 0.5;
        if ui.toggle(Ui::id_n(Ui::id("param"), index), rect, self.core.params.def(index).name, on, color) {
            self.core.param_set(index, if on { 0.0 } else { 1.0 });
        }
    }

    fn header(&mut self, ui: &mut Ui, mut rect: Rect) {
        let t = ui.theme;
        let title = rect.take_left(118.0);
        ui.p.circle(Pos::new(title.x + 9.0, title.y + title.h * 0.5), 7.0, t.accent);
        ui.p.circle(Pos::new(title.x + 9.0, title.y + title.h * 0.5), 2.0, t.bg);
        ui.p.text_in(Rect::new(title.x + 24.0, title.y, title.w - 24.0, title.h), "SCRATCH", Text::new(t.font_large, t.text).bold());

        let load = rect.take_left(74.0).centered(74.0, 28.0);
        if ui.button_ex(Ui::id("load"), load, "Load", self.browser.is_some(), t.accent) {
            self.settings_open = false;
            self.browser = match self.browser.take() {
                Some(_) => None,
                None => Some(Browser::new(self.sample_path.as_deref().or(self.last_dir.as_deref().map(|d| d.join("x")).as_deref()))),
            };
        }
        rect.take_left(8.0);
        let settings = rect.take_left(74.0).centered(74.0, 28.0);
        if ui.button_ex(Ui::id("settings"), settings, "Settings", self.settings_open, t.accent) {
            if self.settings_open {
                self.settings_open = false;
            } else {
                self.show_settings();
            }
        }
        rect.take_left(12.0);

        // Right side: tempo.
        let sync = rect.take_right(118.0);
        self.param_toggle(ui, params::SYNC, sync.centered(118.0, 28.0), t.accent2);
        rect.take_right(10.0);
        let bpm = rect.take_right(150.0);
        let synced = self.core.params.get(params::SYNC) >= 0.5;
        if synced {
            ui.p.text_in(bpm, "follows host tempo", Text::new(t.font_small, t.text_faint).align(Align::Right));
        } else {
            let def = self.core.params.def(params::BPM);
            let mut label = bpm;
            let value = label.take_right(64.0);
            let slide = ui.slider(Ui::id("bpm"), label, self.core.params.normalized(params::BPM), def.to_normalized(def.default), t.accent2);
            self.apply(params::BPM, slide);
            ui.p.text_in(value, &def.text(self.core.params.get(params::BPM)), Text::new(t.font_small, t.text_dim).align(Align::Right));
        }
        rect.take_right(12.0);

        let (text, color) = match (&self.status, &self.sample) {
            (SampleStatus::Loading(path), _) => (format!("Loading {} ...", wave::file_name(path)), t.text_dim),
            (SampleStatus::Failed { path, message }, _) => (format!("{}: {}", wave::file_name(path), message), t.danger),
            (_, Some(sample)) => {
                let d = sample.data.duration();
                (format!("{}   {}:{:02}   {:.1} kHz", wave::file_name(&sample.path), (d / 60.0) as u32, (d % 60.0) as u32, sample.data.sample_rate() / 1000.0), t.text_dim)
            }
            _ => ("No sample loaded".to_owned(), t.text_faint),
        };
        ui.p.text_in(rect, &text, Text::new(t.font, color));
    }

    fn move_list(&mut self, ui: &mut Ui, rect: Rect) {
        let t = ui.theme;
        ui.panel(rect);
        let mut inner = rect.inset(10.0);
        ui.caption(inner.take_top(18.0), "MOVES");
        let mut buttons = inner.take_bottom(28.0);
        inner.take_bottom(8.0);

        let row_h = 28.0;
        let scroll_id = Ui::id("moves");
        let offset = ui.scroll(scroll_id, inner, self.doc.moves.len() as f32 * row_h);
        let base = self.doc.settings.move_base;
        let mut select = None;
        for (i, mv) in self.doc.moves.iter().enumerate() {
            let row = Rect::new(inner.x, inner.y + i as f32 * row_h - offset, inner.w - 8.0, row_h - 2.0);
            let visible = row.intersect(&inner);
            if visible.h < row_h * 0.5 {
                continue;
            }
            let key = u8::try_from(usize::from(base) + i).ok().filter(|k| *k < 128);
            // The play button: hold it to audition the move.
            let play = Rect::new(row.x, row.y, 28.0, row.h).intersect(&inner);
            let it = ui.interact(Ui::id_n(Ui::id("move-play"), i), play);
            if let (true, Some(key)) = (it.pressed, key) {
                self.core.send(Command::NoteOn(key));
                self.audition = Some(key);
                select = Some(i);
            }
            if it.hovered {
                ui.set_cursor(MouseCursor::Hand);
            }
            let play_hot = it.hovered || it.held;
            let it = ui.interact(Ui::id_n(Ui::id("move-row"), i), visible);
            if it.pressed {
                select = Some(i);
            }
            let selected = i == self.selected;
            let playing = self.telemetry.active_move == Some(i);
            ui.p.clipped(inner, |p| {
                let fill = if selected { t.control_hover } else if it.hovered { t.control } else { Color::TRANSPARENT };
                p.rrect(row, t.radius - 1.0, fill);
                if selected {
                    p.rrect(Rect::new(row.x, row.y + 5.0, 3.0, row.h - 10.0), 1.5, t.accent);
                }
                let c = Pos::new(row.x + 15.0, row.y + row.h * 0.5);
                let color = if playing { t.accent } else if play_hot { t.text } else { t.text_faint };
                p.polygon(&[Pos::new(c.x - 4.0, c.y - 5.5), Pos::new(c.x + 5.5, c.y), Pos::new(c.x - 4.0, c.y + 5.5)], color);
                let name = Rect::new(row.x + 30.0, row.y, row.w - 74.0, row.h);
                p.text_in(name, &mv.name, Text::new(t.font, if selected { t.text } else { t.text_dim }));
                let key_text = key.map_or_else(|| "-".to_owned(), note_name);
                p.text_in(Rect::new(row.right() - 44.0, row.y, 38.0, row.h), &key_text, Text::new(t.font_small, t.text_faint).align(Align::Right));
            });
        }
        if let Some(i) = select {
            self.selected = i;
        }
        if let Some(key) = self.audition.filter(|_| ui.input.released || !ui.input.down) {
            self.core.send(Command::NoteOff(key));
            self.audition = None;
        }

        let gap = 6.0;
        let third = (buttons.w - 2.0 * gap) / 3.0;
        let selected = self.selected;
        if ui.button(Ui::id("move-new"), buttons.take_left(third), "New") && self.doc.moves.len() < MAX_MOVES {
            self.core.edit(|d| d.moves.push(blank_move(d.moves.len() + 1)));
            self.selected = self.doc.moves.len();
        }
        buttons.take_left(gap);
        if ui.button(Ui::id("move-copy"), buttons.take_left(third), "Copy") && self.doc.moves.len() < MAX_MOVES {
            self.core.edit(|d| {
                if let Some(mut copy) = d.moves.get(selected).cloned() {
                    copy.name = format!("{} copy", copy.name);
                    d.moves.insert(selected + 1, copy);
                }
            });
            self.selected = selected + 1;
        }
        buttons.take_left(gap);
        if ui.button(Ui::id("move-delete"), buttons, "Delete") && self.doc.moves.len() > 1 {
            self.core.edit(|d| {
                if selected < d.moves.len() && d.moves.len() > 1 {
                    d.moves.remove(selected);
                }
            });
        }
    }

    fn move_editor(&mut self, ui: &mut Ui, rect: Rect) {
        let t = ui.theme;
        ui.panel(rect);
        let mut inner = rect.inset(10.0);
        let Some(mut mv) = self.doc.moves.get(self.selected).cloned() else { return };
        let original = mv.clone();

        // ---- settings row ----
        let mut row = inner.take_top(28.0);
        ui.text_field(Ui::id("move-name"), row.take_left(120.0), &mut mv.name, 24);
        row.take_left(8.0);
        let length = LENGTHS.iter().enumerate().min_by(|a, b| (a.1 .1 - mv.length_beats).abs().total_cmp(&(b.1 .1 - mv.length_beats).abs())).map_or(2, |(i, _)| i);
        let labels: Vec<&str> = LENGTHS.iter().map(|(l, _)| *l).collect();
        if let Some(i) = ui.dropdown(Ui::id("move-length"), row.take_left(96.0), &labels, length) {
            mv.length_beats = LENGTHS[i].1;
        }
        row.take_left(8.0);
        let mode = MODES.iter().position(|(_, m)| *m == mv.mode).unwrap_or(0);
        let labels: Vec<&str> = MODES.iter().map(|(l, _)| *l).collect();
        if let Some(i) = ui.dropdown(Ui::id("move-mode"), row.take_left(140.0), &labels, mode) {
            mv.mode = MODES[i].1;
        }
        row.take_left(12.0);
        if ui.toggle(Ui::id("move-from-cue"), row.take_left(112.0), "Start at cue", mv.from_cue, t.accent) {
            mv.from_cue = !mv.from_cue;
        }
        row.take_left(8.0);
        // Stroke: how much audio the record travels at full height.
        let value = row.take_right(54.0);
        ui.p.text_in(row.take_left(44.0), "Stroke", Text::new(t.font_small, t.text_dim));
        let (lo, hi) = STROKE_RANGE;
        let norm = f64::from((mv.stroke_ms / lo).ln() / (hi / lo).ln());
        if let Some(v) = ui.slider(Ui::id("move-stroke"), row, norm, f64::from((170.0f32 / lo).ln() / (hi / lo).ln()), t.accent).value {
            mv.stroke_ms = (lo * (hi / lo).powf(v as f32)).round();
        }
        ui.p.text_in(value, &format!("{:.0} ms", mv.stroke_ms), Text::new(t.font_small, t.text_dim).align(Align::Right));

        // ---- lanes ----
        inner.take_top(8.0);
        let hint = inner.take_bottom(16.0);
        if ui.hovers(inner) {
            self.hint = "pale line: effect of the knobs   double-click: add/remove point   drag a line: bend   right-click a point: shape   Shift: no snap";
        }
        ui.p.text_in(hint, self.shown_hint, Text::new(t.font_small, t.text_faint));
        inner.take_bottom(4.0);
        let fader_rect = inner.take_bottom((inner.h * 0.34).round());
        inner.take_bottom(6.0);
        let controls = params::controls(&self.core.params);
        let bpm = self.core.live_bpm();
        // Only the knobs that shape the preview belong in the key; the rest would recompute it for nothing.
        let shaping = scratch_engine::Controls { motor: false, pitch: 1.0, nudge: 0.0, hand: 0.0, volume: 1.0, ..controls };
        if self.ghost.as_ref().map_or(true, |g| g.key.0 != mv || g.key.1 != shaping || g.key.2 != bpm) {
            let compiled = mv.compile();
            self.ghost = Some(Ghost {
                preview: preview(&compiled, &shaping, bpm, GHOST_POINTS),
                seconds: pass_seconds(&compiled, &shaping, bpm),
                key: (mv.clone(), shaping, bpm),
            });
        }
        let ghost = self.ghost.as_ref();
        let note = ghost.map_or_else(String::new, |g| match g.seconds {
            s if !s.is_finite() => String::new(),
            s if s < 10.0 => format!("{s:.2} s"),
            s => format!("{s:.1} s"),
        });
        let playhead = (self.telemetry.active_move == Some(self.selected)).then_some(self.telemetry.phase);
        let mut changed = lanes::lane(
            ui,
            &lanes::Lane {
                id: Ui::id("lane-record"),
                rect: inner,
                label: "RECORD",
                top: &format!("fwd {:.0} ms", mv.stroke_ms),
                bottom: &format!("back {:.0} ms", mv.stroke_ms),
                lo: -1.0,
                hi: 1.0,
                color: t.accent,
                snap_y: 0.125,
                new_shape: Shape::Smooth,
                filled: false,
                min_points: 2,
                beats: mv.length_beats,
                playhead,
                ghost: ghost.map(|g| g.preview.motion.as_slice()),
                note: &note,
            },
            &mut mv.motion,
        );
        changed |= lanes::lane(
            ui,
            &lanes::Lane {
                id: Ui::id("lane-fader"),
                rect: fader_rect,
                label: "FADER",
                top: "open",
                bottom: "closed",
                lo: 0.0,
                hi: 1.0,
                color: t.accent2,
                snap_y: 0.25,
                new_shape: Shape::Hold,
                filled: true,
                min_points: 1,
                beats: mv.length_beats,
                playhead,
                ghost: ghost.map(|g| g.preview.fader.as_slice()),
                note: "",
            },
            &mut mv.fader,
        );
        if changed || mv != original {
            let selected = self.selected;
            // Keep our copy in step so the next frame draws the edit without waiting for a refresh.
            self.doc.moves[selected] = mv.clone();
            self.core.edit(move |d| {
                if let Some(slot) = d.moves.get_mut(selected) {
                    *slot = mv;
                }
            });
        }
    }

    fn controls(&mut self, ui: &mut Ui, rect: Rect) {
        let t = ui.theme;
        ui.panel(rect);
        let mut inner = rect.inset_xy(14.0, 8.0);
        let motor = inner.take_left(104.0);
        self.param_toggle(ui, params::MOTOR, motor.centered(104.0, 30.0), t.accent);
        inner.take_left(6.0);
        let knobs: [(usize, Color, bool); 8] = [
            (params::SPEED, t.accent, true),
            (params::DEPTH, t.accent, true),
            (params::CUT, t.accent2, false),
            (params::WEIGHT, t.accent, false),
            (params::PITCH, t.accent, true),
            (params::POSITION, t.accent, true),
            (params::HAND, t.accent, true),
            (params::VOLUME, t.text_dim, false),
        ];
        for (i, (index, color, bipolar)) in knobs.into_iter().enumerate() {
            self.param_knob(ui, index, inner.column(i, knobs.len(), 4.0), color, bipolar);
        }
    }
}

impl App for Editor {
    fn poll(&mut self) -> bool {
        let telemetry = self.core.telemetry.load();
        let moved = telemetry != self.telemetry;
        // Host automation moves the knobs without anything else changing.
        moved || self.revision != Some(self.core.revision()) || self.param_state() != self.drawn_params
    }

    fn frame(&mut self, ui: &mut Ui) {
        self.refresh();
        self.telemetry = self.core.telemetry.load();
        self.drawn_params = self.param_state();

        if let Some(path) = ui.input.dropped.iter().find(|p| is_audio_file(p)) {
            self.core.load_sample(path);
            self.browser = None;
        }

        let mut area = ui.bounds.inset(12.0);
        let header = area.take_top(36.0);
        area.take_top(8.0);
        let sample = area.take_top(178.0);
        area.take_top(10.0);
        let controls = area.take_bottom(104.0);
        area.take_bottom(10.0);

        self.hint = "";
        self.header(ui, header);
        self.sample_area(ui, sample);
        if let Some(browser) = &mut self.browser {
            match browser.frame(ui, area) {
                BrowserAction::None => {}
                BrowserAction::Close => {
                    self.last_dir = Some(browser.dir().to_owned());
                    self.browser = None;
                }
                BrowserAction::Highlight(_) => {}
                BrowserAction::Pick(paths) => {
                    self.last_dir = Some(browser.dir().to_owned());
                    if let Some(path) = paths.first() {
                        self.core.load_sample(path);
                    }
                    self.browser = None;
                }
            }
        } else if self.settings_open {
            let action = settings::frame(ui, area, &self.doc.settings, self.doc.cues.len(), self.doc.moves.len());
            if let Some(next) = action.changed {
                self.doc.settings = next.clone();
                self.core.edit(move |d| d.settings = next);
            }
            if action.close {
                self.settings_open = false;
            }
        } else {
            let list = area.take_left(214.0);
            area.take_left(10.0);
            self.move_list(ui, list);
            self.move_editor(ui, area);
        }
        self.controls(ui, controls);
        if ui.hovers(controls) {
            self.hint = "drag a knob up/down   Shift: fine   wheel: nudge   double-click: reset   every knob can be automated or MIDI-learned in the host";
        }
        if self.hint.is_empty() {
            self.hint = "hold a play arrow to audition a move   play the cue and move keys from your keyboard (see Settings)";
        }
        if self.hint != self.shown_hint {
            // The hint line is drawn before some of the areas that set it; show it next frame.
            self.shown_hint = self.hint;
            ui.request_redraw();
        }

        if ui.input.drag.is_some() {
            let t = ui.theme;
            ui.p.rrect(ui.bounds.inset(6.0), 10.0, t.accent.alpha(0.12));
            ui.p.rrect_stroke(ui.bounds.inset(6.0), 10.0, 2.0, t.accent);
        }
        // Keep the needle and playhead moving while the record does.
        if self.telemetry.active_move.is_some() || self.telemetry.speed.abs() > 1e-4 {
            ui.request_redraw();
        }
    }
}

fn blank_move(number: usize) -> MoveDef {
    let mut mv = scratch_engine::factory_moves().remove(0);
    mv.name = format!("Move {number}");
    mv
}

/// Note name with middle C (60) as C4.
pub(super) fn note_name(key: u8) -> String {
    const NAMES: [&str; 12] = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];
    format!("{}{}", NAMES[usize::from(key % 12)], i32::from(key / 12) - 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn note_names() {
        assert_eq!(note_name(60), "C4");
        assert_eq!(note_name(36), "C2");
        assert_eq!(note_name(61), "C#4");
        assert_eq!(note_name(0), "C-1");
    }
}
