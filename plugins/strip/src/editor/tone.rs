//! What passes, and the curve over it: the two filters at the edges, the four bands and the tamer.

use super::{place, Editor, Place, Way, ROW, TONE};
use dsp_kit::spec::Shape;
use strip_engine::dynbell::bell;
use strip_engine::eq::{band_curve, BANDS};
use strip_engine::input::edge_curves;
use strip_engine::params::*;
use strip_engine::Settings;
use ui_kit::{Align, Color, MouseCursor, Pos, Rect, Text, Ui};

/// Up and down from the middle, dB: the range of the gains.
const RANGE: f32 = 18.0;
/// The spectrum's floor, dB.
const FLOOR: f32 = -78.0;
const NAMES: [&str; 4] = ["L", "1", "2", "H"];
const COLOURS: [Color; 4] = [Color::hex(0xff8f6b), Color::hex(0xffc857), Color::hex(0x8fd694), Color::hex(0x6ec6ff)];
const TAMER: Color = Color::hex(0xff7ac0);
/// The filters' slope and frequency.
const EDGES: [(usize, usize); 2] = [(HP_SLOPE, HP_FREQ), (LP_SLOPE, LP_FREQ)];

pub fn plot(area: Rect) -> Rect {
    let mut r = area;
    r.take_bottom(2.0 * ROW + 12.0);
    r
}

pub fn places(area: Rect, band: usize) -> Vec<Place> {
    let mut rows = area;
    let tamer = rows.take_bottom(ROW);
    rows.take_bottom(4.0);
    let mut row = rows.take_bottom(ROW);
    let first = BANDS[band].1;
    let color = COLOURS[band];
    let mut out = Vec::new();
    let mut add = |w: f32, gap: f32, index, way, label, color| {
        out.push(place(index, way, row.take_left(w), label, color));
        row.take_left(gap);
    };
    add(62.0, 4.0, IN_ON, Way::Switch, "Input", TONE);
    add(122.0, 4.0, IN_GAIN, Way::Number, "Gain", TONE);
    add(58.0, 4.0, IN_FLIP, Way::Switch, "Flip", TONE);
    add(76.0, 4.0, HP_SLOPE, Way::Choice, "HP", TONE);
    add(76.0, 4.0, LP_SLOPE, Way::Choice, "LP", TONE);
    add(118.0, 18.0, RESONANCE, Way::Number, "Peak", TONE);
    add(42.0, 4.0, EQ_ON, Way::Switch, "EQ", TONE);
    add(116.0, 4.0, first, Way::Number, "Freq", color);
    add(112.0, 4.0, first + 1, Way::Number, "Gain", color);
    add(area.w - 832.0, 0.0, first + 2, Way::Number, "Width", color);
    let mut row = tamer;
    out.push(place(TAMER_ON, Way::Switch, row.take_left(62.0), "Tamer", TAMER));
    row.take_left(4.0);
    let numbers = [
        (TAMER_FREQ, "Freq"), (TAMER_WIDTH, "Width"), (TAMER_THRESHOLD, "Threshold"), (TAMER_RANGE, "Range"), (TAMER_ATTACK, "Attack"),
        (TAMER_RELEASE, "Release"),
    ];
    for (i, (index, label)) in numbers.into_iter().enumerate() {
        out.push(place(index, Way::Number, row.column(i, numbers.len(), 4.0), label, TAMER));
    }
    // The filters' frequencies are pulled at the curve; their numbers stand at the picture's corners.
    let mut top = plot(area).inset_xy(10.0, 8.0);
    let mut top = top.take_top(20.0);
    out.push(place(HP_FREQ, Way::Number, top.take_left(112.0), "High-pass", TONE));
    out.push(place(LP_FREQ, Way::Number, top.take_right(122.0), "Low-pass", TONE));
    out
}

fn x_of(plot: Rect, freq: f64) -> f32 {
    plot.x + plot.w * (freq / 20.0).log(1000.0) as f32
}

fn freq_at(plot: Rect, x: f32) -> f64 {
    20.0 * 1000f64.powf(f64::from((x - plot.x) / plot.w))
}

fn y_of(plot: Rect, db: f32) -> f32 {
    plot.y + plot.h * (0.5 - 0.5 * db / RANGE)
}

