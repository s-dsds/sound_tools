//! The editor window.
//!
//! Top to bottom: the header (what is repeating, the tempo), the tape with the slice being
//! repeated, the key pads, and the live controls. The line at the bottom explains whatever is
//! under the pointer.

mod keys;
mod settings;
mod tape;

use crate::core::{Command, Core, SongPosition, Tape};
use crate::doc::Document;
use crate::params::{self, DEFS};
use plugin_kit::Edit;
use repeater_engine::{Source, Telemetry, DIVISIONS, MODIFIERS};
use std::sync::Arc;
use ui_kit::{Align, App, Color, KnobStyle, Pos, Rect, Slide, Text, Ui};

pub const WIDTH: f32 = 940.0;
pub const HEIGHT: f32 = 600.0;

const MARGIN: f32 = 12.0;
const GAP: f32 = 8.0;
const HEADER_H: f32 = 34.0;
const TAPE_H: f32 = 190.0;
const KEYS_H: f32 = 95.0;
const HINT_H: f32 = 16.0;
const KNOB_W: f32 = 56.0;
const KNOB_H: f32 = 84.0;
const ROW_H: f32 = 28.0;
/// Width of the labels in front of the drop-down lists.
const CHOICE_LABEL_W: f32 = 56.0;

/// The window's regions, top to bottom.
struct Areas {
    header: Rect,
    tape: Rect,
    keys: Rect,
    controls: Rect,
    hint: Rect,
}

fn areas(bounds: Rect) -> Areas {
    let mut area = bounds.inset(MARGIN);
    let header = area.take_top(HEADER_H);
    area.take_top(GAP);
    let tape = area.take_top(TAPE_H);
    area.take_top(GAP);
    let keys = area.take_top(KEYS_H);
    area.take_top(GAP);
    let hint = area.take_bottom(HINT_H);
    area.take_bottom(6.0);
    Areas { header, tape, keys, controls: area, hint }
}

#[derive(Clone, Copy, PartialEq)]
enum Widget {
    Knob { bipolar: bool },
    Toggle,
    Choice,
}

/// A parameter control and where it goes.
struct Placed {
    index: usize,
    widget: Widget,
    rect: Rect,
    color: Color,
}

