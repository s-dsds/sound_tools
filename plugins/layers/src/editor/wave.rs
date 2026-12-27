//! The waveform of the chosen layer, as its gain and clipper leave it, with its start, end, loops and
//! slices to be dragged.

use super::parts::{bar as parts_bar, color, Field, Look};
use super::{Drag, Editor, GAP};
use crate::core::{Sound, Status};
use layers_engine::instrument::{MAX_LEVEL, MIN_LEVEL};
use layers_engine::shaper::curve;
use layers_engine::{Layer, Loop, LoopMode, Quality, Telemetry, Trigger, OUTPUTS};
use sample_kit::{slice, SampleData};
use ui_kit::{Align, Color, MouseCursor, Pos, Rect, Text, Ui};

/// What dragging over an empty part of the waveform makes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tool {
    Trim,
    Loop,
    Sustain,
    /// Slice markers, put down with a double click.
    Slices,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Handle {
    Start,
    End,
    /// Start or end of the main loop.
    Loop(bool),
    Sustain(bool),
    Marker(usize),
}

/// How near a handle has to be to be taken hold of.
const REACH: f32 = 6.0;

const MODES: [(LoopMode, &str); 3] = [(LoopMode::Off, "No loop"), (LoopMode::Forward, "Forward"), (LoopMode::PingPong, "Ping-pong")];
const QUALITIES: [(Quality, &str); 4] =
    [(Quality::Sinc, "Clean"), (Quality::Cubic, "Cubic"), (Quality::Linear, "Linear"), (Quality::Stepped, "Stepped")];

fn percent(v: f32) -> String {
    format!("{:.0} %", v * 100.0)
}

/// The rows of numbers under the waveform.
const FIELDS: [Field; 12] = [
    Field { label: "Root", range: [0.0, 127.0], default: 60.0, whole: true, get: |l| f32::from(l.root), set: |l, v| l.root = v as u8, text: |v| dsp_kit::spec::note_name(v as u8), ..Field::PLAIN },
    Field { label: "Tune", range: [-48.0, 48.0], whole: true, get: |l| l.tune, set: |l, v| l.tune = v, text: |v| format!("{v:+.0} st"), ..Field::PLAIN },
    Field { label: "Fine", range: [-100.0, 100.0], whole: true, get: |l| l.cents, set: |l, v| l.cents = v, text: |v| format!("{v:+.0} ct"), ..Field::PLAIN },
    Field { label: "Track", range: [0.0, 1.0], default: 1.0, get: |l| l.key_tracking, set: |l, v| l.key_tracking = v, text: percent, ..Field::PLAIN },
    Field { label: "Pan", range: [-1.0, 1.0], get: |l| l.pan, set: |l, v| l.pan = v, text: |v| format!("{:+.0}", v * 100.0), ..Field::PLAIN },
    Field { label: "Choke", range: [0.0, 16.0], whole: true, get: |l| f32::from(l.choke), set: |l, v| l.choke = v as u8, text: |v| if v == 0.0 { "none".into() } else { format!("{v:.0}") }, ..Field::PLAIN },
    Field { label: "Speed", range: [0.25, 4.0], default: 1.0, log: true, get: |l| l.stretch.speed, set: |l, v| l.stretch.speed = v, text: percent, ..Field::PLAIN },
    Field { label: "Cycle", range: [2.0, 500.0], default: 50.0, log: true, get: |l| l.stretch.cycle, set: |l, v| l.stretch.cycle = v, text: |v| format!("{v:.0} ms"), ..Field::PLAIN },
    Field { label: "Blend", default: 0.25, get: |l| l.stretch.crossfade, set: |l, v| l.stretch.crossfade = v, text: percent, ..Field::PLAIN },
    Field { label: "Loop fade", range: [0.0, 200.0], get: |l| l.main_loop.crossfade, set: |l, v| (l.main_loop.crossfade, l.sustain_loop.crossfade) = (v, v), text: |v| format!("{v:.0} ms"), ..Field::PLAIN },
    Field { label: "Output", range: [0.0, OUTPUTS as f32 - 1.0], whole: true, get: |l| f32::from(l.output), set: |l, v| l.output = v as u8, text: |v| crate::OUTPUT_NAMES[(v as usize).min(OUTPUTS - 1)].to_owned(), ..Field::PLAIN },
    Field { label: "Level", range: [MIN_LEVEL, MAX_LEVEL], get: |l| l.level, set: |l, v| l.level = v, text: |v| if v <= MIN_LEVEL { "-inf dB".into() } else { format!("{v:+.1} dB") }, ..Field::PLAIN },
];

