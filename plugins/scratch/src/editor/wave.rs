//! The sample display: overview strip, zoomable waveform, cue flags and the needle.

use super::Editor;
use crate::core::{Command, AUDITION_KEY};
use crate::doc::Cue;
use crate::params::CUE;
use scratch_engine::{Peaks, SampleData, MAX_CUES};
use ui_kit::{Align, Color, MouseCursor, Pos, Rect, Text, Ui};

/// The visible time range, in seconds.
#[derive(Clone, Copy, Debug)]
pub struct View {
    pub start: f64,
    pub span: f64,
}

impl View {
    pub fn clamp(&mut self, duration: f64) {
        let duration = duration.max(0.01);
        self.span = self.span.clamp(0.01, duration);
        self.start = self.start.clamp(0.0, duration - self.span);
    }

    pub fn x(&self, rect: Rect, seconds: f64) -> f32 {
        rect.x + ((seconds - self.start) / self.span) as f32 * rect.w
    }

    pub fn time(&self, rect: Rect, x: f32) -> f64 {
        self.start + f64::from((x - rect.x) / rect.w.max(1.0)) * self.span
    }
}

/// Fills the min/max envelope of `start..end` (seconds) into `rect`. Zoomed in far enough that the
/// peak pyramid would be blockier than the pixels, it traces the interpolated signal instead.
fn draw_wave(ui: &mut Ui, rect: Rect, data: &SampleData, peaks: &Peaks, start: f64, end: f64, color: Color) {
    let rate = data.sample_rate();
    let columns = rect.w.max(1.0) as usize;
    let per_px = (end - start) * rate / columns as f64;
    let mid = rect.y + rect.h * 0.5;
    let half = rect.h * 0.5 * 0.94;
    let raw = per_px < 2.0 * Peaks::BASE as f64;
    let thick = if raw { 0.75 } else { 0.5 };
    let mut top = Vec::with_capacity(columns * 2 + 2);
    let mut bottom = Vec::with_capacity(columns);
    for i in 0..=columns {
        let a = start * rate + per_px * i as f64;
        let [lo, hi] = if raw { data.range(a, a + per_px) } else { peaks.range(a, a + per_px.max(1.0), per_px) };
        let x = rect.x + i as f32;
        // Keep at least a hairline so silence still reads as a line.
        top.push(Pos::new(x, mid - hi.clamp(-1.0, 1.0) * half - thick));
        bottom.push(Pos::new(x, mid - lo.clamp(-1.0, 1.0) * half + thick));
    }
    top.extend(bottom.into_iter().rev());
    ui.p.polygon(&top, color);
}

const FLAG_GAP: f32 = 4.0;

/// The cue's number and the key that triggers it (empty when the key would be out of MIDI range).
fn flag_labels(index: usize, cue_base: u8) -> (String, String) {
    let key = u8::try_from(usize::from(cue_base) + index).ok().filter(|k| *k < 128).map(super::note_name);
    ((index + 1).to_string(), key.unwrap_or_default())
}

fn time_label(seconds: f64) -> String {
    let m = (seconds / 60.0).floor();
    format!("{}:{:05.2}", m as u32, seconds - m * 60.0)
}

