//! A drive stage: its equaliser as the curve it is, and a wave bent by its drive. Both are dragged.

use super::chain::ROW;
use super::controls::{param_id, Axis};
use super::look;
use super::Editor;
use dsp_kit::clip::Curve;
use stomp_engine::filter::{response, Kind};
use stomp_engine::params::{self, stage, CURVES, SCREAM_GAIN, SCREAM_PLACE, SCREAM_Q, SCREAM_TO};
use stomp_engine::Cut;
use ui_kit::{Align, Color, Pos, Rect, Text, Ui};

/// Decibels from the middle of an equaliser's picture to its edge.
const REACH: f32 = 26.0;

pub(crate) struct Parts {
    pub equaliser: Rect,
    /// Handles of the low cut and the high cut.
    cuts: Rect,
    q: Rect,
    curves: Rect,
    wave: Rect,
}

pub(crate) fn parts(card: Rect) -> Parts {
    let mut rest = card.inset_xy(8.0, 6.0);
    rest.take_top(18.0);
    let mut next = |h: f32| {
        let part = rest.take_top(h);
        rest.take_top(4.0);
        part
    };
    let (equaliser, cuts, q, curves) = (next(86.0), next(13.0), next(ROW), next(ROW));
    Parts { equaliser, cuts, q, curves, wave: rest }
}

fn hz_at(u: f32) -> f64 {
    20.0 * 1000f64.powf(f64::from(u))
}

fn place_of(hz: f32) -> f32 {
    ((hz.max(1.0) / 20.0).log10() / 3.0).clamp(0.0, 1.0)
}

impl Editor {
    pub(super) fn stage_card(&mut self, ui: &mut Ui, rect: Rect, n: usize) {
        let color = look::STAGES[n];
        let base = params::stage(n);
        self.link(ui, rect, &format!("Stage {}", n + 1), color, Cut::Stage(n as u8));
        let on = self.is_on(base + stage::ON);
        let switch = Rect::new(rect.right() - 80.0, rect.y + 5.0, 34.0, 16.0);
        self.switch(ui, base + stage::ON, switch, if on { "On" } else { "Off" }, color);
        let p = parts(rect);
        let shade = if on { color } else { ui.theme.text_faint };
        self.equaliser(ui, p.equaliser, n, shade);
        self.cuts(ui, p.cuts, base, shade);
        self.slider(ui, base + stage::BELL_Q, p.q, "Bell width", shade);
        self.segments(ui, base + stage::CURVE, p.curves, &CURVES, shade);
        let curve = Curve::ALL[(self.get(base + stage::CURVE) as usize).min(3)];
        self.bent(ui, p.wave, base + stage::DRIVE, curve, shade);
    }

    fn equaliser(&mut self, ui: &mut Ui, well: Rect, n: usize, color: Color) {
        let base = params::stage(n);
        ui.well(well);
        let t = ui.theme;
        let area = well.inset_xy(2.0, 3.0);
        let y_of = |db: f32| area.center().y - 0.5 * area.h * (db / REACH).clamp(-1.0, 1.0);
        for hz in [100.0, 1000.0, 10_000.0] {
            ui.p.vline(area.x + area.w * place_of(hz), area.y, area.bottom(), t.border.alpha(0.8));
        }
        ui.p.hline(area.x, area.right(), y_of(0.0), t.border.alpha(0.8));
        let of = |i: usize| f64::from(self.get(base + i));
        let q = std::f64::consts::FRAC_1_SQRT_2;
        let bell = Kind::Bell { q: of(stage::BELL_Q), db: of(stage::BELL_GAIN) };
        let (low, at, high) = (of(stage::LOW_CUT), of(stage::BELL_FREQ), of(stage::HIGH_CUT));
        let line = |f: &dyn Fn(f64) -> f64| -> Vec<Pos> {
            let db = |u: f32| 20.0 * f(hz_at(u)).max(1e-5).log10() as f32;
            (0..=110).map(|i| i as f32 / 110.0).map(|u| Pos::new(area.x + area.w * u, y_of(db(u)))).collect()
        };
        let whole = line(&|hz| response(Kind::LowCut { q }, low, hz) * response(bell, at, hz) * response(Kind::HighCut { q }, high, hz));
        look::fill_to(&mut ui.p, &whole, area.bottom(), color.alpha(0.22));
        // The scream goes in before this stage: where it is just now, or where it ends.
        if n == 1 + (self.get(SCREAM_PLACE) as usize).min(1) && self.get(SCREAM_GAIN) > 0.0 {
            let hz = if self.playing && self.tel.scream > 0.0 { self.tel.scream } else { self.get(SCREAM_TO) };
            let moving = Kind::Bell { q: f64::from(self.get(SCREAM_Q)), db: f64::from(self.get(SCREAM_GAIN)) };
            let line = line(&|at| response(moving, f64::from(hz), at));
            ui.p.polyline(&line, 1.2, look::SCREAM.alpha(0.8));
        }
        let (freq, gain) = (base + stage::BELL_FREQ, base + stage::BELL_GAIN);
        let up = Axis::new(gain, 0.5 * area.h * 42.0 / REACH);
        let it = self.grip(ui, param_id(freq), well, Some(Axis::new(freq, area.w * place_of(8000.0) - area.w * place_of(60.0))), Some(up));
        look::glow(&mut ui.p, &whole, if it.hovered || it.held { 2.0 } else { 1.6 }, color);
        let handle = Pos::new(area.x + area.w * place_of(self.get(freq)), y_of(self.get(gain)));
        look::handle(&mut ui.p, handle, color, it.hovered || it.held);
        let text = format!("{}  {}", self.words(freq), self.words(gain));
        ui.p.text_in(Rect::new(area.x + 4.0, area.bottom() - 12.0, area.w - 8.0, 11.0), &text, Text::new(9.0, t.text_faint));
    }

