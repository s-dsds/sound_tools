//! What comes and what goes, the two splits, and what each band does.

use super::{number, switch, Editor, Place, BANDS, BASS};
use finish_engine::params::*;
use finish_engine::{gain, Settings};
use ui_kit::{Align, Color, MouseCursor, Pos, Rect, Text, Ui};

/// Up and down from the middle, dB.
const RANGE: f32 = 12.0;
/// The spectrum's floor and top, dB.
const FLOOR: f32 = -78.0;
const TOP: f32 = 6.0;
const COLOURS: [Color; 3] = [Color::hex(0xff8f6b), Color::hex(0x8fd694), Color::hex(0x6ec6ff)];
const NAMES: [&str; 3] = ["Low", "Mid", "High"];
const SPLITS: [usize; 2] = [LOW_SPLIT, HIGH_SPLIT];
const LINE: f32 = 22.0;

pub fn places(card: Rect) -> Vec<Place> {
    let mut r = card.inset(8.0);
    let mut row = |lines: f32| {
        let row = r.take_top(LINE * lines);
        r.take_top(6.0);
        row
    };
    let mut head = row(1.0);
    let mut out = vec![switch(BANDS_ON, head.take_left(64.0), "Bands", BANDS)];
    head.take_left(4.0);
    for (i, (index, label)) in [(AMOUNT, "Amount"), (HOLD_RATIO, "Ratio"), (ATTACK, "Attack"), (BAND_RELEASE, "Release")].into_iter().enumerate() {
        out.push(number(index, head.column(i, 4, 4.0), label, BANDS));
    }
    // A column for each band, under its name.
    row(0.7);
    for (list, label) in
        [(HOLD_AT, "Hold At"), (LIFT_AT, "Lift At"), (LIFT, "Lift"), (BAND_GAIN, "Gain"), (WIDTH, "Width")]
    {
        let line = r.take_top(LINE);
        r.take_top(3.0);
        for band in 0..3 {
            out.push(number(list[band], line.column(band, 3, 8.0), label, COLOURS[band]));
        }
    }
    let mut last = r.take_bottom(LINE);
    out.push(switch(MONO_ON, last.take_left(90.0), "Mono Bass", BASS));
    last.take_left(4.0);
    let third = (last.w - 12.0) / 3.0;
    for (index, label, color) in [(MONO_BELOW, "Below", BASS), (LOW_SPLIT, "Low Split", COLOURS[0]), (HIGH_SPLIT, "High Split", COLOURS[2])] {
        out.push(number(index, last.take_left(third), label, color));
        last.take_left(6.0);
    }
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

pub fn split_at(plot: Rect, s: &Settings, split: usize) -> Pos {
    Pos::new(x_of(plot, s.get(SPLITS[split])), plot.bottom() - 30.0)
}

/// Where a band begins and ends.
fn span(plot: Rect, s: &Settings, band: usize) -> (f32, f32) {
    let split = |i: usize| x_of(plot, s.get(SPLITS[i]));
    (if band == 0 { plot.x } else { split(band - 1) }, if band == 2 { plot.right() } else { split(band) })
}

pub fn middle_of(plot: Rect, s: &Settings, band: usize) -> Pos {
    let (from, to) = span(plot, s, band);
    Pos::new(0.5 * (from + to), y_of(plot, s.get(BAND_GAIN[band]) as f32).clamp(plot.y + 12.0, plot.bottom() - 12.0))
}

/// What the bands together do at a frequency, dB, when each has this gain (dB). After splits of the fourth
/// order all three are in step, so their heights add up.
fn curve(s: &Settings, gains: [f64; 3], freq: f64) -> f64 {
    let under = |split: usize| 1.0 / (1.0 + (freq / s.get(split)).powi(4));
    let (low, below) = (under(LOW_SPLIT), under(HIGH_SPLIT));
    let shares = [low, (1.0 - low) * below, (1.0 - low) * (1.0 - below)];
    let whole: f64 = shares.iter().sum();
    finish_engine::db(shares.iter().zip(gains).map(|(share, g)| share * gain(g)).sum::<f64>() / whole)
}

impl Editor {
    pub(super) fn picture(&mut self, ui: &mut Ui, plot: Rect) {
        let t = ui.theme;
        let s = self.settings;
        ui.well(plot);
        for (f, label) in [(30.0, "30"), (60.0, "60"), (125.0, "125"), (250.0, "250"), (500.0, "500"), (1000.0, "1k"), (2000.0, "2k"),
            (4000.0, "4k"), (8000.0, "8k"), (16_000.0, "16k")]
        {
            let x = x_of(plot, f);
            ui.p.vline(x, plot.y + 1.0, plot.bottom() - 1.0, t.border.alpha(0.45));
            ui.p.text_in(Rect::new(x + 3.0, plot.bottom() - 15.0, 40.0, 13.0), label, Text::new(9.0, t.text_faint));
        }
        for db in [-6.0, 0.0, 6.0] {
            let y = y_of(plot, db);
            ui.p.hline(plot.x + 1.0, plot.right() - 1.0, y, t.border.alpha(if db == 0.0 { 0.9 } else { 0.35 }));
            let label = if db > 0.0 { format!("+{db:.0}") } else { format!("{db:.0}") };
            ui.p.text_in(Rect::new(plot.right() - 30.0, y - 13.0, 26.0, 12.0), &label, Text::new(9.0, t.text_faint).align(Align::Right));
        }
        self.passing(ui, plot);

        let lit = s.on(BANDS_ON);
        let set = BAND_GAIN.map(|i| s.get(i));
        let now: [f64; 3] = std::array::from_fn(|b| set[b] + f64::from(self.telemetry.moved[b]));
        let line = |gains: [f64; 3]| -> Vec<Pos> {
            let at = |i: i32| plot.x + plot.w * i as f32 / 200.0;
            (0..=200).map(|i| Pos::new(at(i), y_of(plot, curve(&s, gains, freq_at(plot, at(i))) as f32).clamp(plot.y, plot.bottom()))).collect()
        };
        let middle = y_of(plot, 0.0);
        ui.p.clipped(plot, |p| {
            for band in 0..3 {
                let (from, to) = span(plot, &s, band);
                p.clipped(Rect::new(from, plot.y, to - from, plot.h), |p| {
                    let mut fill = line(if lit { now } else { [0.0; 3] });
                    p.polyline(&fill, 2.0, if lit { COLOURS[band] } else { t.text_faint });
                    fill.insert(0, Pos::new(plot.x, middle));
                    fill.push(Pos::new(plot.right(), middle));
                    p.polygon(&fill, COLOURS[band].alpha(0.28));
                });
            }
            if lit {
                p.polyline(&line(set), 1.0, t.text_dim.alpha(0.5));
            }
        });
        for (band, name) in NAMES.iter().enumerate() {
            let (from, to) = span(plot, &s, band);
            let text = if lit { format!("{name}  {:+.1} dB", self.telemetry.moved[band]) } else { (*name).to_owned() };
            let color = if lit { COLOURS[band] } else { t.text_faint };
            ui.p.text_in(Rect::new(from, plot.y + 5.0, to - from, 14.0), &text, Text::new(t.font_small, color).align(Align::Center));
        }
        self.hover(ui, Rect::new(plot.x, plot.bottom() - 16.0, plot.w, 16.0), "Behind: what comes in as a line, what goes out filled, tilted so that a balanced mix lies level.");
        self.grips(ui, plot);
    }

    /// The splits are pulled sideways, the level of a band up and down between them.
    fn grips(&mut self, ui: &mut Ui, plot: Rect) {
        let t = ui.theme;
        let s = self.settings;
        for (split, index) in SPLITS.into_iter().enumerate() {
            let x = split_at(plot, &s, split).x;
            let spec = &PARAMS[index].spec;
            let way = plot.w * (spec.max / spec.min).log(1000.0);
            let it = self.drag(ui, Ui::id_n(Ui::id("split"), split), Rect::new(x - 7.0, plot.y, 14.0, plot.h), Some((index, way)), None);
            let lit = it.hovered || it.held;
            if lit {
                ui.set_cursor(MouseCursor::EwResize);
            }
            let color = if s.on(BANDS_ON) { t.text } else { t.text_faint };
            ui.p.vline(x, plot.y + 1.0, plot.bottom() - 1.0, color.alpha(if lit { 0.9 } else { 0.5 }));
        }
        for band in 0..3 {
            let (from, to) = span(plot, &s, band);
            let area = Rect::new(from + 7.0, plot.y + 20.0, to - from - 14.0, plot.h - 38.0);
            let it = self.drag(ui, Ui::id_n(Ui::id("level"), band), area, None, Some((BAND_GAIN[band], plot.h)));
            if it.hovered || it.held {
                ui.set_cursor(MouseCursor::NsResize);
            }
            if it.held && it.from_press.y.abs() > 3.0 && !s.on(BANDS_ON) {
                // Pulling at a band means: I want it.
                self.core.param_set(BANDS_ON, 1.0);
            }
        }
    }

    /// The spectra of both ends.
    fn passing(&mut self, ui: &mut Ui, plot: Rect) {
        const COLUMNS: usize = 160;
        let (Some(watch), Some(spectrum)) = (&self.watch, &mut self.spectrum) else { return };
        let fall = 40.0 * ui.input.dt.clamp(0.0, 0.2);
        for (end, levels) in self.levels.iter_mut().enumerate() {
            self.samples.resize(spectrum.size(), 0.0);
            watch.samples(end, &mut self.samples);
            spectrum.look(&self.samples);
            levels.resize(COLUMNS, FLOOR);
            for (i, level) in levels.iter_mut().enumerate() {
                let place = |i: f64| 20.0 * 1000f64.powf(i / (COLUMNS - 1) as f64);
                let (from, to) = (place(i as f64 - 0.5), place(i as f64 + 0.5));
                let tilt = 3.0 * (place(i as f64) / 1000.0).log2() as f32;
                let new = if from < 0.5 * watch.sample_rate() { spectrum.level(from, to) + tilt } else { FLOOR };
                *level = new.max(*level - fall).clamp(FLOOR, TOP);
            }
        }
        let line = |levels: &[f32]| -> Vec<Pos> {
            let y = |level: f32| plot.bottom() - plot.h * (level - FLOOR) / (TOP - FLOOR);
            levels.iter().enumerate().map(|(i, l)| Pos::new(plot.x + plot.w * i as f32 / (COLUMNS - 1) as f32, y(*l))).collect()
        };
        let accent = ui.theme.accent2;
        let mut fill = line(&self.levels[1]);
        fill.insert(0, Pos::new(plot.x, plot.bottom()));
        fill.push(Pos::new(plot.right(), plot.bottom()));
        ui.p.polygon_gradient(&fill, (plot.y, plot.bottom()), accent.alpha(0.45), accent.alpha(0.08));
        ui.p.polyline(&line(&self.levels[0]), 1.0, ui.theme.text_dim.alpha(0.6));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_curve_has_the_gain_of_each_band_in_its_middle() {
        let s = Settings::default();
        for (freq, want) in [(25.0, -6.0), (700.0, 3.0), (15_000.0, 1.0)] {
            assert!((curve(&s, [-6.0, 3.0, 1.0], freq) - want).abs() < 0.1, "{freq}: {}", curve(&s, [-6.0, 3.0, 1.0], freq));
        }
        assert!((20.0..20_000.0f64).contains(&freq_at(Rect::new(0.0, 0.0, 100.0, 10.0), 50.0)));
        assert!(curve(&s, [0.0; 3], 150.0).abs() < 1e-9);
    }
}
