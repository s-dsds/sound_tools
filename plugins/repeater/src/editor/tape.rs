//! The tape: the last few beats of input, newest at the right edge, with the slice being
//! repeated, the playhead and the repeat boundaries.

use super::Editor;
use repeater_engine::{Scope, TAPE_SECONDS};
use ui_kit::{Align, Color, Pos, Rect, Text, Ui};

/// Beats of input shown.
const SHOWN_BEATS: f64 = 8.0;
/// Height of the label strips above and below the waveform.
const STRIP_H: f32 = 16.0;
/// Most repeat boundaries marked.
const MAX_MARKS: u32 = 64;

const HINT: &str = "The last 8 beats of input, newest on the right. Lit: the slice being repeated, with the playhead.";

/// Maps tape positions to x.
#[derive(Clone, Copy)]
struct View {
    /// Tape position at the left edge.
    left: f64,
    /// Tape frames across the width.
    span: f64,
    rect: Rect,
}

impl View {
    fn x(&self, position: f64) -> f32 {
        self.rect.x + ((position - self.left) / self.span) as f32 * self.rect.w
    }
}

/// Min and max of the scope over tape positions `from..to`, if any of it is recorded.
fn column(scope: &Scope, from: f64, to: f64) -> Option<(f32, f32)> {
    if to <= 0.0 {
        return None;
    }
    let first = scope.bucket_of(from.max(0.0) as u64);
    let last = scope.bucket_of((to - 1.0).max(0.0) as u64).max(first);
    (first..=last).filter_map(|b| scope.get(b)).reduce(|(a, b), (lo, hi)| (a.min(lo), b.max(hi)))
}

/// The min/max outline of `columns` (one per pixel from `rect.x`), as a closed polygon.
fn outline(rect: Rect, columns: &[(f32, f32)]) -> Vec<Pos> {
    let mid = rect.y + rect.h * 0.5;
    let half = rect.h * 0.5 * 0.92;
    let mut points = Vec::with_capacity(columns.len() * 2);
    for (i, (_, hi)) in columns.iter().enumerate() {
        points.push(Pos::new(rect.x + i as f32, mid - hi.clamp(-1.0, 1.0) * half - 0.5));
    }
    for (i, (lo, _)) in columns.iter().enumerate().rev() {
        points.push(Pos::new(rect.x + i as f32, mid - lo.clamp(-1.0, 1.0) * half + 0.5));
    }
    points
}

