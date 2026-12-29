//! The kick as it will sound: one hit rendered with the sound as it is, low, middle and high in three
//! shades. It is rendered again when something changes, but not more often than eyes need.

use super::controls::Axis;
use super::look;
use super::Editor;
use crate::params;
use std::time::{Duration, Instant};
use stomp_engine::params::{Values, DROP2_TIME, LENGTH, ONE_SHOT, PUNCH_LENGTH};
use stomp_engine::picture::{draw, Column};
use stomp_engine::Cut;
use ui_kit::{Align, Pos, Rect, Text, Ui};

/// Least time between two renderings.
const EVERY: Duration = Duration::from_millis(70);
/// The key shown: 49 Hz. A key played is shown instead once it has been.
const KEY: u8 = 31;

#[derive(Default)]
pub(super) struct Wave {
    /// What `columns` shows.
    of: Option<(Values, Cut, u8, u64)>,
    columns: Vec<Column>,
    at: Option<Instant>,
    waits: bool,
    key: Option<u8>,
}

impl Wave {
    /// It shows something older than the sound.
    pub fn waits(&self) -> bool {
        self.waits
    }
}

impl Editor {
    /// Seconds in the picture, and seconds the key is held for it.
    fn span(&self) -> (f64, f64) {
        let length = if self.is_on(ONE_SHOT) { f64::from(self.get(LENGTH)) / 1000.0 } else { 0.36 };
        ((1.12 * length).max(0.4), length)
    }

    fn render_wave(&mut self, columns: usize) {
        self.wave.key = self.tel.key.filter(|_| self.playing).or(self.wave.key);
        let key = self.wave.key.unwrap_or(KEY);
        // The tempo matters to what is chopped only; whole beats per minute will do.
        let bpm = self.core.transport.bpm().round();
        let wanted = (params::read(&self.core.params), self.core.heard(), key, bpm as u64);
        let stale = self.wave.of != Some(wanted) || self.wave.columns.len() != columns;
        let soon = self.wave.at.is_some_and(|at| at.elapsed() < EVERY);
        self.wave.waits = stale && soon;
        if stale && !soon {
            let (seconds, held) = self.span();
            self.wave.columns = draw(&wanted.0, wanted.1, key, held, seconds, bpm, columns);
            self.wave.of = Some(wanted);
            self.wave.at = Some(Instant::now());
        }
    }

    pub(super) fn wave_card(&mut self, ui: &mut Ui, rect: Rect) {
        ui.well(rect);
        let area = rect.inset_xy(6.0, 8.0);
        self.render_wave(area.w as usize);
        let (seconds, _) = self.span();
        let x = |ms: f64| area.x + area.w * (ms / 1000.0 / seconds) as f32;
        let c = area.center().y;
        let t = ui.theme;
        for step in 1..(seconds * 20.0) as usize {
            let at = x(50.0 * step as f64);
            ui.p.vline(at, area.y, area.bottom(), t.border.alpha(if step % 2 == 0 { 0.7 } else { 0.35 }));
            if step % 2 == 0 {
                ui.p.text(Pos::new(at + 3.0, area.bottom() - 2.0), &format!("{} ms", 50 * step), Text::new(9.0, t.text_faint));
            }
        }
        let grip = if self.is_on(ONE_SHOT) { Some(Axis::new(LENGTH, area.w)) } else { None };
        let it = self.grip(ui, Ui::id("kick"), rect, grip.or(Some(Axis::new(PUNCH_LENGTH, area.w))), None);
        let half = 0.5 * area.h;
        let outline = |f: &dyn Fn(&Column) -> f32, up: f32| -> Vec<Pos> {
            self.wave.columns.iter().enumerate().map(|(i, k)| Pos::new(area.x + i as f32, c - up * half * f(k).min(1.0))).collect()
        };
        let mut layer = |f: &dyn Fn(&Column) -> f32, color| {
            let mut shape = outline(f, 1.0);
            shape.extend(outline(f, -1.0).into_iter().rev());
            ui.p.polygon(&shape, color);
        };
        // Each band as high as it reaches, the lows behind.
        for (band, color) in look::BANDS.into_iter().enumerate() {
            layer(&move |k: &Column| k.bands[band], color.alpha([0.75, 0.8, 0.95][band]));
        }
        let edge = |f: &dyn Fn(&Column) -> f32| -> Vec<Pos> {
            self.wave.columns.iter().enumerate().map(|(i, k)| Pos::new(area.x + i as f32, c - half * f(k))).collect()
        };
        let shade = t.text.alpha(if it.hovered { 0.55 } else { 0.35 });
        ui.p.polyline(&edge(&|k| k.most), 1.0, shade);
        ui.p.polyline(&edge(&|k| k.least), 1.0, shade);
        for (index, name, color) in [(DROP2_TIME, "in tune", look::PITCH), (PUNCH_LENGTH, "punch", look::PUNCH)] {
            let at = x(f64::from(self.get(index)));
            if at < area.right() {
                ui.p.vline(at, rect.y + 2.0, rect.bottom() - 2.0, color.alpha(0.8));
                let up = if index == DROP2_TIME { 6.0 } else { 18.0 };
                ui.p.text(Pos::new(at + 4.0, rect.y + up + 4.0), name, Text::new(9.5, color));
            }
        }
        if self.playing {
            let at = x(f64::from(self.tel.ms));
            if at < area.right() {
                ui.p.vline(at, rect.y + 2.0, rect.bottom() - 2.0, t.text);
            }
        }
        let mut legend = Rect::new(rect.right() - 170.0, rect.y + 5.0, 162.0, 12.0);
        for (color, name) in look::BANDS.into_iter().zip(["low", "middle", "high"]).rev() {
            ui.p.text_in(legend.take_right(46.0), name, Text::new(9.5, color).align(Align::Right));
        }
    }
}
