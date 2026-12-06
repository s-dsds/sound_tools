//! The source of a sample layer: the file and its state, then a zoomable waveform of the whole
//! file with the part the layer plays bright between two handles, the layer's envelope drawn
//! over it and the slice markers, and a scroll bar.
//!
//! Wheel: zoom around the pointer; Shift+wheel, or dragging the waveform (with either button)
//! or the scroll bar: scroll; double-click: zoom to the played part and back. The handles snap to zero crossings;
//! hold Shift for fine moves without snapping.

use super::colors::{layer_color, SAMPLE};
use super::controls::{fit, spinner};
use super::Editor;
use crate::doc::SourceDoc;
use crate::pool::SampleStatus;
use sample_kit::{Peaks, SampleData};
use std::path::{Path, PathBuf};
use ui_kit::{Align, Color, MouseCursor, Pos, Rect, Text, Ui};

const INFO_H: f32 = 26.0;
const SCROLL_H: f32 = 10.0;
/// How near a handle a press takes it, in pixels.
const HANDLE_REACH: f32 = 6.0;
/// The narrowest view, in frames.
const MIN_SPAN: f64 = 64.0;
/// How far a handle looks for a zero crossing, in seconds.
const SNAP_SECONDS: f64 = 0.002;

/// The frames on screen: `span` of them from `start`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Window {
    pub start: f64,
    pub span: f64,
}

impl Window {
    pub fn whole(frames: f64) -> Self {
        Self { start: 0.0, span: frames.max(MIN_SPAN) }
    }

    /// Keeps the view inside a file of `frames` frames, no narrower than a few frames.
    pub fn clamp(&mut self, frames: f64) {
        let frames = frames.max(MIN_SPAN);
        self.span = self.span.clamp(MIN_SPAN, frames);
        self.start = self.start.clamp(0.0, frames - self.span);
    }

    pub fn x(&self, rect: Rect, frame: f64) -> f32 {
        rect.x + ((frame - self.start) / self.span) as f32 * rect.w
    }

    pub fn frame(&self, rect: Rect, x: f32) -> f64 {
        self.start + f64::from((x - rect.x) / rect.w.max(1.0)) * self.span
    }

    /// Zooms by `factor` (below 1 zooms in) keeping the frame under `x` where it is.
    pub fn zoom(&mut self, rect: Rect, x: f32, factor: f64, frames: f64) {
        let anchor = self.frame(rect, x);
        let along = f64::from((x - rect.x) / rect.w.max(1.0));
        self.span *= factor;
        self.clamp(frames);
        self.start = anchor - along * self.span;
        self.clamp(frames);
    }
}

/// Which handle a press at `x` takes, if it is near one: the nearer of the two.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Handle {
    Start,
    End,
}

pub fn handle_at(x: f32, start_x: f32, end_x: f32) -> Option<Handle> {
    let (ds, de) = ((x - start_x).abs(), (x - end_x).abs());
    match (ds <= HANDLE_REACH, de <= HANDLE_REACH) {
        (false, false) => None,
        (true, false) => Some(Handle::Start),
        (false, true) => Some(Handle::End),
        // Both near (a tiny region): the side the pointer is on.
        (true, true) => Some(if ds < de || (ds == de && x < start_x) { Handle::Start } else { Handle::End }),
    }
}

/// The frame nearest `frame` (within `radius`) where the signal `at` crosses zero: the first
/// frame of a new sign, or a frame at exactly zero. `frame` itself when there is none.
pub fn snap_to_zero(at: impl Fn(usize) -> f32, frame: usize, radius: usize, frames: usize) -> usize {
    let crossing = |i: usize| i > 0 && i < frames && (at(i) == 0.0 || (at(i - 1) < 0.0) != (at(i) < 0.0));
    for k in 0..=radius {
        if let Some(i) = frame.checked_sub(k).filter(|&i| crossing(i)) {
            return i;
        }
        if crossing(frame + k) {
            return frame + k;
        }
    }
    frame
}

