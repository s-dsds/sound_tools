//! The editor window.
//!
//! Top to bottom: the header (what is acting, the tempo), the tape, the 24 pads, then the
//! selected pad's editor next to the global controls. The line at the bottom explains whatever
//! is under the pointer.

mod pad_editor;
mod pads;
mod settings;
mod tape;

use crate::core::{Command, Core, SongPosition, Tape};
use crate::doc::Document;
use crate::params::{self, DEFS};
use glitch_engine::{Kind, Telemetry, PADS};
use plugin_kit::Edit;
use std::collections::VecDeque;
use std::sync::Arc;
use ui_kit::{Align, App, Color, KnobStyle, Pos, Rect, Slide, Text, Ui};

pub use pads::kind_color;

pub const WIDTH: f32 = 980.0;
pub const HEIGHT: f32 = 640.0;

const MARGIN: f32 = 12.0;
const GAP: f32 = 8.0;
const HEADER_H: f32 = 34.0;
const TAPE_H: f32 = 140.0;
const PADS_H: f32 = 2.0 * pads::PAD_H + pads::PAD_GAP;
const HINT_H: f32 = 16.0;
const GLOBALS_W: f32 = 316.0;
const KNOB_H: f32 = 84.0;
const ROW_H: f32 = 28.0;
/// Text on a lit surface.
const INK: Color = Color::hex(0x14161b);

/// The window's regions.
struct Areas {
    header: Rect,
    tape: Rect,
    pads: Rect,
    /// The selected pad's editor, bottom left.
    editor: Rect,
    /// The global controls, bottom right.
    globals: Rect,
    hint: Rect,
}

fn areas(bounds: Rect) -> Areas {
    let mut area = bounds.inset(MARGIN);
    let header = area.take_top(HEADER_H);
    area.take_top(GAP);
    let tape = area.take_top(TAPE_H);
    area.take_top(GAP);
    let pads = area.take_top(PADS_H);
    area.take_top(GAP);
    let hint = area.take_bottom(HINT_H);
    area.take_bottom(6.0);
    let globals = area.take_right(GLOBALS_W);
    area.take_right(GAP);
    Areas { header, tape, pads, editor: area, globals, hint }
}

#[derive(Clone, Copy, PartialEq)]
enum Widget {
    Knob,
    Choice,
}

/// A global control and where it goes.
struct Placed {
    index: usize,
    widget: Widget,
    rect: Rect,
    color: Color,
}