/// The four panels of live controls.
struct Panels {
    panels: [(&'static str, Rect); 4],
    controls: Vec<Placed>,
    /// Picture of the next repeats, in SHAPE.
    preview: Rect,
    /// Tape speed right now, in TAPE.
    speed: Rect,
    /// Loudness of the repeats, in OUT.
    meter: Rect,
}

/// Height of the readouts at the bottom of TAPE and OUT.
const READOUT_H: f32 = 30.0;

fn panels(area: Rect, theme: &ui_kit::Theme) -> Panels {
    let (accent, accent2, dim) = (theme.accent, theme.accent2, theme.text_dim);
    let mut area = area;
    let widths = [244.0, 196.0, 316.0];
    let mut next = |w: f32| {
        let panel = area.take_left(w);
        area.take_left(GAP);
        panel
    };
    let (repeat, tape) = (next(widths[0]), next(widths[1]));
    let shape = next(widths[2]);
    let out = area;
    // Inside a panel: a caption, then the controls.
    let content = |panel: Rect| {
        let mut inner = panel.inset(10.0);
        inner.take_top(22.0);
        inner
    };
    let knob_row = |row: Rect, knobs: &[(usize, bool)], color: Color, controls: &mut Vec<Placed>| {
        for (i, &(index, bipolar)) in knobs.iter().enumerate() {
            let rect = Rect::new(row.x + i as f32 * (KNOB_W + 4.0), row.y, KNOB_W, KNOB_H);
            controls.push(Placed { index, widget: Widget::Knob { bipolar }, rect, color });
        }
    };
    let mut controls = Vec::with_capacity(DEFS.len());

    // REPEAT: Hold on top, the drop-down lists below, Glide at the top right.
    let mut c = content(repeat);
    let glide = c.take_right(KNOB_W);
    controls.push(Placed { index: params::HOLD, widget: Widget::Toggle, rect: Rect::new(c.x, c.y, 100.0, ROW_H), color: accent });
    knob_row(glide, &[(params::GLIDE, false)], accent, &mut controls);
    c.take_top(ROW_H + 8.0);
    for index in [params::RATE, params::REFRESH_EVERY, params::SHUFFLE, params::SNAP] {
        let row = c.take_top(ROW_H);
        c.take_top(6.0);
        controls.push(Placed { index, widget: Widget::Choice, rect: Rect::new(row.x, row.y, CHOICE_LABEL_W + 92.0, ROW_H), color: accent });
    }

    // TAPE: three knobs, Reverse below them, the speed at the bottom.
    let mut c = content(tape);
    knob_row(c, &[(params::SPEED, true), (params::WEIGHT, false), (params::SCAN, true)], accent2, &mut controls);
    controls.push(Placed {
        index: params::REVERSE,
        widget: Widget::Toggle,
        rect: Rect::new(c.x, c.y + KNOB_H + 6.0, 110.0, ROW_H),
        color: accent2,
    });
    let speed = c.take_bottom(READOUT_H);

    // SHAPE: five knobs, the picture of the next repeats below.
    let c = content(shape);
    let shape_knobs = [(params::GATE, false), (params::SMOOTH, false), (params::DECAY, false), (params::CLIMB, true), (params::RAMP, true)];
    knob_row(c, &shape_knobs, accent, &mut controls);
    let preview = Rect::new(c.x, c.y + KNOB_H + 8.0, c.w, c.h - KNOB_H - 8.0);

    // OUT: two knobs, the meter at the bottom.
    let mut c = content(out);
    knob_row(c, &[(params::MIX, false), (params::LEVEL, false)], dim, &mut controls);
    let meter = c.take_bottom(READOUT_H);

    Panels { panels: [("REPEAT", repeat), ("TAPE", tape), ("SHAPE", shape), ("OUT", out)], controls, preview, speed, meter }
}

/// Where the knob for parameter `index` sits in a window of the default size, if it has one.
/// For tests that drive the window with a pointer.
pub fn knob_rect(index: usize) -> Option<Rect> {
    let bounds = Rect::new(0.0, 0.0, WIDTH, HEIGHT);
    let panels = panels(areas(bounds).controls, &ui_kit::Theme::default());
    panels.controls.into_iter().find(|p| p.index == index && matches!(p.widget, Widget::Knob { .. })).map(|p| p.rect)
}

/// One plain sentence about each parameter, for the hint line.
fn param_hint(index: usize) -> &'static str {
    match index {
        params::HOLD => "Repeats without any key held, at the Rate length. For hosts that cannot send notes to an effect.",
        params::RATE => "Repeat length for Hold, and for modifier keys played alone. Each rate key has its own length.",
        params::REFRESH_EVERY => "Grabs fresh audio every N repeats, so the repeats follow the music. Never: the same slice loops.",
        params::SHUFFLE => "Each refresh grabs audio from up to this many repeats back, at random but the same every time.",
        params::SNAP => "While the host plays, key presses land on this grid: a late press starts as if played on time.",
        params::GLIDE => "How long the repeats take to slide to a new length when keys overlap, or Rate or tempo change.",
        params::SPEED => "Tape speed of the repeats: 50 % is an octave down and twice as long, 200 % an octave up.",
        params::REVERSE => "Plays the repeats backwards: the audio that just went by, reversed.",
        params::WEIGHT => "Inertia of the tape: higher makes speed changes, reverse and brake slower, like a heavy platter.",
        params::SCAN => "Moves the slice along the tape each repeat. 50 % at normal speed stretches time 2x without changing pitch.",
        params::GATE => "How much of each repeat sounds; the rest is silent. Lower it for choppy stutters.",
        params::SMOOTH => "Crossfade at each repeat boundary and gate edge. 0 % cuts hard; higher is softer.",
        params::DECAY => "Makes each repeat quieter than the one before, so the repeats fade out like an echo.",
        params::CLIMB => "Pitch added to each repeat, in semitones: the repeats rise or fall step by step.",
        params::RAMP => "Positive: each repeat is shorter than the last, like a bouncing ball. Negative: they slow down.",
        params::MIX => "How much the repeats replace the input while repeating. At 100 % only the repeats are heard.",
        params::LEVEL => "Volume of the repeats.",
        params::SYNC => "On: repeat lengths follow the host's tempo. Off: they follow the tempo set here.",
        params::BPM => "Tempo for the repeat lengths while Tempo Sync is off, or when the host does not report one.",
        _ => "",
    }
}

const IDLE_HINT: &str = "Hold a key, or a pad here, to repeat what just played. Overlap keys to glide from one length to the next.";

/// What the header says is going on, and whether anything is repeating.
fn status(t: &Telemetry) -> (String, bool) {
    let what = match (t.active, t.source) {
        (true, Source::Division(d)) => {
            let label = DIVISIONS[d.min(DIVISIONS.len() - 1)].0;
            if t.pass == 0 {
                format!("{label} \u{b7} first pass")
            } else {
                format!("{label} \u{b7} repeat {}", t.pass)
            }
        }
        (true, Source::Tone(key)) => format!("Tone {}", note_name(key)),
        _ => return ("Idle".to_owned(), false),
    };
    (what, true)
}

/// The modifiers held, as "Reverse + Brake".
fn modifier_text(bits: u8) -> String {
    MODIFIERS.iter().enumerate().filter(|(i, _)| bits & (1 << i) != 0).map(|(_, name)| *name).collect::<Vec<_>>().join(" + ")
}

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
    /// Key held down with the mouse on a pad.
    pad: Option<u8>,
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
            pad: None,
            hint: String::new(),
        }
    }

    /// Opens the settings panel.
    pub fn show_settings(&mut self) {
        self.settings_open = true;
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

    /// A label and a drop-down list of the parameter's named values.
    fn param_choice(&self, ui: &mut Ui, index: usize, rect: Rect) {
        let t = ui.theme;
        let def = self.core.params.def(index);
        let plugin_kit::Unit::Choice { labels } = def.unit else { return };
        let mut rect = rect;
        ui.p.text_in(rect.take_left(CHOICE_LABEL_W), def.name, Text::new(t.font_small, t.text_dim));
        let current = self.core.params.get(index).max(0.0) as usize;
        if let Some(choice) = ui.dropdown(Ui::id_n(Ui::id("param"), index), rect, labels, current) {
            self.core.param_set(index, choice as f64);
        }
    }

    fn header(&mut self, ui: &mut Ui, mut rect: Rect) {
        let t = ui.theme;
        // Title: three bars of shrinking repeats.
        let mut title = rect.take_left(132.0);
        let logo = title.take_left(22.0);
        let mid = logo.y + logo.h * 0.5;
        for (i, h) in [14.0f32, 10.0, 6.0].into_iter().enumerate() {
            ui.p.rrect(Rect::new(logo.x + i as f32 * 7.0, mid - h * 0.5, 4.0, h), 2.0, t.accent.alpha(1.0 - i as f32 * 0.3));
        }
        title.take_left(6.0);
        ui.p.text_in(title, "REPEATER", Text::new(t.font_large, t.text).bold());

        // Right side: settings, tempo sync, tempo.
        let settings = rect.take_right(84.0).centered(84.0, 28.0);
        if ui.button_ex(Ui::id("settings"), settings, "Settings", self.settings_open, t.accent) {
            self.settings_open = !self.settings_open;
        }
        self.hover(ui, settings, "Choose where the modifier, rate and tone keys sit on the keyboard.");
        rect.take_right(14.0);
        let sync = rect.take_right(118.0).centered(118.0, ROW_H);
        self.param_toggle(ui, params::SYNC, sync, t.accent2);
        self.hover(ui, sync, param_hint(params::SYNC));
        rect.take_right(10.0);
        let mut tempo = rect.take_right(250.0);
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
            self.apply(params::BPM, slide);
            self.hover(ui, slider, param_hint(params::BPM));
            ui.p.text_in(value, &def.text(self.core.params.get(params::BPM)), Text::new(t.font, t.text).align(Align::Right));
        }
        rect.take_right(16.0);

        // Middle: what is repeating right now.
        let (text, active) = status(&self.telemetry);
        let mods = modifier_text(self.telemetry.modifiers);
        let pill_text = Text::new(t.font, if active { Color::hex(0x14161b) } else { t.text_dim }).bold();
        let pill_w = ui.p.text_width(&text, pill_text) + 34.0;
        let pill = Rect::new(rect.x, rect.y + (rect.h - 26.0) * 0.5, pill_w.max(90.0), 26.0);
        ui.p.rrect(pill, 13.0, if active { t.accent } else { t.control });
        ui.p.circle(Pos::new(pill.x + 13.0, pill.y + 13.0), 4.0, if active { Color::hex(0x14161b) } else { t.text_faint });
        ui.p.text_in(Rect::new(pill.x + 24.0, pill.y, pill.w - 28.0, pill.h), &text, pill_text);
        if !mods.is_empty() {
            let rest = Rect::new(pill.right() + 10.0, rect.y, (rect.right() - pill.right() - 10.0).max(0.0), rect.h);
            let style = Text::new(t.font, t.accent);
            let held = self.telemetry.modifiers.count_ones();
            let mods = if ui.p.text_width(&mods, style) <= rest.w { mods } else { format!("{held} modifiers held") };
            ui.p.text_in(rest, &mods, style);
        }
        self.hover(ui, pill, "What is repeating right now: its length and how many times it has repeated.");
    }

    fn controls(&mut self, ui: &mut Ui, area: Rect) {
        let t = ui.theme;
        let layout = panels(area, t);
        for (caption, rect) in layout.panels {
            ui.panel(rect);
            ui.caption(Rect::new(rect.x + 10.0, rect.y + 8.0, rect.w - 20.0, 16.0), caption);
        }
        for placed in &layout.controls {
            match placed.widget {
                Widget::Knob { bipolar } => self.param_knob(ui, placed.index, placed.rect, placed.color, bipolar),
                Widget::Toggle => self.param_toggle(ui, placed.index, placed.rect, placed.color),
                Widget::Choice => self.param_choice(ui, placed.index, placed.rect),
            }
            self.hover(ui, placed.rect, param_hint(placed.index));
        }
        self.preview(ui, layout.preview);
        self.speed_readout(ui, layout.speed);
        self.meter(ui, layout.meter);
    }

    /// The next few repeats as blocks: width the length, height the loudness, filled part the
    /// gate, slope the smoothing, the tick the pitch.
    fn preview(&mut self, ui: &mut Ui, rect: Rect) {
        let t = ui.theme;
        let c = params::controls(&self.core.params);
        ui.well(rect);
        let mut area = rect.inset_xy(8.0, 6.0);
        let caption = area.take_top(12.0);
        ui.p.text_in(caption, "Next repeats", Text::new(t.font_small, t.text_faint));
        area.take_top(4.0);
        const SHOWN: i32 = 8;
        let lengths: Vec<f32> = (0..SHOWN).map(|n| (-c.ramp * n as f32).exp2()).collect();
        let total: f32 = lengths.iter().sum();
        let gap = 3.0;
        let scale = (area.w - gap * (SHOWN - 1) as f32) / total;
        let mut x = area.x;
        let base = area.bottom();
        for (n, length) in lengths.iter().enumerate() {
            let w = (length * scale).max(1.0);
            let amp = (1.0 - c.decay).powi(n as i32);
            let h = (area.h * amp).max(1.0);
            let sounding = w * c.gate;
            let slope = (sounding * 0.5).min(w * 0.2 * c.smooth);
            let color = if n == 0 { t.text_dim } else { t.accent };
            ui.p.polygon(
                &[
                    Pos::new(x, base),
                    Pos::new(x + slope, base - h),
                    Pos::new(x + sounding - slope, base - h),
                    Pos::new(x + sounding, base),
                ],
                color.alpha(0.55),
            );
            ui.p.rect(Rect::new(x, base - 1.0, w, 1.0), t.border);
            // Pitch: a tick that rises or falls with the climb, half an octave per block height.
            let pitch = (c.climb * n as f32 / 6.0).clamp(-1.0, 1.0);
            let y = (base - h * 0.5 - pitch * area.h * 0.4).clamp(area.y, base - 1.0);
            ui.p.rect(Rect::new(x + 1.0, y - 1.0, (sounding - 2.0).max(1.0), 2.0), t.text.alpha(0.8));
            x += w + gap;
        }
        self.hover(ui, rect, "How the next repeats come out: length (Ramp), loudness (Decay), sounding part (Gate), pitch (Climb).");
    }

    /// Tape speed of the repeats right now, on the Speed knob's scale (a quarter to four times).
    fn speed_readout(&mut self, ui: &mut Ui, rect: Rect) {
        let t = ui.theme;
        let mut area = rect;
        let mut caption = area.take_top(14.0);
        let active = self.telemetry.active;
        let speed = self.telemetry.speed;
        ui.p.text_in(caption.take_left(80.0), "Tape speed", Text::new(t.font_small, t.text_faint));
        let value = if active { format!("{speed:.2}\u{d7}") } else { "\u{2014}".to_owned() };
        ui.p.text_in(caption, &value, Text::new(t.font_small, if active { t.accent2 } else { t.text_faint }).align(Align::Right));
        area.take_top(4.0);
        let bar = Rect::new(area.x, area.y, area.w, 8.0);
        ui.p.rrect(bar, 4.0, t.well);
        let mid = bar.x + bar.w * 0.5;
        if active && speed > 0.0 {
            let x = mid + (speed.log2() / 2.0).clamp(-1.0, 1.0) as f32 * bar.w * 0.5;
            let (from, to) = if x < mid { (x, mid) } else { (mid, x) };
            ui.p.rrect(Rect::new(from, bar.y, (to - from).max(2.0), bar.h), 4.0, t.accent2);
        }
        ui.p.rect(Rect::new(mid - 0.5, bar.y - 2.0, 1.0, bar.h + 4.0), t.text_faint);
        self.hover(ui, rect, "How fast the tape plays the repeats right now, after Speed and the speed keys.");
    }

    /// Loudness of the repeats right now.
    fn meter(&mut self, ui: &mut Ui, rect: Rect) {
        let t = ui.theme;
        let mut area = rect;
        let caption = area.take_top(14.0);
        ui.p.text_in(caption, "Repeats", Text::new(t.font_small, t.text_faint));
        area.take_top(4.0);
        let bar = Rect::new(area.x, area.y, area.w, 8.0);
        ui.p.rrect(bar, 4.0, t.well);
        let c = params::controls(&self.core.params);
        let level = if self.telemetry.active { (self.telemetry.gain * c.level * c.mix).clamp(0.0, 1.0) } else { 0.0 };
        if level > 0.0 {
            ui.p.rrect(Rect::new(bar.x, bar.y, bar.w * level, bar.h), 4.0, t.accent);
        }
        self.hover(ui, rect, "Loudness of the repeats right now, after Decay, Gate, Level and Mix.");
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
        if self.pad.is_some() {
            self.core.send(Command::AllNotesOff);
        }
    }
}