/// What stands in the place of [`FIELDS`] 0 and 3 while the layer is sliced: the root key and the tracking
/// mean nothing then.
const SLICE_FIELDS: [Field; 2] = [
    Field { label: "First key", range: [0.0, 127.0], default: 36.0, whole: true, get: |l| f32::from(l.slices.base_key), set: |l, v| l.slices.base_key = v as u8, text: |v| dsp_kit::spec::note_name(v as u8), ..Field::PLAIN },
    Field { label: "Ends", whole: true, get: |l| f32::from(u8::from(l.slices.through)), set: |l, v| l.slices.through = v >= 0.5, text: |v| if v >= 0.5 { "with file".into() } else { "at next".into() }, ..Field::PLAIN },
];

/// The frame nearest to `at`, no further away than `reach`, where the sound crosses zero.
fn crossing(data: &SampleData, at: usize, reach: usize) -> usize {
    let Some(x) = data.channels().first() else { return at };
    let crosses = |i: usize| i > 0 && i < x.len() && (x[i - 1] < 0.0) != (x[i] < 0.0);
    (0..=reach).find_map(|d| [at.saturating_sub(d), at + d].into_iter().find(|i| crosses(*i))).unwrap_or(at)
}

/// Where the hits between two frames start, the first of them being a start too.
fn hits(data: &SampleData, sensitivity: f32, start: usize, end: usize) -> Vec<usize> {
    let found = slice::transients(data, sensitivity).into_iter().filter(|c| *c > start && *c < end);
    std::iter::once(start).chain(found).collect()
}

/// The part of the file shown, on the screen.
#[derive(Clone, Copy)]
struct Scale {
    r: Rect,
    from: f64,
    to: f64,
}

impl Scale {
    fn x(&self, frame: f64) -> f32 {
        self.r.x + ((frame - self.from) / (self.to - self.from)) as f32 * self.r.w
    }

    fn frame(&self, x: f32) -> f64 {
        self.from + f64::from((x - self.r.x) / self.r.w) * (self.to - self.from)
    }
}

impl Editor {
    pub(super) fn waveform(&mut self, ui: &mut Ui, mut area: Rect, index: usize, layer: &Layer, status: &Status, t: &Telemetry) {
        let bar = area.take_top(26.0);
        self.wave_tools(ui, bar, index, layer, status);
        area.take_top(4.0);
        let mut fields = area.take_bottom(46.0);
        area.take_bottom(6.0);
        for (k, row) in FIELDS.chunks(FIELDS.len() / 2).enumerate() {
            let line = fields.take_top(21.0);
            for (i, field) in row.iter().enumerate() {
                let field = match (k, i) {
                    (0, 0) if layer.slices.on => &SLICE_FIELDS[0],
                    (0, 3) if layer.slices.on => &SLICE_FIELDS[1],
                    _ => field,
                };
                self.field(ui, line.column(i, row.len(), 6.0), index, layer, field);
            }
            fields.take_top(4.0);
        }
        self.dropped(ui, area);
        ui.p.rect(area, ui.theme.well);
        match status {
            Status::Ready(sound) if sound.data.frames() > 0 => self.wave_view(ui, area, index, layer, sound, t),
            _ => {
                let (text, ink) = match status {
                    Status::Failed(why) => (format!("{}: {why}", layer.label()), ui.theme.danger),
                    Status::Loading => ("Loading".to_owned(), ui.theme.text_dim),
                    _ => ("This layer has no sound yet: choose a file".to_owned(), ui.theme.text_dim),
                };
                ui.p.text_in(area, &text, Text::new(ui.theme.font, ink).align(Align::Center));
            }
        }
    }