/// The global controls: three rows, each with its caption on the left.
struct Globals {
    rows: [(&'static str, Rect); 3],
    controls: Vec<Placed>,
    /// The output meter, under the OUTPUT caption.
    meter: Rect,
}

const GROUP_CAPTION_W: f32 = 78.0;
const GLOBAL_CELL_W: f32 = 72.0;

fn globals(area: Rect, theme: &ui_kit::Theme) -> Globals {
    let inner = area.inset(10.0);
    let gap = (inner.h - 3.0 * KNOB_H) / 2.0;
    let groups: [(&str, [usize; 3], Color); 3] = [
        ("OUTPUT", [params::MIX, params::AMOUNT, params::LEVEL], theme.text_dim),
        ("CHAOS", [params::CHAOS, params::SEED, params::CHAOS_RATE], theme.accent2),
        ("TAPE FEEL", [params::GLIDE, params::WEIGHT, params::SMOOTH], kind_color(Kind::Tape)),
    ];
    let mut controls = Vec::with_capacity(9);
    let mut rows = [("", Rect::default()); 3];
    for (r, (caption, indices, color)) in groups.into_iter().enumerate() {
        let mut row = Rect::new(inner.x, inner.y + r as f32 * (KNOB_H + gap), inner.w, KNOB_H);
        rows[r] = (caption, row.take_left(GROUP_CAPTION_W));
        for (c, index) in indices.into_iter().enumerate() {
            let rect = Rect::new(row.x + c as f32 * GLOBAL_CELL_W, row.y, GLOBAL_CELL_W, KNOB_H);
            let widget = if matches!(DEFS[index].unit, plugin_kit::Unit::Choice { .. }) { Widget::Choice } else { Widget::Knob };
            controls.push(Placed { index, widget, rect, color });
        }
    }
    let caption = rows[0].1;
    let meter = Rect::new(caption.x, caption.y + 24.0, caption.w - 14.0, 30.0);
    Globals { rows, controls, meter }
}

/// Where the knob for parameter `index` sits in a window of the default size, if it has one.
/// For tests that drive the window with a pointer.
pub fn knob_rect(index: usize) -> Option<Rect> {
    let bounds = Rect::new(0.0, 0.0, WIDTH, HEIGHT);
    let layout = globals(areas(bounds).globals, &ui_kit::Theme::default());
    layout.controls.into_iter().find(|p| p.index == index && p.widget == Widget::Knob).map(|p| p.rect)
}

/// One plain sentence about each parameter, for the hint line.
fn param_hint(index: usize) -> &'static str {
    match index {
        params::MIX => "How much the tricks replace the input while a pad acts. At 100 % only the tricks are heard.",
        params::AMOUNT => "How strongly the processing pads (Pitch to Delay) apply. Tape pads are not affected.",
        params::LEVEL => "Volume of what the pads make.",
        params::CHAOS => "How often Chaos fires a pad by itself, on the beat grid. The same seed glitches the same way every playback.",
        params::CHAOS_RATE => "The grid Chaos plays on: each step it may fire a pad for one to four steps.",
        params::SEED => "Which sequence Chaos plays. Same seed, same glitches at the same places in the song.",
        params::PLAY => "Holds a pad without a key, for hosts that cannot send notes to an effect.",
        params::GLIDE => "How long the repeats take to slide to a new length when one Tape pad takes over from another.",
        params::WEIGHT => "Inertia of the tape: higher makes speed changes, reverse and tape stops slower.",
        params::SMOOTH => "Crossfade at each repeat boundary of the Tape pads. 0 % cuts hard; higher is softer.",
        params::SYNC => "On: the tricks follow the host's tempo and song position. Off: they follow the tempo set here.",
        params::BPM => "Tempo for the tricks while Tempo Sync is off, or when the host does not report one.",
        _ => "",
    }
}

const IDLE_HINT: &str = "Hold a pad, or its key, to glitch what plays; hold several and they stack. Chaos plays pads by itself.";

/// The pads acting, by name, for the header: "Roll 1/16 + Crush", "Chaos: Stretch". Also
/// whether anything acts.
fn status(doc: &Document, t: &Telemetry) -> (String, bool) {
    let names = |bits: u32| (0..PADS).filter(|i| bits & 1 << i != 0).map(|i| doc.label(i)).collect::<Vec<_>>().join(" + ");
    let held = t.active & !t.chaos;
    let fired = t.chaos & t.active;
    let text = match (held != 0, fired != 0) {
        (false, false) => return ("Idle".to_owned(), false),
        (true, false) => names(held),
        (false, true) => format!("Chaos: {}", names(fired)),
        (true, true) => format!("{} \u{b7} Chaos: {}", names(held), names(fired)),
    };
    (text, true)
}

/// A shorter [`status`], for when the names do not fit: "3 pads", "2 pads + Chaos".
fn short_status(t: &Telemetry) -> String {
    let count = |bits: u32| match bits.count_ones() {
        1 => "1 pad".to_owned(),
        n => format!("{n} pads"),
    };
    let held = t.active & !t.chaos;
    let fired = t.chaos & t.active;
    match (held != 0, fired != 0) {
        (true, true) => format!("{} \u{b7} Chaos: {}", count(held), count(fired)),
        (true, false) => count(held),
        _ => format!("Chaos: {}", count(fired)),
    }
}

/// Recent Chaos firings remembered for the tape.
const MAX_FIRINGS: usize = 64;

/// Everything that changes the picture without the document changing.
type Watched = [u64; DEFS.len() + 5];

pub struct Editor {
    core: Arc<Core>,
    /// Copy of the document, refreshed whenever the core's revision changes.
    doc: Document,
    revision: Option<u64>,
    tape: Option<Tape>,
    telemetry: Telemetry,
    song: Option<SongPosition>,
    drawn: Watched,
    settings_open: bool,
    /// The pad shown in the pad editor.
    selected: usize,
    /// Pad held down with the mouse.
    held: Option<usize>,
    /// The knob being dragged and where it would be without rounding, so stepped values move
    /// with small drags too.
    drag: Option<(u64, f64)>,
    /// Where on the tape Chaos fired which pad, oldest first.
    firings: VecDeque<(u64, usize)>,
    /// The pads Chaos was playing when last looked at.
    chaos_seen: u32,
    /// "Restore the factory pads" was clicked once and waits for the second click.
    restore_armed: bool,
    /// Help for whatever is under the pointer, collected while the frame is built.
    hint: String,
}

impl Editor {
    pub fn new(core: Arc<Core>) -> Self {
        Self {
            core,
            doc: Document::default(),
            revision: None,
            tape: None,
            telemetry: Telemetry::default(),
            song: None,
            drawn: [0; DEFS.len() + 5],
            settings_open: false,
            selected: 0,
            held: None,
            drag: None,
            firings: VecDeque::with_capacity(MAX_FIRINGS),
            chaos_seen: 0,
            restore_armed: false,
            hint: String::new(),
        }
    }

