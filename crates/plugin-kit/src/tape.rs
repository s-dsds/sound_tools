//! The tape view: the last few beats of an effect's input, newest at the right edge, on the beat
//! grid; while a slice of it is being repeated, the slice, the playhead and the repeat boundaries.

use crate::transport::SongPosition;
use dsp_kit::scope::Scope;
use ui_kit::{Align, Color, Pos, Rect, Text, Ui};

/// Beats of input shown.
pub const SHOWN_BEATS: f64 = 8.0;
/// Height of the label strips above and below the waveform.
const STRIP_H: f32 = 16.0;
/// Most repeat boundaries marked.
const MAX_MARKS: u32 = 64;

/// The slice of tape being repeated.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Slice {
    /// Tape position where the slice starts.
    pub start: f64,
    /// Frames of tape one pass covers.
    pub len: f64,
    /// Tape position being played.
    pub read_pos: f64,
    /// Frames per repeat.
    pub period: f64,
    /// 0..1 through the current repeat.
    pub phase: f32,
    /// Repeats since the slice was grabbed.
    pub pass: u32,
    /// Loudness of the repeats, 0..1.
    pub gain: f32,
    /// Tape speed, signed (1 = normal forward).
    pub speed: f32,
}

/// What the view shows.
pub struct TapeView<'a> {
    pub scope: &'a Scope,
    pub sample_rate: f64,
    /// Tempo of the beat grid.
    pub bpm: f64,
    /// Tape position of the newest frame recorded.
    pub head: u64,
    /// Where the host's song is, for bar lines that scroll with it.
    pub song: Option<SongPosition>,
    /// Seconds of tape kept; the view never spans more.
    pub seconds: f64,
    pub slice: Option<Slice>,
    /// Colour of the slice and its labels.
    pub color: Color,
}

/// Where tape positions land in a drawn view, for drawing over it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TapeMap {
    /// Tape position at the left edge.
    pub left: f64,
    /// Tape frames across the width.
    pub span: f64,
    /// The waveform's area.
    pub wave: Rect,
}