    /// The row of buttons over the waveform.
    fn wave_tools(&mut self, ui: &mut Ui, mut bar: Rect, index: usize, layer: &Layer, status: &Status) {
        let accent = ui.theme.accent;
        if ui.button(Ui::id("change-file"), bar.take_left(50.0), "File") {
            self.show_files(None, Some(index));
        }
        bar.take_left(GAP);
        for (tool, label) in [(Tool::Trim, "Trim"), (Tool::Loop, "Loop"), (Tool::Sustain, "Sustain loop"), (Tool::Slices, "Slices")] {
            let w = if tool == Tool::Sustain { 88.0 } else { 52.0 };
            if ui.button_ex(Ui::id(label), bar.take_left(w), label, self.tool == tool, accent) {
                self.tool = tool;
            }
            bar.take_left(2.0);
        }
        bar.take_left(GAP);
        self.choice(ui, bar.take_right(78.0), index, layer.quality, &QUALITIES, |l, q| l.quality = q);
        bar.take_right(GAP);
        for (w, label, on, set) in [
            // Off, on, and on with the same length on every key.
            (76.0, if layer.stretch.on && layer.stretch.keep_time { "Same time" } else { "Stretch" }, layer.stretch.on, (|l| {
                let s = &mut l.stretch;
                (s.on, s.keep_time) = (!(s.on && s.keep_time), s.on && !s.keep_time);
            }) as fn(&mut Layer)),
            (64.0, "Reverse", layer.reverse, |l| l.reverse = !l.reverse),
            (72.0, "One-shot", layer.trigger == Trigger::OneShot, |l| {
                l.trigger = if l.trigger == Trigger::Gated { Trigger::OneShot } else { Trigger::Gated };
            }),
        ] {
            if ui.button_ex(Ui::id(label), bar.take_right(w), label, on, accent) {
                self.core.edit_layer(index, set);
            }
            bar.take_right(4.0);
        }
        match self.tool {
            Tool::Trim => {
                if ui.button(Ui::id("trim-all"), bar.take_left(60.0), "Whole") {
                    self.core.edit_layer(index, |l| (l.start, l.end) = (0, None));
                }
            }
            Tool::Loop => self.choice(ui, bar.take_left(94.0), index, layer.main_loop.mode, &MODES, |l, m| l.main_loop.mode = m),
            Tool::Sustain => self.choice(ui, bar.take_left(94.0), index, layer.sustain_loop.mode, &MODES, |l, m| l.sustain_loop.mode = m),
            Tool::Slices => {
                self.slice_tools(ui, bar, index, layer, status);
                return;
            }
        }
        bar.take_left(4.0);
        self.snap_switch(ui, bar.take_left(46.0));
    }

    /// Whether what is put down goes to the nearest crossing of zero.
    fn snap_switch(&mut self, ui: &mut Ui, r: Rect) {
        if ui.button_ex(Ui::id("snap"), r, "Snap", self.snap, ui.theme.accent2) {
            self.snap = !self.snap;
        }
    }

    fn slice_tools(&mut self, ui: &mut Ui, mut bar: Rect, index: usize, layer: &Layer, status: &Status) {
        let accent = ui.theme.accent;
        if ui.button_ex(Ui::id("slices-on"), bar.take_left(36.0), if layer.slices.on { "On" } else { "Off" }, layer.slices.on, accent) {
            self.core.edit_layer(index, |l| l.slices.on = !l.slices.on);
        }
        bar.take_left(4.0);
        let Status::Ready(sound) = status else { return };
        let [start, end] = layer.region(None, sound.data.frames());
        let base = layer.slices.base_key;
        let menu = Ui::id("slice-grid");
        let anchor = bar.take_left(46.0);
        const PARTS: [usize; 6] = [4, 8, 12, 16, 32, 64];
        if ui.button(menu, anchor, "Grid") {
            ui.open_menu(menu, anchor, PARTS.iter().map(|p| format!("{p} parts")).collect(), None);
        }
        let mut cuts = None;
        if let Some(i) = ui.menu_result(menu) {
            cuts = Some(slice::grid(end - start, PARTS[i]).into_iter().map(|c| c + start).collect::<Vec<_>>());
        }
        bar.take_left(4.0);
        if ui.button(Ui::id("slice-hits"), bar.take_left(42.0), "Hits") {
            cuts = Some(hits(&sound.data, self.sensitivity, start, end));
        }
        // How many hits it finds: turning it cuts anew.
        bar.take_left(4.0);
        let look = Look { label: "Finer", text: &percent(self.sensitivity), bipolar: false };
        let slide = parts_bar(ui, &mut self.grab, Ui::id("sensitivity"), bar.take_left(66.0), f64::from(self.sensitivity), 0.5, look);
        if let Some(v) = slide.value {
            self.sensitivity = v as f32;
        }
        if slide.ended {
            cuts = Some(hits(&sound.data, self.sensitivity, start, end));
        }
        bar.take_left(4.0);
        self.snap_switch(ui, bar.take_left(46.0));
        if let Some(cuts) = cuts {
            self.core.edit_layer(index, |l| l.set_slices(&cuts, base));
        }
    }