    /// Opens the settings panel.
    pub fn show_settings(&mut self) {
        self.settings_open = true;
    }

    /// Shows pad `index` in the pad editor.
    pub fn select(&mut self, index: usize) {
        self.selected = index.min(PADS - 1);
    }

    /// Notes which pads Chaos started since last time, and where on the tape.
    pub fn observe(&mut self, t: &Telemetry) {
        let started = t.chaos & !self.chaos_seen;
        self.chaos_seen = t.chaos;
        if started == 0 {
            return;
        }
        let at = self.step_start(t.tape.head);
        for pad in (0..PADS).filter(|p| started & 1 << p != 0) {
            if self.firings.len() == MAX_FIRINGS {
                self.firings.pop_front();
            }
            self.firings.push_back((at, pad));
        }
    }

    /// The tape position where the Chaos step that `head` is on began, when the song position
    /// says; otherwise `head`.
    fn step_start(&self, head: u64) -> u64 {
        let tape = self.tape.clone().or_else(|| self.core.tape());
        let (Some(song), Some(tape)) = (self.core.song_position(), tape) else { return head };
        let frames_per_beat = 60.0 / self.core.live_bpm() * tape.sample_rate;
        let rate = self.core.params.get(params::CHAOS_RATE).max(0.0) as usize;
        let step = glitch_engine::DIVISIONS[rate.min(glitch_engine::DIVISIONS.len() - 1)].1;
        let beat = song.beat + (head as f64 - song.head as f64) / frames_per_beat;
        let start = song.head as f64 + ((beat / step + 1e-6).floor() * step - song.beat) * frames_per_beat;
        if start.is_finite() {
            start.clamp(0.0, head as f64).round() as u64
        } else {
            head
        }
    }

    fn watched(&self) -> Watched {
        let mut state = [0; DEFS.len() + 5];
        for (i, slot) in state.iter_mut().enumerate().take(DEFS.len()) {
            *slot = self.core.params.get(i).to_bits();
        }
        let song = self.core.song_position();
        state[DEFS.len()] = self.core.live_bpm().to_bits();
        state[DEFS.len() + 1] = u64::from(self.core.tempo_from_host());
        state[DEFS.len() + 2] = song.map_or(u64::MAX, |s| s.beat.to_bits());
        state[DEFS.len() + 3] = song.map_or(u64::MAX, |s| s.head);
        // The tape scrolls while audio runs.
        state[DEFS.len() + 4] = self.tape.as_ref().map_or(0, |t| t.scope.head());
        state
    }