/// The envelope's level (0..=1) `ms` milliseconds into a hit, for drawing: a straight attack,
/// the hold, then a decay from a straight line (`curve` 0) to a steep fall (1). A decay at its
/// longest never falls.
pub fn envelope_at(ms: f32, attack: f32, hold: f32, decay: f32, curve: f32, plays_out: bool) -> f32 {
    if ms < attack {
        return ms / attack.max(1e-3);
    }
    let after = ms - attack - hold;
    if after <= 0.0 || plays_out {
        return 1.0;
    }
    let u = (after / decay.max(1e-3)).min(1.0);
    (1.0 - u).powf(1.0 + 3.0 * curve)
}

/// A layer's end as saved: past the file means "to its end".
pub fn stored_end(end: f64, frames: usize) -> u32 {
    if end >= frames as f64 {
        u32::MAX
    } else {
        end.max(0.0) as u32
    }
}

/// What is being dragged in the view.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Drag {
    Handle(Handle, f64),
    Pan(f64),
}

/// The outline of the file's waveform as last drawn, with what it was drawn for.
#[derive(Default)]
struct WaveCache {
    key: Option<(PathBuf, [u64; 2], [u32; 3])>,
    points: Vec<Pos>,
}

/// The view's state across frames.
#[derive(Default)]
pub struct SampleView {
    path: Option<PathBuf>,
    window: Option<Window>,
    pinned: Option<(f64, f64)>,
    drag: Option<Drag>,
    cache: WaveCache,
}

impl SampleView {
    /// Shows frames `start..end` once a file is shown.
    pub fn pin(&mut self, start: f64, end: f64) {
        self.pinned = Some((start, end - start));
    }
}

/// The min/max outline of `data` over the view, one column per pixel of `rect`.
fn outline(data: &SampleData, peaks: &Peaks, view: Window, rect: Rect) -> Vec<Pos> {
    let columns = rect.w.max(1.0) as usize;
    let per_px = view.span / columns as f64;
    let mid = rect.y + rect.h * 0.5;
    let half = rect.h * 0.5 * 0.92;
    let raw = per_px < 2.0 * Peaks::BASE as f64;
    let mut top = Vec::with_capacity(columns * 2 + 2);
    let mut bottom = Vec::with_capacity(columns + 1);
    for i in 0..=columns {
        let a = view.start + per_px * i as f64;
        let [lo, hi] = if raw { data.range(a, a + per_px) } else { peaks.range(a, a + per_px.max(1.0), per_px) };
        let x = rect.x + i as f32;
        top.push(Pos::new(x, mid - hi.clamp(-1.0, 1.0) * half - 0.5));
        bottom.push(Pos::new(x, mid - lo.clamp(-1.0, 1.0) * half + 0.5));
    }
    top.extend(bottom.into_iter().rev());
    top
}

fn mono_at(data: &SampleData, i: usize) -> f32 {
    let channels = data.channels();
    channels.iter().map(|c| c.get(i).copied().unwrap_or(0.0)).sum::<f32>() / channels.len().max(1) as f32
}

fn file_name(path: &Path) -> String {
    path.file_name().map_or_else(|| path.display().to_string(), |n| n.to_string_lossy().into_owned())
}

fn seconds_text(s: f64) -> String {
    if s < 10.0 {
        format!("{s:.2} s")
    } else {
        format!("{}:{:04.1}", (s / 60.0) as u32, s % 60.0)
    }
}

impl Editor {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn sample_view(&mut self, ui: &mut Ui, area: Rect, pad: usize, slot: usize, path: &Path, start: u32, end: u32) {
        let t = ui.theme;
        let mut inner = area;
        let mut info = inner.take_top(INFO_H);
        let reload = info.take_right(70.0).centered(70.0, 24.0);
        info.take_right(6.0);
        let replace = info.take_right(84.0).centered(84.0, 24.0);
        info.take_right(10.0);
        if ui.button(Ui::id("sample-replace"), replace, "Replace\u{2026}") {
            self.open_browser(super::browser_panel::Purpose::Replace(pad, slot));
        }
        if ui.button(Ui::id("sample-reload"), reload, "Reload") {
            self.core.reload_sample(path);
        }
        self.hover(ui, replace, "Plays another file in this layer, keeping all its settings.");
        self.hover(ui, reload, "Reads the file again from disk: after it changed, or to retry a file that could not be read.");

