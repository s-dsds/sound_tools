//! The filter, the envelopes and the way the pitch goes, as curves with handles.
//!
//! Times run from a fraction of a millisecond to many seconds, so the drawings do not go by the
//! clock: every stage is as wide as its parameter is far turned.

use super::controls::{bow, param_id, Axis};
use super::look;
use super::Editor;
use raver_engine::filter::{response, Kind};
use raver_engine::params::{self, env, CUTOFF, ENVS, FILTERS, RESO};
use raver_engine::shape::{EnvShape, Path};
use ui_kit::{Align, Color, MouseCursor, Pos, Rect, Text, Ui};

const ROW: f32 = 18.0;
/// Decibels at the top and the bottom of the filter's picture.
const TOP_DB: f32 = 24.0;
const FLOOR_DB: f32 = -42.0;
/// Handles are never drawn nearer to each other than this.
const APART: f32 = 13.0;
/// Points in a stage of a curve.
const POINTS: usize = 20;

fn hz_at(u: f32) -> f64 {
    20.0 * 1000f64.powf(f64::from(u))
}

fn place_of_hz(hz: f32) -> f32 {
    ((hz.max(1.0) / 20.0).log10() / 3.0).clamp(0.0, 1.0)
}

/// Where the corners of an envelope are, in pixels, and the heights of its sustain.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Corners {
    /// Start, end of attack, hold and decay, start and end of the release.
    x: [f32; 6],
    sustain: f32,
}

/// `at` are the positions (0..=1) of the envelope's parameters in table order.
fn corners(rect: Rect, at: [f32; env::LEN]) -> Corners {
    let stage = rect.w * 0.23;
    let attack = rect.x + stage * at[env::ATTACK];
    let hold = attack + stage * at[env::HOLD];
    let decay = hold + stage * at[env::DECAY];
    let up = rect.right() - stage;
    Corners { x: [rect.x, attack, hold, decay, up, up + stage * at[env::RELEASE]], sustain: rect.bottom() - rect.h * at[env::SUSTAIN] }
}

impl Corners {
    /// Where a moment of the envelope is: milliseconds since the key went down, or up.
    fn time(&self, shape: &EnvShape, ms: f32, released: bool) -> f32 {
        let [start, attack, hold, decay, up, end] = self.x;
        let part = |ms: f32, long: f32| (ms / long.max(1e-3)).clamp(0.0, 1.0);
        if released {
            return up + (end - up) * part(ms, shape.release);
        }
        let (a, h) = (shape.attack, shape.attack + shape.hold);
        if ms < a {
            start + (attack - start) * part(ms, a)
        } else if ms < h {
            attack + (hold - attack) * part(ms - a, shape.hold)
        } else {
            hold + (decay - hold) * part(ms - h, shape.decay)
        }
    }
}

/// Moves handles that would lie on each other apart, to the right.
fn apart(handles: &mut [Pos]) {
    for i in 1..handles.len() {
        while handles[..i].iter().any(|h| h.distance(handles[i]) < APART) {
            handles[i].x += 0.25 * APART;
        }
    }
}

impl Editor {
    pub(super) fn filter_card(&mut self, ui: &mut Ui, rect: Rect) {
        let color = look::FILTER;
        let mut inner = self.card(ui, rect, "Filter", color);
        let kinds = inner.take_top(ROW);
        let labels: Vec<&str> = FILTERS.to_vec();
        self.segments(ui, params::FILTER_KIND, kinds, &labels, color);
        inner.take_top(5.0);
        let sliders = inner.take_bottom(2.0 * ROW + 4.0);
        inner.take_bottom(5.0);
        self.filter_picture(ui, inner, color);
        let cell = |i: usize| sliders.row(i / 2, 2, 4.0).column(i % 2, 2, 4.0);
        self.slider(ui, params::FILTER_ENV, cell(0), "Envelope", color);
        self.slider(ui, params::FILTER_DRIVE, cell(1), "Drive", color);
        self.slider(ui, params::FILTER_KEY, cell(2), "Follows keys", color);
        self.slider(ui, params::FILTER_VEL, cell(3), "Velocity", color);
    }