    /// Pulls the latest document and tape from the core if anything changed.
    fn refresh(&mut self) {
        let revision = self.core.revision();
        if self.revision == Some(revision) {
            return;
        }
        self.revision = Some(revision);
        self.doc = self.core.document();
        self.tape = self.core.tape();
    }

    fn hover(&mut self, ui: &Ui, rect: Rect, hint: &str) {
        if ui.input.mouse_in && rect.contains(ui.input.mouse) {
            hint.clone_into(&mut self.hint);
        }
    }

    /// A knob over a value at control position `value` (0..=1) that moves in `steps` steps
    /// (0: smoothly). Returns what the user did; positions in it are not rounded to the steps.
    fn knob(&mut self, ui: &mut Ui, id: u64, rect: Rect, value: f64, default: f64, steps: u32, style: KnobStyle) -> Slide {
        let dragging = self.drag.filter(|(d, _)| *d == id).map(|(_, v)| v);
        let mut slide = ui.knob(id, rect, dragging.unwrap_or(value), default, style);
        if slide.began && slide.ended {
            // The wheel: one notch is at least one step.
            if let (Some(v), true) = (slide.value, steps > 0) {
                let step = 1.0 / f64::from(steps);
                let notch = if v > value { step } else { -step };
                slide.value = Some((value + notch).clamp(0.0, 1.0));
            }
        } else if slide.began {
            self.drag = Some((id, slide.value.unwrap_or(value)));
        } else if let (Some(v), Some(_)) = (slide.value, dragging) {
            self.drag = Some((id, v));
        }
        if slide.ended && dragging.is_some() {
            self.drag = None;
        }
        slide
    }

    fn param_knob(&mut self, ui: &mut Ui, index: usize, rect: Rect, color: Color) {
        let def = self.core.params.def(index);
        let value = self.core.params.get(index);
        let text = def.text(value);
        let style = KnobStyle { label: def.name, value_text: &text, bipolar: false, color };
        let steps = if def.is_stepped() { (def.max - def.min) as u32 } else { 0 };
        let id = Ui::id_n(Ui::id("param"), index);
        let slide = self.knob(ui, id, rect, def.to_normalized(value), def.to_normalized(def.default), steps, style);
        if slide.began {
            self.core.param_edit(index, Edit::Begin);
        }
        if let Some(v) = slide.value {
            self.core.param_edit(index, Edit::Value(def.from_normalized(v)));
        }
        if slide.ended {
            self.core.param_edit(index, Edit::End);
        }
    }

    fn param_toggle(&self, ui: &mut Ui, index: usize, rect: Rect, color: Color) {
        let on = self.core.params.get(index) >= 0.5;
        if ui.toggle(Ui::id_n(Ui::id("param"), index), rect, self.core.params.def(index).name, on, color) {
            self.core.param_set(index, if on { 0.0 } else { 1.0 });
        }
    }

    /// A drop-down list of the parameter's named values.
    fn param_dropdown(&self, ui: &mut Ui, index: usize, rect: Rect) {
        let def = self.core.params.def(index);
        let plugin_kit::Unit::Choice { labels } = def.unit else { return };
        let current = self.core.params.get(index).max(0.0) as usize;
        if let Some(choice) = ui.dropdown(Ui::id_n(Ui::id("param"), index), rect, labels, current) {
            self.core.param_set(index, choice as f64);
        }
    }

