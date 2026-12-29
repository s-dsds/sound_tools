//! What comes after the filter: the distortion as the curve it bends the wave with, and the
//! ensemble as its moving copies.

use super::controls::{param_id, Axis};
use super::look;
use super::Editor;
use raver_engine::drive::Kind;
use raver_engine::params;
use ui_kit::{Align, Pos, Rect, Text, Ui};

const ROW: f32 = 18.0;

impl Editor {
    pub(super) fn dist_card(&mut self, ui: &mut Ui, rect: Rect) {
        let color = look::DIST;
        let mut inner = self.card(ui, rect, "Distortion", color);
        let kinds = inner.take_top(ROW);
        self.segments(ui, params::DIST, kinds, &["Off", "Clip", "Fold", "Tube"], color);
        inner.take_top(5.0);
        let foot = inner.take_bottom(3.0 * ROW + 8.0);
        inner.take_bottom(5.0);

        ui.well(inner);
        let t = ui.theme;
        let up = Axis::new(params::DIST_DRIVE, 0.9 * inner.h);
        let it = self.grip(ui, param_id(params::DIST_DRIVE), inner, Some(Axis::new(params::DIST_TONE, inner.w)), Some(up));
        let kind = Kind::ALL[(self.get(params::DIST) as usize).min(3)];
        let gain = f64::from(10f32.powf(self.get(params::DIST_DRIVE) / 20.0));
        let area = inner.inset_xy(4.0, 6.0);
        let c = area.center();
        ui.p.hline(area.x, area.right(), c.y, t.border);
        ui.p.vline(c.x, area.y, area.bottom(), t.border);
        // A quiet turn of a sine before, and what becomes of it.
        let points = 240;
        let wave = |f: &dyn Fn(f64) -> f64| -> Vec<Pos> {
            let at = |u: f64| f((std::f64::consts::TAU * 2.0 * u).sin()) as f32;
            (0..=points).map(|i| i as f32 / points as f32).map(|u| Pos::new(area.x + area.w * u, c.y - 0.36 * area.h * at(f64::from(u)))).collect()
        };
        ui.p.polyline(&wave(&|x| 0.8 * x), 1.0, t.text_faint.alpha(0.6));
        if kind != Kind::Off {
            let mix = f64::from(self.get(params::DIST_MIX));
            let bent = wave(&|x| mix * kind.bend(0.4 * gain * x) + (1.0 - mix) * 0.4 * x);
            look::glow(&mut ui.p, &bent, if it.hovered || it.held { 2.0 } else { 1.6 }, color);
        }
        let text = format!("{}   tone {}", self.words(params::DIST_DRIVE), self.words(params::DIST_TONE));
        ui.p.text_in(Rect::new(inner.x + 6.0, inner.bottom() - 14.0, inner.w - 12.0, 12.0), &text, Text::new(9.5, t.text_faint));
        let half = |row: usize, column: usize| foot.row(row, 3, 4.0).column(column, 2, 4.0);
        self.slider(ui, params::DIST_MIX, half(0, 0), "Mix", color);
        self.segments(ui, params::DIST_QUALITY, half(0, 1), &params::QUALITIES, color);
        self.segments(ui, params::DIST_PLACE, foot.row(1, 3, 4.0), &["Each note", "Together"], color);
        self.slider(ui, params::LOW_CUT, half(2, 0), "Low cut", look::FILTER);
        self.slider(ui, params::AIR, half(2, 1), "Air", look::FILTER);
    }

    pub(super) fn ensemble_card(&mut self, ui: &mut Ui, rect: Rect) {
        let color = look::ENSEMBLE;
        let mut inner = self.card(ui, rect, "Ensemble", color);
        let kinds = inner.take_top(ROW);
        self.segments(ui, params::ENSEMBLE_KIND, kinds, &["Off", "Slow", "Fast", "Three"], color);
        inner.take_top(5.0);
        let foot = inner.take_bottom(ROW);
        inner.take_bottom(5.0);

        ui.well(inner);
        let (speed, depth) = (params::ENSEMBLE_SPEED, params::ENSEMBLE_DEPTH);
        let it = self.grip(ui, param_id(speed), inner, Some(Axis::new(speed, inner.w)), Some(Axis::new(depth, 0.8 * inner.h)));
        let kind = self.get(params::ENSEMBLE_KIND) as usize;
        let lines = [0, 2, 2, 3][kind.min(3)];
        let mut area = inner.inset_xy(2.0, 6.0);
        if lines > 0 {
            // Room for the numbers under it.
            area.take_bottom(8.0);
        }
        let turns = 0.6 + 3.0 * self.position(speed) + if kind == 2 { 1.5 } else { 0.0 };
        let points = 100;
        for n in 0..lines.max(1) {
            let mid = area.y + area.h * (n as f32 + 0.5) / lines.max(1) as f32;
            let swing = if lines == 0 { 0.0 } else { 0.42 * area.h * self.get(depth) / 1.4 };
            let line: Vec<Pos> = (0..=points)
                .map(|i| i as f32 / points as f32)
                .map(|u| {
                    let a = std::f32::consts::TAU * (u * turns + n as f32 / lines.max(1) as f32);
                    let quick = if kind == 3 { 0.18 * (6.0 * a).sin() } else { 0.0 };
                    Pos::new(area.x + area.w * u, mid + swing * (a.sin() + quick))
                })
                .collect();
            let shade = if lines == 0 { ui.theme.text_faint.alpha(0.5) } else { color.alpha(1.0 - 0.22 * n as f32) };
            ui.p.clipped(inner.inset(1.0), |p| p.polyline(&line, if it.hovered || it.held { 2.0 } else { 1.5 }, shade));
        }
        if lines > 0 {
            let text = format!("deep {}   fast {}", self.words(depth), self.words(speed));
            ui.p.text_in(Rect::new(inner.x, inner.bottom() - 14.0, inner.w, 12.0), &text, Text::new(9.0, ui.theme.text_faint).align(Align::Center));
        }
        self.slider(ui, params::ENSEMBLE_MIX, foot, "Mix", color);
    }
}