impl App for Editor {
    fn poll(&mut self) -> bool {
        self.core.telemetry.load() != self.telemetry || self.revision != Some(self.core.revision()) || self.watched() != self.drawn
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
            let rect = Rect::new(a.keys.x, a.keys.y, a.keys.w, a.controls.bottom() - a.keys.y);
            let action = settings::frame(ui, rect, &self.doc.layout);
            if let Some(layout) = action.changed {
                self.doc.layout = layout;
                self.core.edit(move |d| d.layout = layout);
            }
            if action.close {
                self.settings_open = false;
            }
        } else {
            self.keys(ui, a.keys);
            self.controls(ui, a.controls);
        }
        self.release_pad(ui);
        self.hint_line(ui, a.hint);
    }
}

/// Note name with middle C (60) as C4.
pub(crate) fn note_name(key: u8) -> String {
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
        assert_eq!(note_name(25), "C#1");
        assert_eq!(note_name(0), "C-1");
        assert_eq!(note_name(127), "G9");
    }

    #[test]
    fn every_control_has_a_short_hint_and_a_place() {
        let bounds = Rect::new(0.0, 0.0, WIDTH, HEIGHT);
        let a = areas(bounds);
        let layout = panels(a.controls, &ui_kit::Theme::default());
        for (i, def) in DEFS.iter().enumerate() {
            let hint = param_hint(i);
            assert!(!hint.is_empty() && hint.chars().count() <= 120, "{}: {} characters", def.name, hint.chars().count());
            let placed = layout.controls.iter().filter(|p| p.index == i).count();
            let in_header = i == params::SYNC || i == params::BPM;
            assert_eq!(placed, usize::from(!in_header), "{}", def.name);
        }
        assert!(IDLE_HINT.chars().count() <= 120);
        // Everything fits in the window and no two controls overlap.
        let inside = |r: &Rect| r.x >= a.controls.x && r.right() <= a.controls.right() + 0.01 && r.bottom() <= a.controls.bottom() + 0.01;
        for (n, p) in layout.controls.iter().enumerate() {
            assert!(inside(&p.rect), "{} at {:?}", DEFS[p.index].name, p.rect);
            for q in &layout.controls[n + 1..] {
                let overlap = p.rect.intersect(&q.rect);
                assert!(overlap.w * overlap.h == 0.0, "{} and {}", DEFS[p.index].name, DEFS[q.index].name);
            }
        }
        assert!(layout.panels[3].1.w >= 2.0 * KNOB_W + 24.0, "OUT is wide enough");
        assert!(layout.preview.h > 30.0);
        assert!(knob_rect(params::GATE).is_some() && knob_rect(params::HOLD).is_none());
    }

    #[test]
    fn status_says_what_repeats() {
        let idle = Telemetry::default();
        assert_eq!(status(&idle), ("Idle".to_owned(), false));
        let t = Telemetry { active: true, source: Source::Division(12), pass: 3, ..Telemetry::default() };
        assert_eq!(status(&t).0, "1/16 \u{b7} repeat 3");
        assert_eq!(status(&Telemetry { pass: 0, ..t }).0, "1/16 \u{b7} first pass");
        assert_eq!(status(&Telemetry { source: Source::Tone(48), ..t }).0, "Tone C3");
        assert_eq!(modifier_text(0b10_0001), "Reverse + Brake");
        assert_eq!(modifier_text(0), "");
    }
}