    fn header(&mut self, ui: &mut Ui, mut rect: Rect) {
        let t = ui.theme;
        // Title: a bar knocked out of line.
        let mut title = rect.take_left(118.0);
        let logo = title.take_left(22.0);
        let mid = logo.y + logo.h * 0.5;
        let bars = [(0.0, -6.0, 14.0, t.accent), (3.0, -1.0, 16.0, t.accent2), (-1.0, 4.0, 12.0, t.accent.alpha(0.6))];
        for (dx, dy, w, color) in bars {
            ui.p.rrect(Rect::new(logo.x + 2.0 + dx, mid + dy - 1.5, w, 3.0), 1.5, color);
        }
        title.take_left(6.0);
        ui.p.text_in(title, "GLITCH", Text::new(t.font_large, t.text).bold());

        // Right side: settings, tempo sync, tempo.
        let settings = rect.take_right(84.0).centered(84.0, 28.0);
        if ui.button_ex(Ui::id("settings"), settings, "Settings", self.settings_open, t.accent) {
            self.settings_open = !self.settings_open;
        }
        self.hover(ui, settings, "Where the pad keys sit on the keyboard, the pad the host can hold, and the factory pads.");
        rect.take_right(14.0);
        let sync = rect.take_right(118.0).centered(118.0, ROW_H);
        self.param_toggle(ui, params::SYNC, sync, t.accent2);
        self.hover(ui, sync, param_hint(params::SYNC));
        rect.take_right(10.0);
        let mut tempo = rect.take_right(230.0);
        let value = tempo.take_right(74.0);
        if self.core.tempo_from_host() {
            ui.p.text_in(tempo, "from the host", Text::new(t.font_small, t.text_faint).align(Align::Right));
            ui.p.text_in(value, &format!("{:.1} bpm", self.core.live_bpm()), Text::new(t.font, t.text).align(Align::Right));
            self.hover(ui, Rect::new(tempo.x, tempo.y, tempo.w + value.w, tempo.h), param_hint(params::SYNC));
        } else {
            // Without a tempo from the host (synced or not), the manual one is in use.
            let def = self.core.params.def(params::BPM);
            ui.p.text_in(tempo.take_left(50.0), "Manual", Text::new(t.font_small, t.text_faint).align(Align::Right));
            let slider = tempo.inset_xy(8.0, 0.0);
            let slide = ui.slider(Ui::id("bpm"), slider, self.core.params.normalized(params::BPM), def.to_normalized(def.default), t.accent2);
            if slide.began {
                self.core.param_edit(params::BPM, Edit::Begin);
            }
            if let Some(v) = slide.value {
                self.core.param_edit(params::BPM, Edit::Value(def.from_normalized(v)));
            }
            if slide.ended {
                self.core.param_edit(params::BPM, Edit::End);
            }
            self.hover(ui, slider, param_hint(params::BPM));
            ui.p.text_in(value, &def.text(self.core.params.get(params::BPM)), Text::new(t.font, t.text).align(Align::Right));
        }
        rect.take_right(16.0);

        // Middle: what acts right now.
        let (text, active) = status(&self.doc, &self.telemetry);
        let style = Text::new(t.font, if active { INK } else { t.text_dim }).bold();
        let room = rect.w - 34.0;
        let text = if ui.p.text_width(&text, style) <= room { text } else { short_status(&self.telemetry) };
        let pill_w = (ui.p.text_width(&text, style) + 34.0).clamp(90.0, rect.w.max(90.0));
        let pill = Rect::new(rect.x, rect.y + (rect.h - 26.0) * 0.5, pill_w, 26.0);
        let chaos_only = active && self.telemetry.active & !self.telemetry.chaos == 0;
        let fill = if !active {
            t.control
        } else if chaos_only {
            t.accent2
        } else {
            t.accent
        };
        ui.p.rrect(pill, 13.0, fill);
        ui.p.circle(Pos::new(pill.x + 13.0, pill.y + 13.0), 4.0, if active { INK } else { t.text_faint });
        ui.p.text_in(Rect::new(pill.x + 24.0, pill.y, pill.w - 28.0, pill.h), &text, style);
        self.hover(ui, pill, "What is acting right now: the pads held, and the pads Chaos fired.");
    }