impl Editor {
    pub(super) fn sample_area(&mut self, ui: &mut Ui, mut rect: Rect) {
        let t = ui.theme;
        let overview = rect.take_top(26.0);
        rect.take_top(6.0);
        ui.well(overview);
        ui.well(rect);

        let Some(sample) = self.sample.clone() else {
            let message = match &self.status {
                crate::core::SampleStatus::Loading(path) => format!("Loading {} ...", file_name(path)),
                crate::core::SampleStatus::Failed { path, message } => format!("{}: {}", file_name(path), message),
                _ => "Drop an audio file here, or use Load to pick one".to_owned(),
            };
            let failed = matches!(self.status, crate::core::SampleStatus::Failed { .. });
            let color = if failed { t.danger } else { t.text_dim };
            ui.p.text_in(rect, &message, Text::new(t.font, color).align(Align::Center));
            return;
        };
        let duration = sample.data.duration();
        self.view.clamp(duration);
        let telemetry = self.telemetry;
        let whole = View { start: 0.0, span: duration };

        // ---- overview: the whole file, with the visible window marked ----
        let ov = overview.inset_xy(4.0, 3.0);
        let it = ui.interact(Ui::id("overview"), overview);
        if it.held {
            self.view.start = whole.time(ov, ui.input.mouse.x) - self.view.span * 0.5;
            self.view.clamp(duration);
        }
        if it.hovered || it.held {
            ui.set_cursor(MouseCursor::EwResize);
        }
        draw_wave(ui, ov, &sample.data, &sample.peaks, 0.0, duration, t.text_faint);
        let window = Rect::new(whole.x(ov, self.view.start), overview.y + 1.0, (self.view.span / duration) as f32 * ov.w, overview.h - 2.0);
        ui.p.rrect(window, 3.0, t.text.alpha(0.10));
        ui.p.rrect_stroke(window, 3.0, 1.0, t.text.alpha(0.35));
        ui.p.vline(whole.x(ov, telemetry.position.clamp(0.0, duration)), overview.y + 2.0, overview.bottom() - 2.0, t.accent);

        // ---- main waveform ----
        let body = rect.inset_xy(1.0, 1.0);
        let view = self.view;
        let flag_h = 18.0;
        let ink = Color::hex(0x14161b);
        let (bold, regular) = (Text::new(t.font_small, ink).bold(), Text::new(t.font_small, ink));

        // Cue flags sit on top of the waveform, so they get the pointer first.
        let cue_base = Ui::id("cue");
        let mut dragged: Option<(usize, f64)> = None;
        let mut delete: Option<usize> = None;
        let mut select: Option<usize> = None;
        let mut flags = Vec::with_capacity(self.doc.cues.len());
        for (i, cue) in self.doc.cues.iter().enumerate() {
            let x = view.x(body, cue.seconds);
            let (number, key) = flag_labels(i, self.doc.settings.cue_base);
            let (number_w, key_w) = (ui.p.text_width(&number, bold), ui.p.text_width(&key, regular));
            let width = (number_w + if key.is_empty() { 0.0 } else { FLAG_GAP + key_w } + 10.0).max(22.0);
            let flag = Rect::new(x, body.y, width, flag_h);
            let visible = x >= body.x - width && x <= body.right();
            if visible {
                let it = ui.interact(Ui::id_n(cue_base, i), flag.intersect(&body));
                if it.pressed {
                    select = Some(i);
                }
                if it.held && it.from_press.x.abs() > 2.0 {
                    dragged = Some((i, view.time(body, ui.input.mouse.x).clamp(0.0, duration)));
                }
                if it.right_pressed {
                    delete = Some(i);
                }
                if it.hovered || it.held {
                    ui.set_cursor(MouseCursor::EwResize);
                }
            }
            flags.push((x, flag, visible, (number, number_w, key)));
        }

        let it = ui.interact(Ui::id("wave"), body);
        let mouse_time = view.time(body, ui.input.mouse.x).clamp(0.0, duration);
        if it.hovered && (ui.input.wheel.y != 0.0 || ui.input.wheel.x != 0.0) {
            if ui.input.shift {
                self.view.start -= f64::from(ui.input.wheel.y) * self.view.span * 0.1;
            } else {
                let factor = 0.8f64.powf(f64::from(ui.input.wheel.y));
                let anchor = f64::from((ui.input.mouse.x - body.x) / body.w);
                self.view.span = (self.view.span * factor).clamp(0.01, duration);
                self.view.start = mouse_time - anchor * self.view.span;
            }
            self.view.start -= f64::from(ui.input.wheel.x) * self.view.span * 0.1;
            self.view.clamp(duration);
        }
        if it.pressed && it.double {
            if self.doc.cues.len() < MAX_CUES {
                let index = self.doc.cues.len();
                self.core.edit(|d| d.cues.push(Cue { seconds: mouse_time, name: String::new() }));
                select = Some(index);
            }
        } else if it.pressed {
            self.core.send(Command::PlayHere { index: self.selected, seconds: mouse_time });
        }
        if it.released {
            self.core.send(Command::NoteOff(AUDITION_KEY));
        }
        if it.hovered {
            ui.set_cursor(MouseCursor::Crosshair);
            self.hint = "click: play the move here   double-click: add cue   drag flag: move   right-click flag: remove   wheel: zoom   Shift+wheel: scroll";
        }

        if let Some((i, seconds)) = dragged {
            self.core.edit(|d| {
                if let Some(cue) = d.cues.get_mut(i) {
                    cue.seconds = seconds;
                }
            });
            self.core.send(Command::SelectCue(i));
        }
        if let Some(i) = select {
            self.core.param_set(CUE, i as f64);
            self.core.send(Command::SelectCue(i));
        }
        if let Some(i) = delete.filter(|_| self.doc.cues.len() > 1) {
            self.core.edit(|d| {
                if i < d.cues.len() {
                    d.cues.remove(i);
                }
            });
            let current = self.core.params.get(CUE) as usize;
            if current >= i && current > 0 {
                self.core.param_set(CUE, (current - 1) as f64);
            }
        }

        let view = self.view;
        ui.p.clipped(body, |p| {
            // Time ruler: aim for a tick every ~90 px.
            let steps = [0.01, 0.02, 0.05, 0.1, 0.2, 0.5, 1.0, 2.0, 5.0, 10.0, 30.0, 60.0, 120.0, 300.0];
            let want = view.span / f64::from(body.w / 90.0).max(1.0);
            let step = steps.iter().copied().find(|s| *s >= want).unwrap_or(600.0);
            let mut tick = (view.start / step).ceil() * step;
            while tick < view.start + view.span {
                let x = view.x(body, tick);
                p.vline(x, body.y, body.bottom(), t.border.alpha(0.55));
                p.text(Pos::new(x + 4.0, body.bottom() - 9.0), &time_label(tick), Text::new(t.font_small, t.text_faint));
                tick += step;
            }
            p.hline(body.x, body.right(), body.y + body.h * 0.5, t.border.alpha(0.5));
        });
        let wave_rect = Rect::new(body.x, body.y + flag_h, body.w, body.h - flag_h - 14.0);
        draw_wave(ui, wave_rect, &sample.data, &sample.peaks, view.start, view.start + view.span, t.text_dim.mix(t.text, 0.25));

        let current_cue = self.core.params.get(CUE) as usize;
        ui.p.clipped(body, |p| {
            for (i, (x, flag, visible, (number, number_w, key))) in flags.iter().enumerate() {
                if !visible {
                    continue;
                }
                let selected = i == current_cue;
                let color = if selected { t.accent } else { t.text_dim };
                p.vline(*x, body.y, body.bottom(), color.alpha(if selected { 0.9 } else { 0.55 }));
                p.rrect(Rect::new(flag.x, flag.y, flag.w, flag.h - 2.0), 3.0, color);
                let key_w = if key.is_empty() { 0.0 } else { FLAG_GAP + p.text_width(key, regular) };
                let left = flag.x + (flag.w - number_w - key_w) * 0.5;
                let y = flag.y + (flag.h - 2.0) * 0.5;
                p.text(Pos::new(left, y), number, bold.align(Align::Left));
                p.text(Pos::new(left + number_w + FLAG_GAP, y), key, regular.align(Align::Left));
            }
            // The needle.
            let x = view.x(body, telemetry.position);
            if x >= body.x && x <= body.right() {
                p.rect(Rect::new(x - 1.0, body.y, 2.0, body.h), Color::WHITE.alpha(0.92));
                p.polygon(&[Pos::new(x - 5.0, body.bottom()), Pos::new(x + 5.0, body.bottom()), Pos::new(x, body.bottom() - 7.0)], Color::WHITE);
            }
        });
    }
}

pub(super) fn file_name(path: &std::path::Path) -> String {
    path.file_name().map_or_else(|| path.display().to_string(), |n| n.to_string_lossy().into_owned())
}