pub fn band_at(plot: Rect, s: &Settings, band: usize) -> Pos {
    let first = BANDS[band].1;
    Pos::new(x_of(plot, s.get(first)), y_of(plot, s.get(first + 1) as f32))
}

pub fn tamer_at(plot: Rect, s: &Settings) -> Pos {
    Pos::new(x_of(plot, s.get(TAMER_FREQ)), y_of(plot, s.get(TAMER_RANGE) as f32))
}

pub fn edge_at(plot: Rect, s: &Settings, edge: usize) -> Pos {
    let (slope, freq) = EDGES[edge];
    let peak = if s.get(slope) > 0.0 { s.get(RESONANCE) as f32 * 14.0 } else { -14.0 };
    Pos::new(x_of(plot, s.get(freq)), y_of(plot, peak))
}

/// What filters and equaliser do at a frequency, dB.
fn curve(s: &Settings, freq: f64, rate: f64) -> f64 {
    let edges = [true, false].into_iter().flat_map(|high_pass| edge_curves(s, high_pass)).map(|c| c.db_at(freq, rate));
    let bands = (0..4).map(|b| band_curve(s, b).db_at(freq, rate));
    let (input, eq) = (if s.on(IN_ON) { edges.sum() } else { 0.0 }, if s.on(EQ_ON) { bands.sum() } else { 0.0 });
    input + eq
}

impl Editor {
    pub(super) fn tone(&mut self, ui: &mut Ui, area: Rect) {
        let t = ui.theme;
        let plot = plot(area);
        let s = self.settings;
        let rate = self.watch.as_ref().map_or(48_000.0, |w| w.sample_rate());
        ui.well(plot);

        for (f, label) in [(30.0, "30"), (60.0, "60"), (125.0, "125"), (250.0, "250"), (500.0, "500"), (1000.0, "1k"), (2000.0, "2k"),
            (4000.0, "4k"), (8000.0, "8k"), (16_000.0, "16k")]
        {
            let x = x_of(plot, f);
            ui.p.vline(x, plot.y + 1.0, plot.bottom() - 1.0, t.border.alpha(0.45));
            ui.p.text_in(Rect::new(x + 3.0, plot.bottom() - 15.0, 40.0, 13.0), label, Text::new(9.0, t.text_faint));
        }
        for db in [-12.0, -6.0, 0.0, 6.0, 12.0] {
            let y = y_of(plot, db);
            ui.p.hline(plot.x + 1.0, plot.right() - 1.0, y, t.border.alpha(if db == 0.0 { 0.9 } else { 0.35 }));
            let label = if db > 0.0 { format!("+{db:.0}") } else { format!("{db:.0}") };
            ui.p.text_in(Rect::new(plot.right() - 30.0, y - 13.0, 26.0, 12.0), &label, Text::new(9.0, t.text_faint).align(Align::Right));
        }

        self.passing(ui, plot, rate);

        // The curve, and what it takes or gives as a tint.
        let lit = s.on(IN_ON) || s.on(EQ_ON);
        let points: Vec<Pos> = (0..=240)
            .map(|i| {
                let x = plot.x + plot.w * i as f32 / 240.0;
                let db = curve(&s, freq_at(plot, x).min(0.495 * rate), rate) as f32;
                Pos::new(x, y_of(plot, db).clamp(plot.y, plot.bottom()))
            })
            .collect();
        let middle = y_of(plot, 0.0);
        ui.p.clipped(plot, |p| {
            let mut fill = vec![Pos::new(plot.x, middle)];
            fill.extend(&points);
            fill.push(Pos::new(plot.right(), middle));
            p.polygon(&fill, TONE.alpha(if lit { 0.10 } else { 0.03 }));
            p.polyline(&points, 2.0, if lit { TONE } else { t.text_faint });
        });

        if s.on(TAMER_ON) {
            self.taming(ui, plot, rate);
        }
        self.points(ui, plot);
        self.tamer_grip(ui, plot);
        self.hover(ui, Rect::new(plot.x, plot.bottom() - 16.0, plot.w, 16.0), "What comes out, tilted so that a balanced mix lies level.");
    }