        let status = self.file(path).and_then(|f| f.status.clone());
        let bpm = self.file(path).and_then(|f| f.bpm);
        let name_style = Text::new(t.font, t.text).bold();
        let name = fit(&ui.p, &file_name(path), name_style, info.w * 0.55);
        let name_w = ui.p.text_width(&name, name_style);
        ui.p.text_in(info, &name, name_style);
        let mut details = info;
        details.take_left(name_w + 10.0);
        let (text, color) = match &status {
            Some(SampleStatus::Ready { data, .. }) => {
                let channels = if data.channels().len() > 1 { "stereo" } else { "mono" };
                let mut text = format!("{:.1} kHz {channels} \u{b7} {}", data.sample_rate() / 1000.0, seconds_text(data.duration()));
                let frames = data.frames() as f64;
                let played = f64::from(end).min(frames) - f64::from(start).min(frames);
                if played < frames - 0.5 {
                    text.push_str(&format!(" \u{b7} plays {}", seconds_text(played.max(0.0) / data.sample_rate())));
                }
                if let Some(bpm) = bpm {
                    text.push_str(&format!(" \u{b7} {bpm:.0} BPM?"));
                }
                (text, t.text_faint)
            }
            Some(SampleStatus::Failed(why)) => (format!("cannot be read: {why}"), t.danger),
            _ => ("loading\u{2026}".to_owned(), t.text_dim),
        };
        let shown = fit(&ui.p, &text, Text::new(t.font_small, color), details.w);
        ui.p.text_in(details, &shown, Text::new(t.font_small, color));
        if self.hovering(ui, info) {
            self.hint = format!("{}{}", path.display(), if bpm.is_some() { " (the tempo is a guess from its length, as a loop of whole bars)" } else { "" });
        }
        inner.take_top(6.0);

        let slicing_rect = inner.take_bottom(super::slicing::HEIGHT);
        inner.take_bottom(10.0);
        let scroll = inner.take_bottom(SCROLL_H);
        inner.take_bottom(4.0);
        let wave = inner;
        ui.well(wave);

        let Some(SampleStatus::Ready { data, peaks }) = status else {
            if matches!(status, Some(SampleStatus::Failed(_))) {
                ui.p.text_in(wave, "This file cannot be read: Replace it, or Reload once it is back.", Text::new(t.font, t.danger).align(Align::Center));
            } else {
                spinner(&mut ui.p, wave.center(), 9.0, self.time, t.text_dim);
            }
            return;
        };
        let frames = data.frames();
        let total = frames as f64;
        let region_end = if end == u32::MAX { total } else { f64::from(end).min(total) };
        let region_start = f64::from(start).min(region_end);

        // The view starts over for a new file.
        if self.sample.path.as_deref() != Some(path) {
            self.sample.path = Some(path.to_owned());
            self.sample.window = Some(Window::whole(total));
            self.sample.drag = None;
        }
        if let Some((s, span)) = self.sample.pinned.take() {
            self.sample.window = Some(Window { start: s, span });
        }
        let mut view = self.sample.window.unwrap_or(Window::whole(total));
        view.clamp(total);
        let body = wave.inset_xy(1.0, 1.0);
        let lane = Rect::new(body.x, body.y + 16.0, body.w, body.h - 22.0);

