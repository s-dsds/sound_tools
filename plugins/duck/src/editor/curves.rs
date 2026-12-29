//! The picture: how both bands go down and come back, to be pulled into shape at their points, over the last
//! second of the key and of the music as they passed.

use super::{Editor, HIGH_COLOR, LOW_COLOR};
use duck_engine::curve::closed_at;
use duck_engine::params::*;
use duck_engine::watch::PER_SECOND;
use duck_engine::Settings;
use plugin_kit::Edit;
use ui_kit::{Align, Color, MouseCursor, Pos, Rect, Text, Ui};

const COLORS: [Color; 2] = [LOW_COLOR, HIGH_COLOR];
/// The ends of the scale of lengths that is shown, in milliseconds and in beats.
const SPANS: [&[f64]; 2] = [&[50.0, 100.0, 200.0, 400.0, 800.0, 1500.0], &[0.25, 0.5, 1.0, 2.0, 4.0, 8.0]];
/// Levels of the past, dB.
const QUIET: f32 = -48.0;
/// Half the side of the square in which a point is grabbed.
const REACH: f32 = 9.0;

/// Where one pulls at a band.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Point {
    /// Depth upwards, the fall sideways.
    Bottom,
    /// How long it stays.
    Stay,
    /// The bend of the way back, upwards.
    Bend,
    /// How long it takes to come back.
    Back,
}

pub const POINTS: [Point; 4] = [Point::Bottom, Point::Stay, Point::Back, Point::Bend];

/// The picture's scales.
#[derive(Clone, Copy, Debug)]
pub struct Scale {
    pub rect: Rect,
    /// Milliseconds or beats from the left edge to the right.
    span: f64,
    beats: bool,
    /// Beats in a millisecond.
    per_ms: f64,
}

/// Depths in dB, the first few drawn larger than the last.
fn height(depth: f64) -> f32 {
    (depth / SILENT).clamp(0.0, 1.0).sqrt() as f32
}

impl Scale {
    pub fn new(rect: Rect, s: &Settings, tempo: f64) -> Self {
        let mut scale = Self { rect, span: 1.0, beats: s.in_beats(), per_ms: tempo / 60_000.0 };
        let longest = (0..2).map(|b| scale.fall(s) + scale.stay(s, b) + scale.back(s, b)).fold(0.0, f64::max);
        let spans = SPANS[usize::from(scale.beats)];
        scale.span = spans.iter().copied().find(|span| longest * 1.04 <= *span).unwrap_or(spans[spans.len() - 1]);
        scale
    }

    fn fall(&self, s: &Settings) -> f64 {
        s.get(FALL) * if self.beats { self.per_ms } else { 1.0 }
    }

    fn stay(&self, s: &Settings, band: usize) -> f64 {
        s.get(self.stay_index(band))
    }

    fn back(&self, s: &Settings, band: usize) -> f64 {
        s.get(self.back_index(band))
    }

    fn stay_index(&self, band: usize) -> usize {
        if self.beats { BANDS[band].stay_beats } else { BANDS[band].stay }
    }

    fn back_index(&self, band: usize) -> usize {
        if self.beats { BANDS[band].back_beats } else { BANDS[band].back }
    }

    fn x(&self, t: f64) -> f32 {
        self.rect.x + self.rect.w * (t / self.span) as f32
    }

    fn y(&self, depth: f64) -> f32 {
        self.rect.y + 6.0 + (self.rect.h - 12.0) * height(depth)
    }

    /// How deep the band is `t` after the beginning, dB.
    fn depth_at(&self, s: &Settings, band: usize, t: f64) -> f64 {
        let b = BANDS[band];
        let closed = closed_at(t, self.fall(s), self.stay(s, band), self.back(s, band), s.get(b.bend));
        -20.0 * (1.0 - closed * (1.0 - s.floor(band))).max(1e-3).log10()
    }