    /// The spectrum of what comes out.
    fn passing(&mut self, ui: &mut Ui, plot: Rect, rate: f64) {
        const COLUMNS: usize = 160;
        let (Some(watch), Some(spectrum)) = (&self.watch, &mut self.spectrum) else { return };
        self.samples.resize(spectrum.size(), 0.0);
        watch.samples(&mut self.samples);
        spectrum.look(&self.samples);
        self.levels.resize(COLUMNS, FLOOR);
        let fall = 40.0 * ui.input.dt.clamp(0.0, 0.2);
        for (i, level) in self.levels.iter_mut().enumerate() {
            let place = |i: f64| 20.0 * 1000f64.powf(i / (COLUMNS - 1) as f64);
            let (from, to) = (place(i as f64 - 0.5), place(i as f64 + 0.5));
            let tilt = 3.0 * (place(i as f64) / 1000.0).log2() as f32;
            let new = if from < 0.5 * rate { spectrum.level(from, to) + tilt } else { FLOOR };
            *level = new.max(*level - fall).clamp(FLOOR, 6.0);
        }
        let mut fill = vec![Pos::new(plot.x, plot.bottom())];
        fill.extend(self.levels.iter().enumerate().map(|(i, level)| {
            let x = plot.x + plot.w * i as f32 / (COLUMNS - 1) as f32;
            Pos::new(x, plot.bottom() - plot.h * (level - FLOOR) / (6.0 - FLOOR))
        }));
        fill.push(Pos::new(plot.right(), plot.bottom()));
        let accent = ui.theme.accent2;
        ui.p.polygon_gradient(&fill, (plot.y, plot.bottom()), accent.alpha(0.5), accent.alpha(0.08));
    }

    /// The tamer's bell as far as it may go, and as it is now.
    fn taming(&mut self, ui: &mut Ui, plot: Rect, rate: f64) {
        let most = bell(&self.settings);
        let line = |gain: f64| -> Vec<Pos> {
            let curve = strip_engine::filter::Curve { gain, ..most };
            let at = |i: usize| plot.x + plot.w * i as f32 / 240.0;
            (0..=240).map(|i| Pos::new(at(i), y_of(plot, curve.db_at(freq_at(plot, at(i)).min(0.495 * rate), rate) as f32))).collect()
        };
        let now = line(f64::from(self.telemetry.tamer_gain));
        ui.p.polyline(&line(most.gain), 1.0, TAMER.alpha(0.5));
        ui.p.polygon(&now, TAMER.alpha(0.35));
        ui.p.polyline(&now, 1.5, TAMER);
    }

    fn tamer_grip(&mut self, ui: &mut Ui, plot: Rect) {
        let on = self.settings.on(TAMER_ON);
        let at = tamer_at(plot, &self.settings);
        let grip = Rect::new(at.x - 11.0, at.y - 11.0, 22.0, 22.0);
        let spec = |i: usize| &PARAMS[i].spec;
        // As wide and as high as the parameters' ranges are in the picture.
        let wide = x_of(plot, f64::from(spec(TAMER_FREQ).max)) - x_of(plot, f64::from(spec(TAMER_FREQ).min));
        let high = plot.h * (spec(TAMER_RANGE).max - spec(TAMER_RANGE).min) / (2.0 * RANGE);
        let it = self.drag(ui, Ui::id("tamer"), grip, Some((TAMER_FREQ, wide)), Some((TAMER_RANGE, high)));
        self.wheel(ui, it.hovered && !it.held, TAMER_WIDTH);
        if it.held && !on && it.from_press.x.abs() + it.from_press.y.abs() > 3.0 {
            self.core.param_set(TAMER_ON, 1.0);
        }
        let lit = it.hovered || it.held;
        if lit {
            self.hint.push_str("   Wheel: width.");
            ui.set_cursor(MouseCursor::Move);
        }
        let color = if on { TAMER } else { ui.theme.text_faint };
        // A diamond: it moves by itself, unlike the round ones.
        let d = if lit { 11.0 } else { 9.0 };
        let corners = [Pos::new(at.x, at.y - d), Pos::new(at.x + d, at.y), Pos::new(at.x, at.y + d), Pos::new(at.x - d, at.y)];
        ui.p.polygon(&corners, color.alpha(if on || lit { 1.0 } else { 0.6 }));
        let style = Text::new(9.0, Color::hex(0x14161b)).bold().align(Align::Center);
        ui.p.text_in(Rect::new(at.x - 8.0, at.y - 8.0, 16.0, 16.0), "T", style);
    }