impl TapeMap {
    pub fn x(&self, position: f64) -> f32 {
        self.wave.x + ((position - self.left) / self.span) as f32 * self.wave.w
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

/// Draws the tape in `rect`, or, before any audio ran (`None`), a word about it. Returns where
/// tape positions land.
pub fn draw(ui: &mut Ui, rect: Rect, view: Option<&TapeView>) -> Option<TapeMap> {
    let t = ui.theme;
    ui.well(rect);
    let mut body = rect.inset(1.0);
    let Some(view) = view else {
        let text = Text::new(t.font, t.text_dim).align(Align::Center);
        ui.p.text_in(body, "The tape fills up as soon as audio runs through the plugin.", text);
        return None;
    };
    let top = body.take_top(STRIP_H);
    let bottom = body.take_bottom(STRIP_H);
    let wave = body;
    let sr = view.sample_rate;
    let beat = 60.0 / view.bpm * sr;
    let span = (SHOWN_BEATS * beat).min(view.seconds * sr);
    // One past the newest frame.
    let right = view.head as f64 + 1.0;
    let map = TapeMap { left: right - span, span, wave };
    let per_px = span / f64::from(wave.w.max(1.0));

    let label = Text::new(t.font_small, t.text_faint);
    ui.p.clipped(rect, |p| {
        match view.song {
            // Bar and beat lines that scroll with the music.
            Some(song) => {
                let beat_of = |position: f64| song.beat + (position - song.head as f64) / beat;
                let mut b = beat_of(map.left).ceil();
                while b <= beat_of(right) {
                    let x = map.x(song.head as f64 + (b - song.beat) * beat);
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
                    let x = map.x(right - f64::from(k) * beat);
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
            let from = map.left + i as f64 * per_px;
            column(view.scope, from, from + per_px).unwrap_or((0.0, 0.0))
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

    let Some(slice) = view.slice else { return Some(map) };
    let x0 = map.x(slice.start);
    let x1 = map.x(slice.start + slice.len).max(x0 + 2.0);
    let glow = 0.10 + 0.20 * slice.gain.clamp(0.0, 1.0);
    let lit = Rect::new(x0, wave.y, x1 - x0, wave.h);
    let visible = lit.intersect(&wave);
    if visible.w > 0.0 {
        ui.p.rect(visible, view.color.alpha(glow));
        ui.p.clipped(visible, |p| p.polygon(&shape, view.color));
        ui.p.clipped(wave, |p| {
            p.vline(x0, wave.y, wave.bottom(), view.color);
            p.vline(x1 - 1.0, wave.y, wave.bottom(), view.color);
        });
    } else if x1 < wave.x {
        let back = (right - slice.start) / beat;
        let tag = format!("\u{25c2} repeating audio from {back:.1} beats back");
        ui.p.text_in(Rect::new(wave.x + 8.0, wave.y, wave.w - 16.0, 16.0), &tag, Text::new(t.font_small, view.color));
    }

    // Where each repeat since the slice was grabbed began, at the top and bottom edges.
    let period = slice.period;
    if period / per_px >= 4.0 {
        ui.p.clipped(wave, |p| {
            for k in 0..=slice.pass.min(MAX_MARKS) {
                let x = map.x(right - f64::from(slice.phase) * period - f64::from(k) * period);
                if x < wave.x {
                    break;
                }
                p.rect(Rect::new(x.round(), wave.y, 1.0, 7.0), t.text_dim);
                p.rect(Rect::new(x.round(), wave.bottom() - 7.0, 1.0, 7.0), t.text_dim);
            }
        });
    }

    // The playhead.
    let x = map.x(slice.read_pos);
    if x >= wave.x && x <= wave.right() {
        ui.p.rect(Rect::new(x - 1.0, wave.y, 2.0, wave.h), Color::WHITE.alpha(0.92));
    }

    let ms = slice.len / sr * 1000.0;
    let info = if slice.speed.abs() < 0.005 {
        "tape stopped".to_owned()
    } else if (slice.speed - 1.0).abs() > 0.005 {
        format!("slice {ms:.0} ms \u{b7} speed {:.2}\u{d7}", slice.speed)
    } else {
        format!("slice {ms:.0} ms")
    };
    ui.p.text_in(top.inset_xy(8.0, 0.0), &info, Text::new(t.font_small, view.color).align(Align::Right));
    Some(map)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn columns_cover_what_was_recorded() {
        let scope = Scope::new(4, 64);
        for position in 0..40u64 {
            let v = if position == 10 { 0.9 } else if position % 2 == 0 { 0.1 } else { -0.1 };
            scope.write(position, v, v);
        }
        assert_eq!(column(&scope, -50.0, 0.0), None, "before the tape started");
        let (lo, hi) = column(&scope, 8.0, 12.0).unwrap();
        assert!((lo + 0.1).abs() < 1e-6 && (hi - 0.9).abs() < 1e-6, "{lo} {hi}");
        let (lo, hi) = column(&scope, 20.0, 28.0).unwrap();
        assert!((lo + 0.1).abs() < 1e-6 && (hi - 0.1).abs() < 1e-6, "{lo} {hi}");
        assert_eq!(column(&scope, 100.0, 120.0), None, "not recorded yet");
    }

    #[test]
    fn the_outline_goes_along_the_top_and_back_along_the_bottom() {
        let rect = Rect::new(10.0, 0.0, 3.0, 100.0);
        let points = outline(rect, &[(-1.0, 1.0), (0.0, 0.0), (-2.0, 2.0)]);
        assert_eq!(points.len(), 6);
        assert_eq!(points[0].x, 10.0);
        assert_eq!(points[2].x, 12.0);
        assert_eq!(points[3].x, 12.0);
        assert_eq!(points[5].x, 10.0);
        assert!(points[0].y < 10.0 && points[5].y > 90.0, "full scale reaches near the edges");
        assert_eq!(points[0].y, points[2].y, "clamped to full scale");
        let map = TapeMap { left: 1000.0, span: 500.0, wave: Rect::new(20.0, 0.0, 100.0, 10.0) };
        assert_eq!(map.x(1000.0), 20.0);
        assert_eq!(map.x(1500.0), 120.0);
    }
}