    pub fn point(&self, s: &Settings, band: usize, point: Point) -> Pos {
        let (fall, stay, back) = (self.fall(s), self.stay(s, band), self.back(s, band));
        let low = self.y(s.get(BANDS[band].depth));
        match point {
            Point::Bottom => Pos::new(self.x(fall), low),
            // Never on top of the one before it.
            Point::Stay => Pos::new(self.x(fall + stay).max(self.x(fall) + 2.0 * REACH), low),
            Point::Bend => {
                let t = fall + stay + 0.5 * back;
                Pos::new(self.x(t), self.y(self.depth_at(s, band, t)))
            }
            Point::Back => Pos::new(self.x(fall + stay + back), self.y(0.0)),
        }
    }

    /// The parameters behind a point: sideways, upwards.
    fn indices(&self, band: usize, point: Point) -> [Option<usize>; 2] {
        let b = BANDS[band];
        match point {
            Point::Bottom => [Some(FALL), Some(b.depth)],
            Point::Stay => [Some(self.stay_index(band)), None],
            Point::Bend => [None, Some(b.bend)],
            Point::Back => [Some(self.back_index(band)), None],
        }
    }

    /// What the parameters are when the point is pulled to `to`; `from` is where it was, and `bend` what the bend was.
    fn values(&self, s: &Settings, band: usize, point: Point, from: Pos, to: Pos, bend: f64) -> [f64; 2] {
        let t = f64::from((to.x - self.rect.x) / self.rect.w) * self.span;
        let depth = f64::from(((to.y - self.rect.y - 6.0) / (self.rect.h - 12.0)).clamp(0.0, 1.0)).powi(2) * SILENT;
        match point {
            Point::Bottom => [t / if self.beats { self.per_ms } else { 1.0 }, depth],
            Point::Stay => [t - self.fall(s), 0.0],
            // Pulled down it comes back late.
            Point::Bend => [0.0, bend + f64::from((to.y - from.y) / self.rect.h) * 3.0],
            Point::Back => [t - self.fall(s) - self.stay(s, band), 0.0],
        }
    }
}

/// A pull at a point: where the point was when it began, the scale of then, and the bend.
#[derive(Clone, Copy, Debug)]
pub struct Pull {
    from: Pos,
    bend: f64,
    scale: Scale,
}

impl Editor {
    pub(super) fn scale(&self, rect: Rect) -> Scale {
        // While one pulls, the picture does not change its scale.
        self.pull.map_or_else(|| Scale::new(rect, &self.settings, f64::from(self.telemetry.tempo)), |p| p.scale)
    }

    pub(super) fn curves(&mut self, ui: &mut Ui, whole: Rect) {
        ui.well(whole);
        let rect = whole.inset_xy(8.0, 1.0);
        let scale = self.scale(rect);
        self.past(ui, rect);
        self.lines(ui, &scale);
        let bands = if self.settings.on(SPLIT_ON) { 2 } else { 1 };
        self.draw_bands(ui, &scale, bands);
        for band in 0..bands {
            for (k, point) in POINTS.into_iter().enumerate() {
                self.pull_at(ui, &scale, band, point, Ui::id_n(Ui::id("point"), 8 * band + k));
            }
        }
    }

    /// The last second of the key and of the music.
    fn past(&self, ui: &mut Ui, r: Rect) {
        let Some(watch) = &self.watch else { return };
        let t = ui.theme;
        let count = PER_SECOND as u64;
        let past = watch.past();
        let x = |i: u64| r.right() - r.w * (past - i) as f32 / count as f32;
        let y = |v: f32| r.bottom() - 0.8 * r.h * ((20.0 * v.max(1e-6).log10() - QUIET) / -QUIET).clamp(0.0, 1.0);
        let (mut key, mut music) = (vec![], vec![]);
        for i in past.saturating_sub(count)..past {
            let Some(m) = watch.moment(i) else { continue };
            key.push(Pos::new(x(i), y(m.key)));
            music.push(Pos::new(x(i), y(m.input)));
        }
        if key.len() < 2 {
            return;
        }
        for (mut line, color) in [(music, t.accent2.alpha(0.16)), (key, t.text.alpha(0.12))] {
            let ends = [line[0].x, line[line.len() - 1].x];
            line.insert(0, Pos::new(ends[0], r.bottom()));
            line.push(Pos::new(ends[1], r.bottom()));
            ui.p.polygon(&line, color);
        }
    }