    fn points(&mut self, ui: &mut Ui, plot: Rect) {
        let t = ui.theme;
        // The one last touched is on top: asked first, drawn last.
        let order: Vec<usize> = std::iter::once(self.band).chain((0..4).filter(|b| *b != self.band)).collect();
        let mut looks = [(false, false); 4];
        for band in order.iter().copied() {
            let at = band_at(plot, &self.settings, band);
            let first = BANDS[band].1;
            let grip = Rect::new(at.x - 13.0, at.y - 13.0, 26.0, 26.0);
            let it = self.drag(ui, Ui::id_n(Ui::id("band"), band), grip, Some((first, plot.w)), Some((first + 1, plot.h)));
            self.wheel(ui, it.hovered && !it.held, first + 2);
            if it.pressed || it.hovered && ui.input.wheel.y != 0.0 {
                self.band = band;
            }
            if it.pressed && !self.settings.on(EQ_ON) {
                self.core.param_set(EQ_ON, 1.0);
            }
            if it.hovered || it.held {
                self.hint.push_str("   Wheel: width.");
                ui.set_cursor(MouseCursor::Move);
            }
            looks[band] = (it.hovered || it.held, band == self.band);
        }
        for band in order.into_iter().rev() {
            let at = band_at(plot, &self.settings, band);
            let (lit, chosen) = looks[band];
            let color = if self.settings.on(EQ_ON) { COLOURS[band] } else { t.text_faint };
            ui.p.circle(at, if lit { 11.0 } else { 9.0 }, color.alpha(if chosen { 1.0 } else { 0.75 }));
            if chosen {
                ui.p.circle_stroke(at, 13.0, 1.5, color.alpha(0.7));
            }
            let style = Text::new(10.0, Color::hex(0x14161b)).bold().align(Align::Center);
            ui.p.text_in(Rect::new(at.x - 9.0, at.y - 9.0, 18.0, 18.0), NAMES[band], style);
        }
        for (edge, (slope, freq)) in EDGES.into_iter().enumerate() {
            let at = edge_at(plot, &self.settings, edge);
            let grip = Rect::new(at.x - 12.0, at.y - 12.0, 24.0, 24.0);
            let on = self.settings.get(slope) > 0.0;
            let up = on.then_some((RESONANCE, plot.h * 14.0 / (2.0 * RANGE)));
            let it = self.drag(ui, Ui::id_n(Ui::id("edge"), edge), grip, Some((freq, plot.w)), up);
            if it.held && !on && it.from_press.x.abs() > 3.0 {
                // Pulling at a filter that is off means: I want it.
                self.core.param_set(slope, 2.0);
            }
            let lit = it.hovered || it.held;
            if lit {
                ui.set_cursor(MouseCursor::Move);
            }
            let color = if on && self.settings.on(IN_ON) { TONE } else { t.text_faint };
            let d = if lit { 9.0 } else { 7.0 } * if edge == 0 { 1.0 } else { -1.0 };
            // A wedge that points into the band.
            let wedge = [Pos::new(at.x - d, at.y - d.abs()), Pos::new(at.x + d, at.y), Pos::new(at.x - d, at.y + d.abs())];
            ui.p.polygon(&wedge, color);
        }
        debug_assert!(matches!(PARAMS[HP_FREQ].spec.shape, Shape::Log { .. }), "the drag is as wide as the picture");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_point_stands_on_its_frequency_and_the_drag_keeps_it_under_the_pointer() {
        let plot = Rect::new(10.0, 20.0, 900.0, 300.0);
        for f in [20.0, 100.0, 1000.0, 20_000.0] {
            assert!((freq_at(plot, x_of(plot, f)) / f - 1.0).abs() < 1e-4);
        }
        let s = Settings::default().with(MID1_FREQ, 1000.0).with(MID1_GAIN, 9.0);
        let at = band_at(plot, &s, 1);
        // A drag moves a parameter through its range over the width and the height of the picture.
        let spec = |i: usize| &PARAMS[i].spec;
        assert!((spec(MID1_FREQ).to_normalized(1000.0) * plot.w + plot.x - at.x).abs() < 0.1);
        assert!((plot.bottom() - spec(MID1_GAIN).to_normalized(9.0) * plot.h - at.y).abs() < 0.1);
        assert!((curve(&s, 1000.0, 48_000.0) - 9.0).abs() < 0.01);
        assert!(curve(&s.with(EQ_ON, 0.0), 1000.0, 48_000.0).abs() < 1e-9);
    }
}