    fn scale(&mut self, r: Rect, layer: &Layer, frames: usize) -> Scale {
        let (from, to) = match &self.zoom {
            Some((source, from, to)) if *source == layer.source && *to <= frames as f64 => (*from, *to),
            _ => (0.0, frames as f64),
        };
        Scale { r, from, to }
    }

    fn wave_view(&mut self, ui: &mut Ui, area: Rect, index: usize, layer: &Layer, sound: &Sound, t: &Telemetry) {
        let frames = sound.data.frames();
        let mut s = self.scale(area, layer, frames);
        let id = Ui::id("wave");
        let it = ui.interact(id, area);
        let mouse = ui.input.mouse;
        if it.hovered && ui.input.wheel.y != 0.0 {
            // Around the pointer.
            let at = s.frame(mouse.x);
            let by = if ui.input.wheel.y > 0.0 { 0.8 } else { 1.25 };
            let width = ((s.to - s.from) * by).clamp(32.0, (frames as f64).max(32.0));
            let from = (at - (at - s.from) * width / (s.to - s.from)).clamp(0.0, (frames as f64 - width).max(0.0));
            self.zoom = Some((layer.source.clone(), from, (from + width).min(frames as f64)));
            s = self.scale(area, layer, frames);
        }
        draw_wave(ui, &s, layer, sound, color(index));
        let handles = handles(layer, frames, &s);
        self.draw_marks(ui, &s, layer, frames, &handles);
        for (head_layer, frame) in &t.heads[..t.head_count] {
            let x = s.x(f64::from(*frame));
            if usize::from(*head_layer) == index && t.voices > 0 && x >= area.x && x <= area.right() {
                ui.p.vline(x, area.y, area.bottom(), ui.theme.text);
            }
        }
        let near = handles
            .iter()
            .filter(|(_, x)| (x - mouse.x).abs() <= REACH)
            .min_by(|a, b| (a.1 - mouse.x).abs().total_cmp(&(b.1 - mouse.x).abs()))
            .map(|h| h.0);
        if it.hovered {
            ui.set_cursor(if near.is_some() { MouseCursor::EwResize } else { MouseCursor::Crosshair });
        }
        if it.right_pressed {
            if let Some(Handle::Marker(m)) = near {
                self.core.edit_layer(index, |l| {
                    l.slices.markers.remove(m);
                });
            }
        }
        if it.pressed {
            self.core.begin_gesture();
            let at = self.place(&s, sound, mouse.x);
            self.drag = match near {
                Some(handle) => Drag::Wave(handle),
                None if ui.input.alt => Drag::Scroll,
                None if self.tool == Tool::Slices => {
                    if it.double {
                        self.core.edit_layer(index, |l| {
                            l.slices.on = true;
                            l.slices.markers.push(at);
                        });
                    } else {
                        self.play_slice(layer, s.frame(mouse.x));
                    }
                    Drag::Nothing
                }
                None => Drag::Range(s.frame(mouse.x)),
            };
        }
        if it.released {
            self.core.release_pointer();
        }
        if !it.held {
            return;
        }
        match self.drag {
            Drag::Wave(handle) if it.delta.x != 0.0 => {
                let at = self.place(&s, sound, mouse.x);
                self.core.edit_layer(index, |l| move_handle(l, handle, at, frames));
            }
            Drag::Range(from) if it.from_press.x.abs() > 3.0 => {
                let (a, b) = (self.place(&s, sound, s.x(from)), self.place(&s, sound, mouse.x));
                let (a, b) = (a.min(b), a.max(b).max(a.min(b) + 1));
                let tool = self.tool;
                self.core.edit_layer(index, |l| match tool {
                    Tool::Trim => (l.start, l.end) = (a, Some(b)),
                    Tool::Loop => set_loop(&mut l.main_loop, a, b),
                    _ => set_loop(&mut l.sustain_loop, a, b),
                });
            }
            Drag::Scroll => {
                let by = (-f64::from(it.delta.x / area.w) * (s.to - s.from)).clamp(-s.from, frames as f64 - s.to);
                self.zoom = Some((layer.source.clone(), s.from + by, s.to + by));
            }
            _ => {}
        }
    }