impl Editor {
    pub(super) fn tape(&mut self, ui: &mut Ui, rect: Rect) {
        let t = ui.theme;
        ui.well(rect);
        self.hover(ui, rect, HINT);
        let mut body = rect.inset(1.0);
        let Some(tape) = self.tape.clone() else {
            let text = Text::new(t.font, t.text_dim).align(Align::Center);
            ui.p.text_in(body, "The tape fills up as soon as audio runs through the plugin.", text);
            return;
        };
        let top = body.take_top(STRIP_H);
        let bottom = body.take_bottom(STRIP_H);
        let wave = body;
        let telemetry = self.telemetry;
        let bpm = self.core.live_bpm();
        let sr = tape.sample_rate;
        let beat = 60.0 / bpm * sr;
        let span = (SHOWN_BEATS * beat).min(TAPE_SECONDS * sr);
        // One past the newest frame, as of the block the telemetry describes.
        let right = telemetry.head as f64 + 1.0;
        let view = View { left: right - span, span, rect: wave };
        let per_px = span / f64::from(wave.w.max(1.0));

        let label = Text::new(t.font_small, t.text_faint);
        ui.p.clipped(rect, |p| {
            match self.song {
                // Bar and beat lines that scroll with the music.
                Some(song) => {
                    let beat_of = |position: f64| song.beat + (position - song.head as f64) / beat;
                    let mut b = beat_of(view.left).ceil();
                    while b <= beat_of(right) {
                        let x = view.x(song.head as f64 + (b - song.beat) * beat);
                        let bar = b.rem_euclid(4.0) == 0.0;
                        p.vline(x, wave.y, wave.bottom(), t.border.alpha(if bar { 1.0 } else { 0.45 }));
                        if bar {
                            p.text(Pos::new(x + 4.0, bottom.y + bottom.h * 0.5), &format!("bar {}", (b / 4.0).floor() + 1.0), label);
                        }
                        b += 1.0;
                    }
                }
                // Without a song position, a ruler of beats ago.
                None => {
                    for k in 1..SHOWN_BEATS as u32 {
                        let x = view.x(right - f64::from(k) * beat);
                        p.vline(x, wave.y, wave.bottom(), t.border.alpha(if k % 4 == 0 { 0.8 } else { 0.35 }));
                        p.text(Pos::new(x, bottom.y + bottom.h * 0.5), &format!("\u{2212}{k}"), label.align(Align::Center));
                    }
                }
            }
            p.hline(wave.x, wave.right(), wave.y + wave.h * 0.5, t.border.alpha(0.5));
        });
        ui.p.text_in(bottom.inset_xy(8.0, 0.0), "now", label.align(Align::Right));

        // The waveform, dim; the slice is drawn over it, lit.
        let columns: Vec<(f32, f32)> = (0..wave.w.max(1.0) as usize)
            .map(|i| {
                let from = view.left + i as f64 * per_px;
                column(&tape.scope, from, from + per_px).unwrap_or((0.0, 0.0))
            })
            .collect();
        let shape = outline(wave, &columns);
        ui.p.polygon(&shape, t.text_dim.mix(t.well, 0.35));

        let mut caption = top.inset_xy(8.0, 0.0);
        let seconds = span / sr;
        let what = format!("last {:.0} beats \u{b7} {seconds:.1} s", span / beat);
        let title = caption.take_left(36.0);
        ui.p.text_in(title, "TAPE", Text::new(t.font_small, t.text_faint).bold());
        ui.p.text_in(caption, &what, label);

        if !telemetry.active {
            return;
        }
        let start = telemetry.window_start;
        let x0 = view.x(start);
        let x1 = view.x(start + telemetry.window_len).max(x0 + 2.0);
        let glow = 0.10 + 0.20 * telemetry.gain.clamp(0.0, 1.0);
        let slice = Rect::new(x0, wave.y, x1 - x0, wave.h);
        let visible = slice.intersect(&wave);
        if visible.w > 0.0 {
            ui.p.rect(visible, t.accent.alpha(glow));
            ui.p.clipped(visible, |p| p.polygon(&shape, t.accent));
            ui.p.clipped(wave, |p| {
                p.vline(x0, wave.y, wave.bottom(), t.accent);
                p.vline(x1 - 1.0, wave.y, wave.bottom(), t.accent);
            });
        } else if x1 < wave.x {
            let back = (right - start) / beat;
            let tag = format!("\u{25c2} repeating audio from {back:.1} beats back");
            ui.p.text_in(Rect::new(wave.x + 8.0, wave.y, wave.w - 16.0, 16.0), &tag, Text::new(t.font_small, t.accent));
        }

        // Where each repeat since the slice was grabbed began, at the top and bottom edges.
        let period = telemetry.period;
        if period / per_px >= 4.0 {
            ui.p.clipped(wave, |p| {
                for k in 0..=telemetry.pass.min(MAX_MARKS) {
                    let x = view.x(right - f64::from(telemetry.phase) * period - f64::from(k) * period);
                    if x < wave.x {
                        break;
                    }
                    p.rect(Rect::new(x.round(), wave.y, 1.0, 7.0), t.text_dim);
                    p.rect(Rect::new(x.round(), wave.bottom() - 7.0, 1.0, 7.0), t.text_dim);
                }
            });
        }

        // The playhead.
        let x = view.x(telemetry.read_pos);
        if x >= wave.x && x <= wave.right() {
            ui.p.rect(Rect::new(x - 1.0, wave.y, 2.0, wave.h), Color::WHITE.alpha(0.92));
        }

        let ms = telemetry.window_len / sr * 1000.0;
        let info = if telemetry.speed.abs() < 0.005 {
            "tape stopped".to_owned()
        } else if (telemetry.speed - 1.0).abs() > 0.005 {
            format!("slice {ms:.0} ms \u{b7} speed {:.2}\u{d7}", telemetry.speed)
        } else {
            format!("slice {ms:.0} ms")
        };
        ui.p.text_in(top.inset_xy(8.0, 0.0), &info, Text::new(t.font_small, t.accent).align(Align::Right));
    }
}
