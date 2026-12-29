//! The way of the sound over the whole width: the noise as the band it fills, the tone and the sub as
//! lines, from the formulas the engine itself uses.

use super::controls::Axis;
use super::look;
use super::Editor;
use crate::params;
use sweep_engine::params::{CURVE, NOISE_HIGH_TO, NOISE_LEVEL, TONE_LEVEL};
use sweep_engine::picture::{direction, draw, seconds, Point};
use ui_kit::{Color, Pos, Rect, Text, Ui};

/// The key the tone is drawn at until another is played.
const KEY: u8 = 60;

const LINES: [(f32, &str); 3] = [(100.0, "100 Hz"), (1000.0, "1 kHz"), (10_000.0, "10 kHz")];

/// From 20 Hz to 20 kHz, 0..=1.
fn place_of(hz: f32) -> f32 {
    ((hz.max(1.0) / 20.0).log10() / 3.0).clamp(0.0, 1.0)
}

impl Editor {
    pub(super) fn way_card(&mut self, ui: &mut Ui, rect: Rect) {
        ui.well(rect);
        let t = ui.theme;
        let area = rect.inset_xy(6.0, 8.0);
        let values = params::read(&self.core.params);
        let bpm = self.core.transport.bpm();
        let timed = direction(&values).is_timed();
        let points = draw(&values, bpm, area.w as usize / 2 + 1);
        let x = |i: usize| area.x + area.w * i as f32 / (points.len() - 1) as f32;
        let y = |hz: f32| area.bottom() - area.h * place_of(hz);
        for (hz, _) in LINES {
            ui.p.hline(area.x, area.right(), y(hz), t.border.alpha(0.6));
        }
        // Beats, or seconds; as many lines as there is room for.
        let all = if timed { seconds(&values, bpm) * bpm / 60.0 } else { seconds(&values, bpm) };
        let step = [0.25, 1.0, 4.0, 16.0].into_iter().find(|s| all / s <= 16.0).unwrap_or(16.0);
        for n in 1..(all / step).ceil() as usize {
            let at = area.x + area.w * (n as f64 * step / all) as f32;
            ui.p.vline(at, area.y, area.bottom(), t.border.alpha(0.6));
            let label = format!("{}{}", n as f64 * step, if timed { "" } else { " s" });
            ui.p.text(Pos::new(at + 3.0, area.bottom() - 2.0), &label, Text::new(9.0, t.text_faint));
        }
        let across = Axis::new(CURVE, 0.5 * area.w);
        let it = self.grip(ui, Ui::id("way"), rect, Some(across), Some(Axis::new(NOISE_HIGH_TO, area.h)));
        // Loudness as light, 40 dB of it.
        let light = |level: f32| (1.0 + 20.0 * level.max(1e-6).log10() / 40.0).clamp(0.0, 1.0);
        let mut strip = |low: &dyn Fn(&Point) -> f32, high: &dyn Fn(&Point) -> f32, level: &dyn Fn(&Point) -> f32, color: Color| {
            for (i, pair) in points.windows(2).enumerate() {
                let (top, bottom) = (y(high(&pair[0])), y(low(&pair[0])));
                if bottom > top {
                    ui.p.rect(Rect::new(x(i), top, x(i + 1) - x(i), bottom - top), color.alpha(0.6 * light(level(&pair[0]))));
                }
            }
        };
        strip(&|_| 45.0, &|p| if p.body > 0.0 { p.body } else { 1.0 }, &|p| p.body_level, look::IMPACT);
        let noise = self.get(NOISE_LEVEL);
        if noise > 0.0 {
            strip(&|p| p.low, &|p| p.high, &|p| noise * p.level, look::NOISE);
        }
        let hz = 440.0 * 2f32.powf((f32::from(self.tel.key.filter(|_| self.playing).unwrap_or(KEY)) - 69.0) / 12.0);
        let width = if it.hovered { 2.0 } else { 1.5 };
        if self.get(TONE_LEVEL) > 0.0 {
            let line: Vec<Pos> = points.iter().enumerate().map(|(i, p)| Pos::new(x(i), y(hz * 2f32.powf(p.tone / 12.0)))).collect();
            look::glow(&mut ui.p, &line, width, look::TONE);
        }
        let sub: Vec<Pos> =
            points.iter().enumerate().filter(|(_, p)| p.sub_level > 1e-3).map(|(i, p)| Pos::new(x(i), y(p.sub))).collect();
        if sub.len() > 1 {
            look::glow(&mut ui.p, &sub, width, look::OUT);
        }
        for (hz, name) in LINES {
            ui.p.text(Pos::new(area.x + 2.0, y(hz) - 3.0), name, Text::new(9.0, t.text_dim));
        }
        if self.playing {
            ui.p.vline(area.x + area.w * self.tel.progress, rect.y + 2.0, rect.bottom() - 2.0, t.text);
        }
    }
}
