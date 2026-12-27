//! The sound as the converter sees it: the input as a line, what the machine makes of it as steps. The
//! picture is the control: up for more drive, sideways for wider steps, the ladder at its edge for bits.

use super::look::{self, Pull};
use super::Editor;
use crate::params;
use grit_engine::quant::Quantiser;
use grit_engine::settings::from_db;
use grit_engine::PICTURE;
use ui_kit::{Align, Color, MouseCursor, Pos, Rect, Text, Ui};

const HINT: &str = "The input as a line, the machine's steps over it. Drag up for drive, sideways for the rate. Double-click: back to the machine's own.";
const BITS_HINT: &str = "Drag up for more bits, down for fewer. The marks are the values the converter has. Double-click: the machine's own.";
pub const LADDER: f32 = 58.0;
/// Frames shown.
const SHOWN: usize = 150;

/// Where the picture begins: at the first upward crossing of zero, so that it stands still.
fn begin(dry: &[f32]) -> usize {
    let last = dry.len().saturating_sub(SHOWN + 1);
    (1..last).find(|&n| dry[n - 1] < 0.0 && dry[n] >= 0.0).unwrap_or(0)
}

impl Editor {
    pub(super) fn wave(&mut self, ui: &mut Ui, rect: Rect, color: Color) {
        let t = ui.theme;
        let s = self.core.settings();
        let mut area = rect;
        let ladder = area.take_right(LADDER);
        let rate = Pull { index: params::RATE, reach: -420.0, snap: 0.0 };
        let drive = Pull { index: params::DRIVE, reach: 260.0, snap: 0.5 };
        let (lit, way) = self.pull(ui, Ui::id("wave"), area, [Some(rate), Some(drive)]);
        if lit {
            ui.set_cursor(match way {
                Some(0) => MouseCursor::EwResize,
                Some(_) => MouseCursor::NsResize,
                None => MouseCursor::Move,
            });
        }
        self.hover(ui, area, HINT);
        ui.well(rect);

        let middle = area.center().y;
        let half = area.h * 0.5 - 18.0;
        // Full scale, where the converter ends.
        for y in [middle - half, middle + half] {
            ui.p.hline(area.x + 1.0, area.right(), y, t.border);
        }
        ui.p.hline(area.x + 1.0, area.right(), middle, t.border.alpha(0.5));

        let gain = from_db(s.drive) as f32;
        // The steps as they are in the converter: without the level, which comes after.
        let from = begin(&self.moment.dry);
        let x = |n: f32| area.x + 1.0 + n / SHOWN as f32 * (area.w - 1.0);
        let y = |v: f32| middle - v.clamp(-1.22, 1.22) * half;
        let end = (from + SHOWN + 1).min(PICTURE);
        let dry: Vec<Pos> = (from..end).map(|n| Pos::new(x((n - from) as f32), y(self.moment.dry[n] * gain))).collect();
        let mut steps: Vec<Pos> = Vec::with_capacity(2 * SHOWN);
        for n in from..end {
            let here = Pos::new(x((n - from) as f32), y(self.moment.steps[n]));
            if let Some(last) = steps.last().copied().filter(|last| last.y != here.y) {
                steps.push(Pos::new(here.x, last.y));
            }
            steps.push(here);
        }
        ui.p.clipped(area.inset(1.0), |p| {
            let mut ground = vec![Pos::new(area.x, middle)];
            ground.extend(&steps);
            ground.push(Pos::new(area.right(), middle));
            p.polygon(&ground, color.alpha(0.13));
            p.polyline(&dry, 1.2, t.text_dim.alpha(0.75));
            p.polyline(&steps, 1.8, color);
        });

        let small = Text::new(t.font_small, t.text_faint);
        let top = Rect::new(area.x + 10.0, area.y + 1.0, area.w - 20.0, 16.0);
        ui.p.text_in(top, if self.telemetry.clipped { "converter full" } else { "" }, Text::new(t.font_small, t.danger));
        let foot = Rect::new(top.x, area.bottom() - 17.0, top.w, 16.0);
        ui.p.text_in(foot, &format!("drive {}", params::DEFS[params::DRIVE].text(s.drive)), Text { color: if way == Some(1) { t.text } else { t.text_dim }, ..small });
        let own = if s.rate.is_some() { "" } else { ", its own rate" };
        let pace = format!("{} samples a second{own}", look::hertz(s.taken_rate()).replace(" Hz", "").replace(" kHz", " thousand"));
        ui.p.text_in(foot, &pace, Text { color: if way == Some(0) { t.text } else { t.text_dim }, ..small }.align(Align::Right));
        self.ladder(ui, ladder, (middle, half), color);
    }

    /// The values the converter has, as far as they can be told apart, and how many bits that takes.
    fn ladder(&mut self, ui: &mut Ui, rect: Rect, (middle, half): (f32, f32), color: Color) {
        let t = ui.theme;
        let s = self.core.settings();
        let bits = s.bits_used();
        let it = ui.interact(Ui::id("ladder"), rect);
        if it.pressed {
            self.ladder_from = bits as f32;
            if it.double {
                self.core.param_set(params::BITS, 0.0);
            }
        }
        if it.held && it.delta.y != 0.0 {
            let to = (self.ladder_from - it.from_press.y / 14.0).round().clamp(4.0, 16.0) as u32;
            if to != bits {
                self.core.param_set(params::BITS, f64::from(to - 3));
            }
        } else if it.hovered && ui.input.wheel.y != 0.0 {
            let to = (bits as f32 + ui.input.wheel.y.signum()).clamp(4.0, 16.0);
            self.core.param_set(params::BITS, f64::from(to - 3.0));
        }
        let lit = it.hovered || it.held;
        if lit {
            ui.set_cursor(MouseCursor::NsResize);
        }
        self.hover(ui, rect, BITS_HINT);
        ui.p.vline(rect.x, rect.y + 1.0, rect.bottom() - 1.0, t.border);
        let quantiser = Quantiser::new(s.model.info().law, bits);
        // A mark for each value, or as close as marks can be.
        for side in [1.0f32, -1.0] {
            let mut value = 0.0f32;
            while value <= 1.0 {
                let y = middle - side * value * half;
                let step = quantiser.step_at(value) * half;
                let bright = (step / 9.0).clamp(0.3, 1.0);
                ui.p.rect(Rect::new(rect.x + 1.0, y - 0.5, 5.0 + 9.0 * bright, 1.0), color.alpha(bright * if lit { 1.0 } else { 0.7 }));
                value += quantiser.step_at(value).max(2.2 / half);
            }
        }
        let text = Rect::new(rect.x + 16.0, rect.center().y - 16.0, rect.w - 18.0, 18.0);
        ui.p.text_in(text, &bits.to_string(), Text::new(18.0, if lit { t.text } else { color }).align(Align::Center).bold());
        ui.p.text_in(Rect::new(text.x, text.bottom(), text.w, 14.0), "bits", Text::new(t.font_small, t.text_dim).align(Align::Center));
        if s.bits.is_none() {
            ui.p.text_in(Rect::new(text.x, text.bottom() + 14.0, text.w, 14.0), "its own", Text::new(9.5, t.text_faint).align(Align::Center));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_picture_begins_where_the_sound_rises_through_zero() {
        let sound: Vec<f32> = (0..PICTURE).map(|n| (n as f32 * 0.05 + 2.0).sin()).collect();
        let from = begin(&sound);
        assert!(sound[from] >= 0.0 && sound[from - 1] < 0.0);
        assert_eq!(begin(&[0.0; PICTURE]), 0);
        assert_eq!(begin(&[]), 0);
    }
}