    /// The frame under `x`, moved to a crossing of zero nearby if those are asked for.
    fn place(&self, s: &Scale, sound: &Sound, x: f32) -> u32 {
        let frames = sound.data.frames();
        let at = s.frame(x).round().clamp(0.0, frames as f64) as usize;
        let reach = ((s.to - s.from) / f64::from(s.r.w) * 6.0) as usize;
        let at = if self.snap && at > reach && at + reach < frames { crossing(&sound.data, at, reach) } else { at };
        at as u32
    }

    /// Plays the slice under the pointer for as long as the button is down.
    fn play_slice(&self, layer: &Layer, frame: f64) {
        let slice = layer.slices.markers.iter().rposition(|m| f64::from(*m) <= frame);
        if let Some(key) = slice.and_then(|s| layer.slices.base_key.checked_add(s as u8)).filter(|k| *k < 128) {
            self.core.press_pointer(key, 1.0);
        }
    }

    fn draw_marks(&self, ui: &mut Ui, s: &Scale, layer: &Layer, frames: usize, handles: &[(Handle, f32)]) {
        let theme = ui.theme;
        let r = s.r;
        let [start, end] = layer.region(None, frames).map(|f| s.x(f as f64).clamp(r.x, r.right()));
        // What does not play lies in the dark.
        for (a, b) in [(r.x, start), (end, r.right())] {
            ui.p.rect(Rect::new(a, r.y, (b - a).max(0.0), r.h), theme.bg.alpha(0.72));
        }
        let bands = [(&layer.main_loop, theme.accent2, 0.0, "loop"), (&layer.sustain_loop, theme.accent, 16.0, "sustain")];
        for (l, c, lower, name) in bands.into_iter().filter(|b| b.0.is_on() && !layer.slices.on) {
            let a = s.x(f64::from(l.start)).clamp(r.x, r.right());
            let b = s.x(l.end.map_or(frames as f64, f64::from)).clamp(r.x, r.right());
            ui.p.rect(Rect::new(a, r.y, b - a, r.h), c.alpha(0.09));
            let head = Rect::new(a, r.y + lower, b - a, 15.0);
            ui.p.rect(head, c.alpha(0.35));
            let name = if l.mode == LoopMode::PingPong { format!("{name} < >") } else { format!("{name} >") };
            ui.p.clipped(head, |p| p.text_in(head.inset_xy(5.0, 0.0), &name, Text::new(theme.font_small, theme.text)));
        }
        for (handle, x) in handles {
            if *x < r.x - 1.0 || *x > r.right() + 1.0 {
                continue;
            }
            let (c, w) = match handle {
                Handle::Start | Handle::End => (theme.text_dim, 2.0),
                Handle::Loop(_) => (theme.accent2, 1.5),
                Handle::Sustain(_) => (theme.accent, 1.5),
                Handle::Marker(_) => (theme.accent, 1.0),
            };
            ui.p.line(Pos::new(*x, r.y), Pos::new(*x, r.bottom()), w, c);
            if let Handle::Marker(m) = handle {
                let flag = Rect::new(*x, r.bottom() - 14.0, 20.0, 14.0);
                ui.p.rect(flag, c);
                ui.p.text_in(flag, &(m + 1).to_string(), Text::new(10.0, theme.bg).align(Align::Center));
            }
        }
    }
}

fn set_loop(l: &mut Loop, start: u32, end: u32) {
    if !l.is_on() {
        l.mode = LoopMode::Forward;
    }
    (l.start, l.end) = (start, Some(end));
}

/// What can be taken hold of, and where it is on the screen.
fn handles(layer: &Layer, frames: usize, s: &Scale) -> Vec<(Handle, f32)> {
    let end = |e: Option<u32>| e.map_or(frames as f64, f64::from).min(frames as f64);
    let mut all = vec![(Handle::Start, f64::from(layer.start)), (Handle::End, end(layer.end))];
    if layer.slices.on {
        all.extend(layer.slices.markers.iter().enumerate().map(|(i, m)| (Handle::Marker(i), f64::from(*m))));
    } else {
        for (l, handle) in [(&layer.main_loop, Handle::Loop as fn(bool) -> Handle), (&layer.sustain_loop, Handle::Sustain)] {
            if l.is_on() {
                all.extend([(handle(false), f64::from(l.start)), (handle(true), end(l.end))]);
            }
        }
    }
    all.into_iter().map(|(h, at)| (h, s.x(at))).collect()
}