    fn globals(&mut self, ui: &mut Ui, area: Rect) {
        let t = ui.theme;
        let layout = globals(area, t);
        ui.panel(area);
        for (r, (caption, rect)) in layout.rows.iter().enumerate() {
            if r > 0 {
                ui.p.rect(Rect::new(area.x + 10.0, rect.y - 5.0, area.w - 20.0, 1.0), t.border.alpha(0.5));
            }
            ui.caption(Rect::new(rect.x, rect.y + 2.0, rect.w, 14.0), caption);
        }
        let chaos_note = Rect::new(layout.rows[1].1.x, layout.rows[1].1.y + 20.0, layout.rows[1].1.w - 6.0, 14.0);
        let chaos_pads = self.doc.pads.iter().filter(|p| p.pad.chaos).count();
        let note = format!("{chaos_pads} pads open");
        ui.p.text_in(chaos_note, &note, Text::new(t.font_small, t.text_faint));
        self.hover(ui, chaos_note, "How many pads Chaos may fire. Turn it off for a pad in the pad's editor.");
        let tape_note = Rect::new(layout.rows[2].1.x, layout.rows[2].1.y + 20.0, layout.rows[2].1.w - 6.0, 14.0);
        ui.p.text_in(tape_note, "for Tape pads", Text::new(t.font_small, t.text_faint));
        for placed in &layout.controls {
            match placed.widget {
                Widget::Knob => self.param_knob(ui, placed.index, placed.rect, placed.color),
                Widget::Choice => {
                    let mut cell = placed.rect;
                    let label = cell.take_top(14.0);
                    ui.p.text_in(label, DEFS[placed.index].name, Text::new(t.font_small, t.text_dim).align(Align::Center));
                    let list = Rect::new(cell.x + 2.0, cell.y + (cell.h - 14.0 - 26.0) * 0.5, cell.w - 4.0, 26.0);
                    self.param_dropdown(ui, placed.index, list);
                }
            }
            self.hover(ui, placed.rect, param_hint(placed.index));
        }
        self.meter(ui, layout.meter);
    }

    /// The output's peak level right now.
    fn meter(&mut self, ui: &mut Ui, rect: Rect) {
        let t = ui.theme;
        let mut area = rect;
        let caption = area.take_top(14.0);
        let peak = self.telemetry.peak;
        let db = if peak > 1e-6 { 20.0 * peak.log10() } else { f32::NEG_INFINITY };
        let text = if db.is_finite() { format!("{db:.0} dB") } else { "\u{2212}\u{221e}".to_owned() };
        ui.p.text_in(caption, &text, Text::new(t.font_small, t.text_faint));
        area.take_top(4.0);
        let bar = Rect::new(area.x, area.y, area.w, 6.0);
        ui.p.rrect(bar, 3.0, t.well);
        let fill = ((db + 60.0) / 60.0).clamp(0.0, 1.0);
        if fill > 0.0 {
            let color = if db > -0.5 { t.danger } else { t.text_dim };
            ui.p.rrect(Rect::new(bar.x, bar.y, (bar.w * fill).max(3.0), bar.h), 3.0, color);
        }
        self.hover(ui, rect, "Peak level of the output right now.");
    }

    fn hint_line(&self, ui: &mut Ui, rect: Rect) {
        let t = ui.theme;
        let text = if self.hint.is_empty() { IDLE_HINT } else { &self.hint };
        ui.p.text_in(rect, text, Text::new(t.font_small, t.text_faint));
    }
}

impl Drop for Editor {
    fn drop(&mut self) {
        // The window is closing with a pad held: its release will never come.
        if self.held.is_some() {
            self.core.send(Command::AllOff);
        }
    }
}

impl App for Editor {
    fn poll(&mut self) -> bool {
        let t = self.core.telemetry.load();
        self.observe(&t);
        t != self.telemetry || self.revision != Some(self.core.revision()) || self.watched() != self.drawn
    }