    fn lines(&self, ui: &mut Ui, scale: &Scale) {
        let (t, r) = (ui.theme, scale.rect);
        for depth in [0.0, 3.0, 6.0, 12.0, 24.0, 40.0] {
            ui.p.hline(r.x, r.right(), scale.y(depth), t.border.alpha(if depth == 0.0 { 0.9 } else { 0.4 }));
            let text = if depth == 0.0 { "0 dB".to_owned() } else { format!("-{depth:.0}") };
            let place = Rect::new(r.right() - 40.0, scale.y(depth) + 1.0, 38.0, 11.0);
            ui.p.text_in(place, &text, Text::new(9.0, t.text_faint).align(Align::Right));
        }
        for i in 1..4 {
            let at = scale.span * f64::from(i) / 4.0;
            ui.p.vline(scale.x(at), r.y, r.bottom(), t.border.alpha(0.4));
            let text = if scale.beats { format!("{at} beats") } else { format!("{at:.0} ms") };
            ui.p.text_in(Rect::new(scale.x(at) + 4.0, r.bottom() - 14.0, 70.0, 11.0), &text, Text::new(9.0, t.text_faint));
        }
    }

    fn draw_bands(&self, ui: &mut Ui, scale: &Scale, bands: usize) {
        let (s, r) = (&self.settings, scale.rect);
        for band in (0..bands).rev() {
            let mut line: Vec<Pos> = (0..=360)
                .map(|i| {
                    // Close together at the left, where the way down is.
                    let t = scale.span * (f64::from(i) / 360.0).powi(2);
                    Pos::new(scale.x(t), scale.y(scale.depth_at(s, band, t)))
                })
                .collect();
            ui.p.polyline(&line, 2.0, COLORS[band]);
            line.push(Pos::new(r.right(), scale.y(0.0)));
            line.insert(0, Pos::new(r.x, scale.y(0.0)));
            ui.p.polygon(&line, COLORS[band].alpha(0.10));
        }
    }

    fn pull_at(&mut self, ui: &mut Ui, scale: &Scale, band: usize, point: Point, id: u64) {
        let at = scale.point(&self.settings, band, point);
        let it = ui.interact(id, Rect::new(at.x - REACH, at.y - REACH, 2.0 * REACH, 2.0 * REACH));
        let indices = scale.indices(band, point);
        let used = indices.into_iter().flatten();
        if it.pressed {
            self.pull = Some(Pull { from: at, bend: self.settings.get(BANDS[band].bend), scale: *scale });
            used.clone().for_each(|i| self.core.param_edit(i, Edit::Begin));
            if it.double {
                used.clone().for_each(|i| self.core.param_edit(i, Edit::Value(self.core.params.def(i).default)));
            }
        } else if let Some(pull) = self.pull.filter(|_| it.held && it.delta != Pos::default()) {
            let values = pull.scale.values(&self.settings, band, point, pull.from, pull.from + it.from_press, pull.bend);
            for (index, value) in indices.into_iter().zip(values) {
                if let Some(index) = index {
                    let def = self.core.params.def(index);
                    self.core.param_edit(index, Edit::Value(value.clamp(def.min, def.max)));
                }
            }
        }
        if it.released {
            used.clone().for_each(|i| self.core.param_edit(i, Edit::End));
            self.pull = None;
        }
        let lit = it.hovered || it.held;
        let size = if lit { 6.5 } else { 5.0 };
        if point == Point::Bend {
            ui.p.circle_stroke(at, size, 2.0, COLORS[band]);
        } else {
            ui.p.circle(at, size, COLORS[band]);
        }
        if lit {
            let told: Vec<String> = used
                .map(|i| format!("{}: {}", PARAMS[i].spec.name, self.core.params.def(i).text(self.core.params.get(i))))
                .collect();
            self.hint = told.join("   ");
            ui.set_cursor(MouseCursor::Move);
        }
    }
}
