//! What the pickup makes of a swing: one touch soft, one hard, and the overtones of the hard one.
//!
//! The same shapes the engine works with ([`tine::field`], [`reed::capacitance`], the places of the string
//! pickups), for a tine, reed or string that swings as a plain sine. While something plays, the bright line
//! is for the swing it has right now.

use super::look;
use super::{Editor, MIDDLE, MODEL};
use keys_engine::params::{reed as reed_p, strings as strings_p, tine as tine_p, REED, STRINGS, TINE};
use keys_engine::{reed, strings, tine};
use std::f64::consts::{PI, TAU};
use ui_kit::{Align, Pos, Rect, Text, Ui};

/// Points of a cycle.
const POINTS: usize = 128;
const PARTIALS: usize = 12;
/// A soft and a hard blow: how far tine and reed swing at the middle of the keyboard, in mm.
const SWINGS: [[f64; 2]; 2] = [[0.3, 1.6], [0.2, 1.1]];

/// What is heard of a string of `partials` with one or two pickups: how much of each.
fn string_partials(setting: usize) -> [f64; PARTIALS] {
    let at = strings::pickups(MIDDLE);
    let mix = match setting {
        0 => [1.0, 0.0],
        1 => [0.0, 1.0],
        2 => [0.6, 0.6],
        _ => [0.8, -0.8],
    };
    std::array::from_fn(|n| {
        let n = (n + 1) as f64;
        mix.iter().zip(at).map(|(m, p)| m * (PI * n * p).sin()).sum::<f64>() / n.sqrt()
    })
}

/// One cycle of the voltage of something that moves the signal as `of` says of its place.
fn cycle(of: impl Fn(f64) -> f64, rest: f64, swing: f64) -> [f64; POINTS] {
    let step = TAU / POINTS as f64;
    let at = |i: f64| of(rest + swing * (i * step).sin());
    std::array::from_fn(|i| (at(i as f64 + 0.5) - at(i as f64 - 0.5)) / step)
}

/// How strong each partial of a cycle is.
fn partials(wave: &[f64; POINTS]) -> [f64; PARTIALS] {
    std::array::from_fn(|n| {
        let (mut re, mut im) = (0.0, 0.0);
        for (i, v) in wave.iter().enumerate() {
            let (s, c) = (TAU * (n + 1) as f64 * i as f64 / POINTS as f64).sin_cos();
            re += v * c;
            im += v * s;
        }
        2.0 * f64::hypot(re, im) / POINTS as f64
    })
}

impl Editor {
    /// The cycles at a soft and at a hard touch and the partials of the hard one.
    fn heard(&self) -> ([[f64; POINTS]; 2], [f64; PARTIALS]) {
        let model = self.get(MODEL) as usize;
        if model >= 2 {
            let parts = string_partials(self.get(STRINGS.at(strings_p::PICKUP)) as usize);
            let wave = |bright: f64| {
                std::array::from_fn(|i| {
                    let at = TAU * i as f64 / POINTS as f64;
                    parts.iter().enumerate().map(|(n, a)| a * ((n + 1) as f64 * at).sin() * (-(n as f64) / bright).exp()).sum()
                })
            };
            return ([wave(1.5), wave(9.0)], parts);
        }
        let [soft, hard] = SWINGS[model];
        let hard = if self.playing { f64::from(self.tel.swing).clamp(0.02, 4.0) } else { hard };
        let both = if model == 0 {
            let gap = tine::gap(MIDDLE, self.get(TINE.at(tine_p::GAP)));
            let rest = tine::rest(MIDDLE, self.get(TINE.at(tine_p::HEIGHT)));
            [soft, hard].map(|swing| cycle(|y| tine::field(y, gap).powi(2), rest, swing))
        } else {
            let gap = reed::gap(MIDDLE, self.get(REED.at(reed_p::GAP)));
            let rest = reed::rest(MIDDLE, self.get(REED.at(reed_p::HEIGHT)));
            let hard = if self.playing { hard } else { hard * reed::bark(self.get(REED.at(reed_p::DRIVE)), 1.0) };
            [soft, hard].map(|swing| cycle(|y| reed::capacitance(y, gap, MIDDLE), rest, swing))
        };
        (both, partials(&both[1]))
    }