        // The handles first: they sit on top of the waveform.
        let (sx, ex) = (view.x(body, region_start), view.x(body, region_end));
        let mouse = ui.input.mouse;
        let shift = ui.input.shift;
        let it = ui.interact(Ui::id("sample-wave"), body);
        let near = if body.contains(mouse) { handle_at(mouse.x, sx, ex) } else { None };
        if it.pressed {
            self.sample.drag = match near {
                Some(h) if !it.double => {
                    self.begin_gesture();
                    Some(Drag::Handle(h, if h == Handle::Start { region_start } else { region_end }))
                }
                _ => Some(Drag::Pan(view.start)),
            };
            if it.double && near.is_none() {
                // The whole file zooms to the played part; anything else zooms back out.
                let whole = Window::whole(total);
                let length = region_end - region_start;
                view = if (view.span - whole.span).abs() < 1.0 { Window { start: region_start - length * 0.05, span: length * 1.1 } } else { whole };
                view.clamp(total);
                self.sample.drag = None;
            }
        }
        if it.held {
            let per_px = view.span / f64::from(body.w.max(1.0));
            match self.sample.drag {
                Some(Drag::Handle(handle, from)) => {
                    let fine = if shift { 0.1 } else { 1.0 };
                    let target = (from + f64::from(it.from_press.x) * per_px * fine).clamp(0.0, total);
                    let radius = (SNAP_SECONDS * data.sample_rate()) as usize;
                    let snapped = if shift || target >= total { target } else { snap_to_zero(|i| mono_at(&data, i), target as usize, radius, frames) as f64 };
                    let (new_start, new_end) = match handle {
                        Handle::Start => (snapped.min(region_end - 1.0).max(0.0), region_end),
                        Handle::End => (region_start, snapped.max(region_start + 1.0)),
                    };
                    let (s, e) = (new_start as u32, stored_end(new_end, frames));
                    if (s, e) != (start, end) {
                        let path = path.to_owned();
                        self.core.edit(|d| {
                            if let Some(l) = d.layer_mut(pad, slot) {
                                l.source = SourceDoc::Sample { path, start: s, end: e };
                            }
                        });
                    }
                }
                Some(Drag::Pan(from)) => {
                    view.start = from - f64::from(it.from_press.x) * per_px;
                    view.clamp(total);
                }
                None => {}
            }
        }
        if it.released {
            if matches!(self.sample.drag, Some(Drag::Handle(..))) {
                self.end_gesture();
            }
            self.sample.drag = None;
        }
        if it.hovered && (ui.input.wheel.y != 0.0 || ui.input.wheel.x != 0.0) {
            if shift {
                view.start -= f64::from(ui.input.wheel.y) * view.span * 0.15;
            } else {
                view.zoom(body, mouse.x, 0.8f64.powf(f64::from(ui.input.wheel.y)), total);
            }
            view.start -= f64::from(ui.input.wheel.x) * view.span * 0.15;
            view.clamp(total);
        }
        if ui.input.middle_down && body.contains(mouse) && ui.input.mouse_delta.x != 0.0 {
            view.start -= f64::from(ui.input.mouse_delta.x) * view.span / f64::from(body.w.max(1.0));
            view.clamp(total);
        }
        let on_handle = matches!(self.sample.drag, Some(Drag::Handle(..))) || (it.hovered && near.is_some());
        if on_handle {
            ui.set_cursor(MouseCursor::EwResize);
        } else if it.held {
            ui.set_cursor(MouseCursor::Move);
        }
        self.scroll_bar(ui, scroll, &mut view, total, region_start, region_end);
        self.sample.window = Some(view);