    fn frame(&mut self, ui: &mut Ui) {
        self.refresh();
        self.telemetry = self.core.telemetry.load();
        self.song = self.core.song_position();
        self.drawn = self.watched();
        self.hint.clear();

        let a = areas(ui.bounds);
        self.header(ui, a.header);
        self.tape(ui, a.tape);
        if self.settings_open {
            let rect = Rect::new(a.pads.x, a.pads.y, a.pads.w, a.globals.bottom() - a.pads.y);
            self.settings(ui, rect);
        } else {
            // The pad editor first: a click on another pad must find the name field still
            // showing the pad it was typed into.
            self.pad_editor(ui, a.editor);
            self.pads(ui, a.pads);
            self.globals(ui, a.globals);
        }
        self.release_pad(ui);
        self.hint_line(ui, a.hint);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_parameter_has_a_short_hint_and_a_place() {
        let bounds = Rect::new(0.0, 0.0, WIDTH, HEIGHT);
        let a = areas(bounds);
        let layout = globals(a.globals, &ui_kit::Theme::default());
        for (i, def) in DEFS.iter().enumerate() {
            let hint = param_hint(i);
            assert!(!hint.is_empty() && hint.chars().count() <= 120, "{}: {} characters", def.name, hint.chars().count());
            let placed = layout.controls.iter().filter(|p| p.index == i).count();
            let elsewhere = [params::SYNC, params::BPM, params::PLAY].contains(&i);
            assert_eq!(placed, usize::from(!elsewhere), "{}", def.name);
        }
        assert!(IDLE_HINT.chars().count() <= 120);
        // Everything fits in the panel and no two controls overlap.
        let inner = a.globals.inset(10.0);
        let inside = |r: &Rect| r.x >= inner.x && r.right() <= inner.right() + 0.01 && r.y >= inner.y && r.bottom() <= inner.bottom() + 0.01;
        for (n, p) in layout.controls.iter().enumerate() {
            assert!(inside(&p.rect), "{} at {:?}", DEFS[p.index].name, p.rect);
            for q in &layout.controls[n + 1..] {
                let overlap = p.rect.intersect(&q.rect);
                assert!(overlap.w * overlap.h == 0.0, "{} and {}", DEFS[p.index].name, DEFS[q.index].name);
            }
        }
        assert!(inside(&layout.meter));
        assert!(knob_rect(params::AMOUNT).is_some() && knob_rect(params::CHAOS_RATE).is_none());
        // The regions stack without overlapping and fill the window.
        assert!(a.header.bottom() < a.tape.y && a.tape.bottom() < a.pads.y && a.pads.bottom() < a.editor.y);
        assert!(a.editor.right() < a.globals.x && a.editor.bottom() < a.hint.y);
        assert!(a.editor.w > 600.0 && a.editor.h >= 250.0, "{:?}", a.editor);
    }

    #[test]
    fn status_names_what_acts() {
        let doc = Document::default();
        assert_eq!(status(&doc, &Telemetry::default()), ("Idle".to_owned(), false));
        let t = Telemetry { active: 1 << 1 | 1 << 14, ..Telemetry::default() };
        assert_eq!(status(&doc, &t), ("Roll 1/16 + Crush".to_owned(), true));
        let t = Telemetry { active: 1 << 10, chaos: 1 << 10, ..Telemetry::default() };
        assert_eq!(status(&doc, &t).0, "Chaos: Stretch");
        let t = Telemetry { active: 1 << 1 | 1 << 10, chaos: 1 << 10, ..Telemetry::default() };
        assert_eq!(status(&doc, &t).0, "Roll 1/16 \u{b7} Chaos: Stretch");
        assert_eq!(short_status(&t), "1 pad \u{b7} Chaos: 1 pad");
        assert_eq!(short_status(&Telemetry { active: 0b11 | 1 << 10, ..t }), "2 pads \u{b7} Chaos: 1 pad");
        assert_eq!(short_status(&Telemetry { active: 0b11, chaos: 0, ..t }), "2 pads");
    }

    #[test]
    fn chaos_firings_are_remembered_once_each() {
        let mut editor = Editor::new(Core::new());
        let mut t = Telemetry { chaos: 0b100, ..Telemetry::default() };
        t.tape.head = 1000;
        editor.observe(&t);
        t.tape.head = 2000;
        editor.observe(&t);
        t.chaos = 0b110;
        t.tape.head = 3000;
        editor.observe(&t);
        assert_eq!(editor.firings, [(1000, 2), (3000, 1)]);
        for n in 0..200 {
            editor.observe(&Telemetry { chaos: (n % 2) << 3, ..Telemetry::default() });
        }
        assert_eq!(editor.firings.len(), MAX_FIRINGS);
    }
}