    pub(super) fn hear(&mut self, ui: &mut Ui, area: Rect) {
        let t = ui.theme;
        ui.panel(area);
        let mut inner = area.inset_xy(12.0, 10.0);
        let what = ["What the magnet hears", "What the plate feels", "What the pickups hear"][(self.get(MODEL) as usize).min(2)];
        ui.p.text_in(inner.take_top(16.0), what, Text::new(12.5, t.text).bold());
        inner.take_top(8.0);
        let ([soft, hard], parts) = self.heard();
        let plot = inner.take_top(158.0);
        ui.well(plot);
        let field = plot.inset_xy(8.0, 12.0);
        ui.p.hline(field.x, field.right(), field.center().y, t.border);
        for (wave, color, width) in [(&soft, t.text_faint, 1.4), (&hard, look::VOLT, 2.0)] {
            let most = wave.iter().fold(1e-9, |m: f64, v| m.max(v.abs()));
            let line: Vec<Pos> = (0..=2 * POINTS)
                .map(|i| {
                    let v = wave[i % POINTS] / most;
                    Pos::new(field.x + field.w * i as f32 / (2 * POINTS) as f32, field.center().y - 0.5 * field.h * v as f32)
                })
                .collect();
            if width > 1.5 {
                look::glow_line(&mut ui.p, &line, width, color);
            } else {
                ui.p.polyline(&line, width, color);
            }
        }
        let mut legend = inner.take_top(18.0);
        ui.p.text_in(legend.take_left(0.5 * legend.w), "soft touch", Text::new(10.0, t.text_dim));
        ui.p.text_in(legend, if self.playing { "now" } else { "hard touch" }, Text::new(10.0, look::VOLT).align(Align::Right));
        self.hover(ui, plot, "Two cycles at the pickup, a soft touch and a hard one. The more they differ, the more the touch changes the tone.");
        inner.take_top(4.0);
        let names = inner.take_bottom(14.0);
        let most = parts.iter().fold(1e-9, |m: f64, v| m.max(v.abs()));
        for (n, part) in parts.iter().enumerate() {
            let column = inner.column(n, PARTIALS, 4.0);
            ui.p.rrect(column, 2.0, t.well);
            let db = 20.0 * (part.abs() / most).max(1e-6).log10();
            let full = (1.0 + db as f32 / 48.0).clamp(0.02, 1.0) * column.h;
            ui.p.rrect(Rect::new(column.x, column.bottom() - full, column.w, full), 2.0, look::VOLT.mix(t.accent, n as f32 / 11.0));
            ui.p.text_in(names.column(n, PARTIALS, 4.0), &(n + 1).to_string(), Text::new(9.0, t.text_faint).align(Align::Center));
        }
        self.hover(ui, inner, "The note itself (1), its octave (2) and the overtones above, after the pickup.");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tine_level_with_the_magnet_sings_the_octave_and_a_near_one_has_more_overtones() {
        let heard = |gap: f64, height: f64| {
            let (gap, rest) = (tine::gap(MIDDLE, gap), tine::rest(MIDDLE, height));
            partials(&cycle(|y| tine::field(y, gap).powi(2), rest, 1.6))
        };
        let level = heard(0.5, 0.0);
        assert!(level[1] > 20.0 * level[0], "{level:?}");
        let aside = heard(0.5, 0.6);
        assert!(aside[0] > aside[1], "{aside:?}");
        let high = |p: [f64; PARTIALS]| p[4..].iter().sum::<f64>() / p[0];
        assert!(high(heard(0.0, 0.6)) > 2.0 * high(heard(1.0, 0.6)));
    }

    #[test]
    fn two_string_pickups_against_each_other_lose_much_of_the_note_itself_and_gain_above() {
        let [with, against] = [2, 3].map(string_partials);
        assert!(against[0].abs() < 0.8 * with[0].abs(), "{against:?} {with:?}");
        let rich = |p: [f64; PARTIALS]| p[4..].iter().map(|v| v.abs()).sum::<f64>() / p[0].abs();
        assert!(rich(against) > 1.3 * rich(with), "{} {}", rich(against), rich(with));
    }
}