        // Drawing: the file dim, the played part bright, the envelope, the markers, the handles.
        let (sx, ex) = (view.x(body, region_start), view.x(body, region_end));
        let key = (path.to_owned(), [view.start.to_bits(), view.span.to_bits()], [lane.x.to_bits(), lane.w.to_bits(), lane.h.to_bits()]);
        if self.sample.cache.key.as_ref() != Some(&key) {
            self.sample.cache.points = outline(&data, &peaks, view, lane);
            self.sample.cache.key = Some(key);
        }
        let layer = self.doc.layer(pad, slot).cloned();
        let color = layer.as_ref().map_or(SAMPLE, layer_color);
        ui.p.hline(body.x, body.right(), lane.y + lane.h * 0.5, t.border.alpha(0.5));
        ui.p.clipped(body, |p| p.polygon(&self.sample.cache.points, t.text_faint.alpha(0.55)));
        let region = Rect::new(sx.max(body.x), body.y, (ex.min(body.right()) - sx.max(body.x)).max(0.0), body.h);
        if region.w > 0.0 {
            ui.p.rect(region, color.alpha(0.07));
            ui.p.clipped(region, |p| p.polygon(&self.sample.cache.points, color.mix(t.text, 0.35)));
        }
        if let Some(layer) = &layer {
            self.envelope_overlay(ui, lane, body, view, pad, layer, region_start, region_end, data.sample_rate(), color);
        }
        let markers = self.slice_markers(path, start, end, frames);
        ui.p.clipped(body, |p| {
            for (k, &cut) in markers.iter().enumerate() {
                let x = view.x(body, cut as f64);
                if x < body.x - 20.0 || x > body.right() {
                    continue;
                }
                p.vline(x, body.y + 14.0, body.bottom(), t.accent2.alpha(0.75));
                let tab = Rect::new(x, body.y + 1.0, 16.0, 13.0);
                p.rrect(tab, 3.0, t.accent2.alpha(0.85));
                p.text_in(tab, &(k + 1).to_string(), Text::new(t.font_small - 2.0, super::colors::INK).bold().align(Align::Center));
            }
            for (x, handle) in [(sx, Handle::Start), (ex, Handle::End)] {
                let hot = near == Some(handle) || matches!(self.sample.drag, Some(Drag::Handle(h, _)) if h == handle);
                let ink = if hot { Color::WHITE } else { t.text.alpha(0.85) };
                p.rect(Rect::new(x - 1.0, body.y, 2.0, body.h), ink);
                let grip = if handle == Handle::Start { Rect::new(x, body.bottom() - 16.0, 9.0, 16.0) } else { Rect::new(x - 9.0, body.bottom() - 16.0, 9.0, 16.0) };
                p.rrect(grip, 2.5, ink);
            }
        });
        let reverse = layer.as_ref().is_some_and(|l| l.get("reverse") >= 0.5);
        if reverse && region.w > 60.0 {
            let tag = Rect::new(region.right() - 78.0, body.bottom() - 20.0, 66.0, 16.0);
            ui.p.rrect(tag, 8.0, color);
            let c = Pos::new(tag.x + 10.0, tag.center().y);
            ui.p.polygon(&[Pos::new(c.x - 4.0, c.y), Pos::new(c.x + 3.0, c.y - 4.0), Pos::new(c.x + 3.0, c.y + 4.0)], super::colors::INK);
            ui.p.text_in(Rect::new(tag.x + 16.0, tag.y, tag.w - 18.0, tag.h), "reversed", Text::new(t.font_small - 1.0, super::colors::INK).bold());
        }
        if self.hovering(ui, body) {
            self.hint = if on_handle {
                "Drag to set where the layer starts or ends; it snaps to zero crossings. Shift: fine, without snapping.".to_owned()
            } else {
                "Wheel: zoom · Shift+wheel, drag or middle-drag: scroll · double-click: zoom to the played part · drag a white handle: start or end".to_owned()
            };
        }

        self.slicing(ui, slicing_rect, pad, slot, path, start, end, frames, markers.len());
    }