/// Puts a handle at frame `at`, as far as its neighbours let it.
fn move_handle(l: &mut Layer, handle: Handle, at: u32, frames: usize) {
    let side = |span: &mut Loop, is_end: bool| {
        if is_end {
            span.end = Some(at.max(span.start + 1));
        } else {
            span.start = at.min(span.end.unwrap_or(frames as u32).saturating_sub(1));
        }
    };
    match handle {
        Handle::Start => l.start = at.min(l.end.unwrap_or(frames as u32).saturating_sub(1)),
        Handle::End => l.end = (at < frames as u32).then_some(at.max(l.start + 1)),
        Handle::Loop(is_end) => side(&mut l.main_loop, is_end),
        Handle::Sustain(is_end) => side(&mut l.sustain_loop, is_end),
        Handle::Marker(m) => {
            let markers = &mut l.slices.markers;
            let low = if m == 0 { 0 } else { markers[m - 1] + 1 };
            let high = markers.get(m + 1).map_or(frames as u32, |n| *n).saturating_sub(1);
            if let Some(marker) = markers.get_mut(m) {
                *marker = at.clamp(low, high.max(low));
            }
        }
    }
}

/// The waveform after gain and clipper: what is cut off is seen before it is heard.
fn draw_wave(ui: &mut Ui, s: &Scale, layer: &Layer, sound: &Sound, c: Color) {
    let gain = 10f32.powf(layer.gain / 20.0);
    let shaped = |v: f32| curve(layer.clip, v * gain).clamp(-1.0, 1.0);
    let r = s.r;
    let middle = r.y + r.h * 0.5;
    let half = r.h * 0.5 - 2.0;
    let per_px = (s.to - s.from) / f64::from(r.w);
    ui.p.hline(r.x, r.right(), middle, ui.theme.border);
    if per_px < 1.0 {
        let Some(x) = sound.data.channels().first() else { return };
        let points: Vec<Pos> = (s.from as usize..=(s.to as usize + 1).min(x.len() - 1))
            .map(|i| Pos::new(s.x(i as f64), middle - shaped(x[i]) * half))
            .collect();
        ui.p.clipped(r, |p| p.polyline(&points, 1.5, c));
        return;
    }
    let columns = r.w as usize;
    let mut top = Vec::with_capacity(columns * 2);
    let mut bottom = Vec::with_capacity(columns);
    for i in 0..columns {
        let from = s.from + i as f64 * per_px;
        let [lo, hi] = sound.peaks.range(from, from + per_px, per_px);
        let x = r.x + i as f32;
        top.push(Pos::new(x, (middle - shaped(hi) * half).min(middle - 0.5)));
        bottom.push(Pos::new(x, (middle - shaped(lo) * half).max(middle + 0.5)));
    }
    top.extend(bottom.into_iter().rev());
    ui.p.polygon(&top, c.alpha(0.85));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn handles_stay_in_order_and_markers_do_not_pass_each_other() {
        let mut l = Layer::default();
        l.set_slices(&[0, 100, 200], 36);
        move_handle(&mut l, Handle::Marker(1), 500, 1000);
        assert_eq!(l.slices.markers, [0, 199, 200]);
        move_handle(&mut l, Handle::Marker(2), 5000, 1000);
        assert_eq!(l.slices.markers, [0, 199, 999]);
        move_handle(&mut l, Handle::End, 400, 1000);
        move_handle(&mut l, Handle::Start, 700, 1000);
        assert_eq!((l.start, l.end), (399, Some(400)));
        move_handle(&mut l, Handle::End, 1000, 1000);
        assert_eq!(l.end, None, "the end of the file");
        l.main_loop = Loop::forward(10, 20);
        move_handle(&mut l, Handle::Loop(false), 50, 1000);
        move_handle(&mut l, Handle::Loop(true), 5, 1000);
        assert_eq!((l.main_loop.start, l.main_loop.end), (19, Some(20)));
    }

    #[test]
    fn markers_snap_to_the_nearest_crossing_of_zero() {
        let x: Vec<f32> = (0..100).map(|i| if i / 10 % 2 == 0 { 0.5 } else { -0.5 }).collect();
        let data = SampleData::new(vec![x], 48_000.0);
        assert_eq!([crossing(&data, 33, 8), crossing(&data, 36, 8), crossing(&data, 35, 2)], [30, 40, 35]);
    }
}