    fn filter_picture(&mut self, ui: &mut Ui, well: Rect, color: Color) {
        ui.well(well);
        let t = ui.theme;
        let area = well.inset_xy(2.0, 3.0);
        let kind = Kind::ALL[(self.get(params::FILTER_KIND) as usize).min(6)];
        let (cutoff, reso) = (self.get(CUTOFF), self.get(RESO));
        let y_of = |db: f32| area.y + area.h * ((TOP_DB - db) / (TOP_DB - FLOOR_DB)).clamp(0.0, 1.0);
        for hz in [100.0, 1000.0, 10_000.0] {
            let x = area.x + area.w * place_of_hz(hz);
            ui.p.vline(x, area.y, area.bottom(), t.border.alpha(0.8));
        }
        ui.p.hline(area.x, area.right(), y_of(0.0), t.border.alpha(0.8));
        let line = |cutoff: f32| -> Vec<Pos> {
            let n = 120;
            let db = |u: f32| 20.0 * response(kind, f64::from(cutoff), reso, hz_at(u)).max(1e-5).log10() as f32;
            (0..=n).map(|i| i as f32 / n as f32).map(|u| Pos::new(area.x + area.w * u, y_of(db(u)))).collect()
        };
        let still = line(cutoff);
        look::fill_to(&mut ui.p, &still, area.bottom(), color.alpha(0.24));
        look::glow(&mut ui.p, &still, 1.8, color);
        if kind == Kind::Off {
            let style = Text::new(11.0, t.text_faint).align(Align::Center);
            ui.p.text_in(area, "Nothing is filtered", style);
            return;
        }
        // How far the envelope takes it.
        let octaves = self.get(params::FILTER_ENV);
        let far = area.x + area.w * place_of_hz(cutoff * 2f32.powf(octaves));
        let at = Pos::new(area.x + area.w * place_of_hz(cutoff), area.y + area.h * (0.82 - 0.66 * reso));
        if octaves.abs() > 0.05 {
            ui.p.line(at, Pos::new(far, at.y), 2.0, look::ENV[1].alpha(0.5));
            ui.p.circle(Pos::new(far, at.y), 2.6, look::ENV[1].alpha(0.8));
        }
        if self.playing && self.tel.voices > 0 {
            ui.p.polyline(&line(self.tel.cutoff), 1.0, Color::WHITE.alpha(0.5));
        }
        let id = param_id(CUTOFF);
        let it = self.grip(ui, id, well, Some(Axis::new(CUTOFF, area.w)), Some(Axis::new(RESO, 0.66 * area.h)));
        look::handle(&mut ui.p, at, color, it.hovered || it.held);
        let text = format!("{}   resonance {}", self.words(CUTOFF), self.words(RESO));
        ui.p.text_in(Rect::new(area.x + 6.0, area.y + 2.0, area.w - 12.0, 12.0), &text, Text::new(9.5, t.text_faint));
    }

    pub(super) fn env_card(&mut self, ui: &mut Ui, rect: Rect) {
        let n = self.env.min(ENVS - 1);
        let color = look::ENV[n];
        let mut inner = self.card(ui, rect, "Envelopes", color);
        let tabs = inner.take_top(ROW);
        for (i, name) in ["Loudness", "Filter", "Free"].iter().enumerate() {
            if look::button(ui, Ui::id_n(Ui::id("envelope"), i), tabs.column(i, 3, 2.0), name, (i == n).then_some(look::ENV[i])) {
                self.env = i;
            }
        }
        inner.take_top(5.0);
        if n == 0 {
            let row = inner.take_bottom(ROW);
            inner.take_bottom(5.0);
            self.slider(ui, params::AMP_VEL, row, "Velocity", color);
        }
        ui.well(inner);
        let area = inner.inset_xy(12.0, 12.0);
        let first = params::env(n);
        let at: [f32; env::LEN] = std::array::from_fn(|k| self.position(first + k));
        let c = corners(area, at);
        let values = params_values(self);
        let shape = EnvShape::of(&values, n);
        let y_of = |level: f32| area.bottom() - area.h * level.clamp(0.0, 1.0);
        let mut line = Vec::with_capacity(4 * POINTS);
        let mut stage = |from: f32, long: f32, released: bool| {
            for i in 0..=POINTS {
                let ms = from + long * i as f32 / POINTS as f32;
                let level = if released { shape.sustain * shape.up(ms) } else { shape.down(ms) };
                line.push(Pos::new(c.time(&shape, ms, released), y_of(level)));
            }
        };
        stage(0.0, shape.attack * 0.999, false);
        stage(shape.attack, shape.hold * 0.999, false);
        stage(shape.attack + shape.hold, shape.decay, false);
        stage(0.0, shape.release, true);
        for x in &c.x[1..] {
            ui.p.vline(*x, area.y, area.bottom(), ui.theme.border.alpha(0.7));
        }
        look::fill_to(&mut ui.p, &line, area.bottom(), color.alpha(0.24));
        look::glow(&mut ui.p, &line, 1.8, color);

        let long = area.w * 0.23;
        let mut at = [Pos::new(c.x[1], area.y), Pos::new(c.x[2], area.y), Pos::new(c.x[3], c.sustain), Pos::new(c.x[5], area.bottom())];
        apart(&mut at);
        let stages = [(env::ATTACK, None), (env::HOLD, None), (env::DECAY, Some(env::SUSTAIN)), (env::RELEASE, None)];
        for ((at, (time, level)), k) in at.iter().zip(stages).zip(0..) {
            let hit = Rect::new(at.x - 9.0, at.y - 9.0, 18.0, 18.0);
            let up = level.map(|l| Axis::new(first + l, area.h));
            let it = self.grip(ui, Ui::id_n(Ui::id("env-handle"), k), hit, Some(Axis::new(first + time, long)), up);
            look::handle(&mut ui.p, *at, color, it.hovered || it.held);
        }
        if self.playing && self.tel.ms.is_some() {
            let (ms, released) = self.tel.envs[n];
            let level = if released { shape.sustain * shape.up(ms) } else { shape.down(ms) };
            ui.p.circle(Pos::new(c.time(&shape, ms, released), y_of(level)), 3.4, Color::WHITE);
        }
    }