    /// The whole file as a bar: the played part in colour, the view as a thumb to drag.
    fn scroll_bar(&mut self, ui: &mut Ui, rect: Rect, view: &mut Window, total: f64, region_start: f64, region_end: f64) {
        let t = ui.theme;
        let whole = Window::whole(total);
        let it = ui.interact(Ui::id("sample-scroll"), rect.inset_xy(0.0, -3.0));
        if it.pressed {
            let thumb = Rect::new(whole.x(rect, view.start), rect.y, (view.span / total) as f32 * rect.w, rect.h);
            if !thumb.contains(ui.input.mouse) {
                view.start = whole.frame(rect, ui.input.mouse.x) - view.span * 0.5;
                view.clamp(total);
            }
            self.sample.drag = Some(Drag::Pan(view.start));
        }
        if let (true, Some(Drag::Pan(from))) = (it.held, self.sample.drag) {
            view.start = from + f64::from(it.from_press.x) / f64::from(rect.w.max(1.0)) * total;
            view.clamp(total);
        }
        if it.released {
            self.sample.drag = None;
        }
        ui.p.rrect(rect, rect.h * 0.5, t.well);
        let played = Rect::new(whole.x(rect, region_start), rect.y + 3.0, ((region_end - region_start) / total) as f32 * rect.w, rect.h - 6.0);
        ui.p.rrect(played, 2.0, t.text_faint);
        let thumb = Rect::new(whole.x(rect, view.start), rect.y, ((view.span / total) as f32 * rect.w).max(12.0), rect.h);
        let hot = it.hovered || it.held;
        ui.p.rrect(thumb, rect.h * 0.5, t.text.alpha(if hot { 0.35 } else { 0.18 }));
        ui.p.rrect_stroke(thumb, rect.h * 0.5, 1.0, t.text.alpha(if hot { 0.6 } else { 0.3 }));
        if hot {
            ui.set_cursor(MouseCursor::EwResize);
        }
        self.hover(ui, rect, "The whole file: the grey part plays, the bright box is what the waveform shows. Drag it to scroll.");
    }