    /// The two cuts as a bar between them: its left half drags the low cut, its right half the high cut.
    fn cuts(&mut self, ui: &mut Ui, rect: Rect, base: usize, color: Color) {
        ui.well(rect);
        let (low, high) = (base + stage::LOW_CUT, base + stage::HIGH_CUT);
        let x = |hz: f32| rect.x + 2.0 + (rect.w - 4.0) * place_of(hz);
        let (a, b) = (x(self.get(low)), x(self.get(high)));
        ui.p.rrect(Rect::new(a, rect.y + 2.0, (b - a).max(2.0), rect.h - 4.0), 3.0, color.alpha(0.3));
        for (n, index) in [low, high].into_iter().enumerate() {
            let half = rect.column(n, 2, 0.0);
            let it = self.grip(ui, param_id(index), half, Some(Axis::new(index, 0.8 * rect.w)), None);
            let at = if n == 0 { a } else { b };
            ui.p.rect(Rect::new(at - 1.0, rect.y + 1.0, 2.0, rect.h - 2.0), if it.hovered || it.held { Color::WHITE } else { color });
            let style = Text::new(9.0, ui.theme.text).align(if n == 0 { Align::Left } else { Align::Right });
            let words = self.words(index);
            ui.p.text_in(half.inset_xy(12.0, 0.0), &words, style);
        }
    }

    /// Two turns of a sine and what a drive makes of them; up drives harder.
    pub(super) fn bent(&mut self, ui: &mut Ui, well: Rect, drive: usize, curve: Curve, color: Color) {
        ui.well(well);
        let it = self.grip(ui, param_id(drive), well, None, Some(Axis::new(drive, 140.0)));
        let gain = f64::from(10f32.powf(self.get(drive) / 20.0));
        let area = well.inset_xy(3.0, 5.0);
        let c = area.center();
        ui.p.hline(area.x, area.right(), c.y, ui.theme.border);
        let wave = |f: &dyn Fn(f64) -> f64| -> Vec<Pos> {
            let at = |u: f32| f((std::f64::consts::TAU * 2.0 * f64::from(u)).sin()) as f32;
            (0..=240).map(|i| i as f32 / 240.0).map(|u| Pos::new(area.x + area.w * u, c.y - 0.38 * area.h * at(u))).collect()
        };
        ui.p.polyline(&wave(&|x| x), 1.0, ui.theme.text_faint.alpha(0.6));
        look::glow(&mut ui.p, &wave(&|x| curve.bend(gain * x)), if it.hovered || it.held { 2.0 } else { 1.5 }, color);
        let text = format!("Drive {}", self.words(drive));
        ui.p.text_in(Rect::new(well.x + 5.0, well.bottom() - 13.0, well.w - 10.0, 12.0), &text, Text::new(9.5, ui.theme.text_dim));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_place_in_the_picture_and_its_frequency_agree() {
        for hz in [20.0, 60.0, 1000.0, 8000.0, 20_000.0] {
            assert!((hz_at(place_of(hz)) / f64::from(hz) - 1.0).abs() < 1e-4, "{hz}");
        }
    }
}