    /// The way the pitch goes at the start of a note and after its end.
    pub(super) fn path_card(&mut self, ui: &mut Ui, rect: Rect) {
        let color = look::PATH;
        let mut inner = self.card(ui, rect, "Pitch path", color);
        let row = inner.take_bottom(ROW);
        inner.take_bottom(5.0);
        self.slider(ui, params::PATH_CURVE, row, "Curve", color);
        ui.well(inner);
        let t = ui.theme;
        let area = inner.inset_xy(12.0, 12.0);
        let y_of = |semitones: f32| area.bottom() - area.h * bow(f64::from((semitones + 60.0) / 120.0).clamp(0.0, 1.0)) as f32;
        for (octave, name) in [(-36.0, "-3 oct"), (-12.0, "-1 oct"), (0.0, "the key"), (12.0, "+1 oct"), (36.0, "+3 oct")] {
            ui.p.hline(area.x, area.right(), y_of(octave), t.border.alpha(if octave == 0.0 { 1.0 } else { 0.6 }));
            let place = Rect::new(area.x, y_of(octave) - 12.0, area.w, 12.0);
            ui.p.text_in(place, name, Text::new(8.5, t.text_faint.alpha(0.7)).align(Align::Center));
        }
        let path = Path::of(&params_values(self));
        let long = area.w * 0.3;
        let turn = area.x + long * self.position(params::PATH_TIME);
        let back = turn + long * self.position(params::PATH_BACK);
        let up = area.right() - long;
        let end = up + long * self.position(params::PATH_FALL_TIME);
        let mut line = Vec::with_capacity(3 * POINTS + 3);
        for (from, to, start, time) in [(area.x, turn, 0.0, path.time), (turn, back, path.time, path.back)] {
            for i in 0..=POINTS {
                let u = i as f32 / POINTS as f32;
                line.push(Pos::new(from + (to - from) * u, y_of(path.down(start + time * u))));
            }
        }
        for i in 0..=POINTS {
            let u = i as f32 / POINTS as f32;
            line.push(Pos::new(up + (end - up) * u, y_of(path.up(0.0, path.fall_time * u))));
        }
        ui.p.vline(up, area.y, area.bottom(), t.border.alpha(0.8));
        look::glow(&mut ui.p, &line, 1.8, color);

        let mut at = [Pos::new(area.x, y_of(path.start)), Pos::new(turn, y_of(path.turn)), Pos::new(back, y_of(0.0)), Pos::new(end, y_of(path.fall))];
        apart(&mut at);
        let moves = [
            (None, Some(params::PATH_START)),
            (Some(params::PATH_TIME), Some(params::PATH_TURN)),
            (Some(params::PATH_BACK), None),
            (Some(params::PATH_FALL_TIME), Some(params::PATH_FALL)),
        ];
        for ((at, (time, pitch)), k) in at.iter().zip(moves).zip(0..) {
            let hit = Rect::new(at.x - 9.0, at.y - 9.0, 18.0, 18.0);
            let (across, up) = (time.map(|i| Axis::new(i, long)), pitch.map(|i| Axis::bowed(i, area.h)));
            let it = self.grip(ui, Ui::id_n(Ui::id("path-handle"), k), hit, across, up);
            look::handle(&mut ui.p, *at, color, it.hovered || it.held);
            if it.hovered && !it.held {
                ui.set_cursor(MouseCursor::Move);
            }
        }
    }
}

/// All values as the engine sees them.
pub(super) fn params_values(editor: &Editor) -> params::Values {
    crate::params::read(&editor.core.params)
}

#[cfg(test)]
mod tests {
    use super::*;

    const RECT: Rect = Rect::new(10.0, 10.0, 340.0, 100.0);

    #[test]
    fn the_longest_envelope_still_fits_and_its_corners_are_in_order() {
        for at in [[0.0; env::LEN], [1.0; env::LEN], [0.4; env::LEN]] {
            let c = corners(RECT, at);
            assert!(c.x.windows(2).all(|w| w[0] <= w[1]), "{c:?}");
            assert!(c.x[5] <= RECT.right() + 0.01 && c.sustain >= RECT.y - 0.01);
        }
    }

    #[test]
    fn moments_go_from_corner_to_corner() {
        let c = corners(RECT, [0.5; env::LEN]);
        let shape = EnvShape::of(&params::defaults(), 0);
        let ends = [0.0, shape.attack, shape.attack + shape.hold, shape.attack + shape.hold + shape.decay];
        for (ms, x) in ends.into_iter().zip(c.x) {
            assert!((c.time(&shape, ms, false) - x).abs() < 0.1, "{ms}");
        }
        assert!((c.time(&shape, 1e9, true) - c.x[5]).abs() < 0.01);
    }

    #[test]
    fn handles_can_always_be_told_apart() {
        let mut at = [Pos::new(5.0, 5.0); 4];
        apart(&mut at);
        for i in 0..4 {
            assert!(at[i + 1..].iter().all(|p| p.distance(at[i]) >= APART - 0.01));
        }
    }
}