    /// The layer's envelope over the part it plays: attack, hold, decay, from the end when
    /// reversed.
    #[allow(clippy::too_many_arguments)]
    fn envelope_overlay(&self, ui: &mut Ui, lane: Rect, body: Rect, view: Window, pad: usize, layer: &crate::doc::LayerDoc, start: f64, end: f64, rate: f64, color: Color) {
        let pad_tune = self.doc.pads[pad].get("tune");
        let pad_decay = self.doc.pads[pad].get("decay");
        let speed = 2f64.powf(f64::from(layer.get("tune") + layer.get("fine") / 100.0 + pad_tune) / 12.0);
        let frames_per_ms = rate / 1000.0 * speed;
        let decay_spec = pads_engine::layer_index("decay").map(|i| pads_engine::LAYER_SPECS[i].max).unwrap_or(f32::MAX);
        let plays_out = layer.get("decay") >= decay_spec;
        let (attack, hold, decay, curve) = (layer.get("attack"), layer.get("hold"), layer.get("decay") * pad_decay, layer.get("curve"));
        let reverse = layer.get("reverse") >= 0.5;
        let length_ms = ((end - start) / frames_per_ms) as f32;
        let steps = 120;
        let top = lane.y + 4.0;
        let height = lane.h - 8.0;
        let points: Vec<Pos> = (0..=steps)
            .map(|k| {
                let ms = length_ms * k as f32 / steps as f32;
                let frame = if reverse { end - f64::from(ms) * frames_per_ms } else { start + f64::from(ms) * frames_per_ms };
                let level = envelope_at(ms, attack, hold, decay, curve, plays_out);
                Pos::new(view.x(body, frame), top + (1.0 - level) * height)
            })
            .collect();
        ui.p.clipped(body, |p| p.polyline(&points, 1.5, color.mix(Color::WHITE, 0.5).alpha(0.75)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RECT: Rect = Rect::new(100.0, 0.0, 400.0, 100.0);

    #[test]
    fn the_view_maps_frames_to_pixels_and_back_and_stays_in_the_file() {
        let view = Window { start: 1000.0, span: 4000.0 };
        assert_eq!(view.x(RECT, 1000.0), 100.0);
        assert_eq!(view.x(RECT, 5000.0), 500.0);
        assert_eq!(view.frame(RECT, 300.0), 3000.0);
        let mut wide = Window { start: -50.0, span: 1e9 };
        wide.clamp(48_000.0);
        assert_eq!(wide, Window { start: 0.0, span: 48_000.0 });
        let mut late = Window { start: 47_000.0, span: 4000.0 };
        late.clamp(48_000.0);
        assert_eq!(late.start, 44_000.0);
        let mut tiny = Window { start: 0.0, span: 2.0 };
        tiny.clamp(48_000.0);
        assert_eq!(tiny.span, MIN_SPAN);
    }

    #[test]
    fn zooming_keeps_the_frame_under_the_pointer_in_place() {
        let mut view = Window::whole(48_000.0);
        let x = 200.0;
        let before = view.frame(RECT, x);
        view.zoom(RECT, x, 0.5, 48_000.0);
        assert_eq!(view.span, 24_000.0);
        assert!((view.frame(RECT, x) - before).abs() < 1e-6);
        view.zoom(RECT, x, 100.0, 48_000.0);
        assert_eq!(view, Window::whole(48_000.0), "zooming out stops at the whole file");
    }

    #[test]
    fn a_press_near_a_handle_takes_the_nearer_one() {
        assert_eq!(handle_at(100.0, 102.0, 300.0), Some(Handle::Start));
        assert_eq!(handle_at(297.0, 102.0, 300.0), Some(Handle::End));
        assert_eq!(handle_at(200.0, 102.0, 300.0), None);
        assert_eq!(handle_at(103.0, 100.0, 104.0), Some(Handle::End), "both near: the nearer");
        assert_eq!(handle_at(101.0, 100.0, 104.0), Some(Handle::Start));
        assert_eq!(handle_at(99.0, 100.0, 100.0), Some(Handle::Start), "on top of each other: by side");
        assert_eq!(handle_at(101.0, 100.0, 100.0), Some(Handle::End));
    }

    #[test]
    fn handles_snap_to_the_nearest_zero_crossing_within_reach() {
        // A sine of period 100 crosses zero every 50 frames.
        let sine = |i: usize| (std::f32::consts::TAU * i as f32 / 100.0 + 0.3).sin();
        let crossings: Vec<usize> = (1..400).filter(|&i| (sine(i - 1) < 0.0) != (sine(i) < 0.0)).collect();
        let near = crossings[2];
        assert_eq!(snap_to_zero(sine, near + 7, 20, 400), near);
        assert_eq!(snap_to_zero(sine, near - 7, 20, 400), near);
        assert_eq!(snap_to_zero(sine, near + 25, 10, 400), near + 25, "out of reach: where it was");
        assert_eq!(snap_to_zero(|_| 0.5, 30, 10, 400), 30, "no crossing at all");
        assert_eq!(snap_to_zero(|i| if i == 33 { 0.0 } else { 0.5 }, 30, 10, 400), 33, "exactly zero counts");
    }

    #[test]
    fn the_envelope_rises_holds_and_falls_and_may_play_out() {
        assert_eq!(envelope_at(0.0, 10.0, 5.0, 100.0, 0.5, false), 0.0);
        assert_eq!(envelope_at(5.0, 10.0, 5.0, 100.0, 0.0, false), 0.5);
        assert_eq!(envelope_at(12.0, 10.0, 5.0, 100.0, 0.0, false), 1.0, "holding");
        assert!((envelope_at(65.0, 10.0, 5.0, 100.0, 0.0, false) - 0.5).abs() < 1e-6, "a straight fall");
        assert!(envelope_at(65.0, 10.0, 5.0, 100.0, 1.0, false) < 0.1, "a steep one");
        assert_eq!(envelope_at(500.0, 10.0, 5.0, 100.0, 0.5, false), 0.0);
        assert_eq!(envelope_at(500.0, 10.0, 5.0, 100.0, 0.5, true), 1.0, "plays out");
        assert_eq!(stored_end(48_000.0, 48_000), u32::MAX, "to the end of the file");
        assert_eq!(stored_end(1234.7, 48_000), 1234);
        assert_eq!(seconds_text(1.234), "1.23 s");
        assert_eq!(seconds_text(75.0), "1:15.0");
    }
}
