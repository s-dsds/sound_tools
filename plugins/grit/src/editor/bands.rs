//! The spectrum: before and after, the mirror images above half the rate, the output filter over it. The
//! line at half the rate and the filter's corner can be dragged.

use super::look::{self, Pull};
use super::Editor;
use crate::params::{self, FILTER_LABELS};
use grit_engine::Filter;
use ui_kit::{Align, Color, MouseCursor, Pos, Rect, Text, Ui};

const LOWEST: f64 = 40.0;
const HIGHEST: f64 = 24_000.0;
/// From the top of the picture to its bottom, in dB.
const TOP: f32 = 6.0;
const RANGE: f32 = 90.0;

const HINT: &str = "Grey: the input. In colour: what comes out. Above the dashed line everything is a mirror image that the steps make.";
const RATE_HINT: &str = "Half the rate: what is above comes out as a mirror image. Drag for another rate. Double-click: the machine's own.";
const CORNER_HINT: &str = "The output filter's corner. Drag it; double-click for the machine's own filter.";
const SLOPE_HINT: &str = "The output filter: the machine's own, none, or one of yours from 6 to 36 dB per octave.";

/// The picture's axes.
#[derive(Clone, Copy)]
pub struct Axes {
    pub rect: Rect,
}

impl Axes {
    pub fn x(&self, hz: f64) -> f32 {
        let part = (hz.max(1.0) / LOWEST).ln() / (HIGHEST / LOWEST).ln();
        self.rect.x + self.rect.w * part.clamp(0.0, 1.0) as f32
    }

    pub fn y(&self, db: f32) -> f32 {
        self.rect.y + self.rect.h * ((TOP - db) / RANGE).clamp(0.0, 1.0)
    }

    /// Frequency at `x`.
    pub fn hz(&self, x: f32) -> f64 {
        LOWEST * (HIGHEST / LOWEST).powf(f64::from((x - self.rect.x) / self.rect.w))
    }

    /// A line through heights in dB that lie `bin` Hz apart: the highest within each column.
    pub fn line(&self, heights: &[f32], bin: f64) -> Vec<Pos> {
        const COLUMN: f32 = 2.0;
        let columns = (self.rect.w / COLUMN) as usize;
        let last = heights.len() - 1;
        (0..=columns)
            .map(|c| {
                let x = self.rect.x + c as f32 * COLUMN;
                let (a, b) = (self.hz(x) / bin, self.hz(x + COLUMN) / bin);
                let (low, high) = ((a as usize).min(last), (b as usize).min(last));
                let height = if low == high {
                    // Fewer frequencies than pixels: a straight line from one to the next.
                    let next = heights[(low + 1).min(last)];
                    heights[low] + (next - heights[low]) * (a - low as f64).clamp(0.0, 1.0) as f32
                } else {
                    heights[low + 1..=high].iter().copied().fold(f32::NEG_INFINITY, f32::max)
                };
                Pos::new(x, self.y(height))
            })
            .collect()
    }
}

/// The line, closed along the bottom.
pub fn ground(line: &[Pos], bottom: f32) -> Vec<Pos> {
    let (Some(first), Some(last)) = (line.first(), line.last()) else { return Vec::new() };
    let mut all = vec![Pos::new(first.x, bottom)];
    all.extend(line);
    all.push(Pos::new(last.x, bottom));
    all
}

impl Editor {
    /// Where the filter's dot is.
    pub(super) fn corner(&self, axes: &Axes) -> Pos {
        let s = self.core.settings();
        let hz = s.output_filter().map_or(20_000.0, |(_, hz)| hz.min(20_000.0));
        let gain = if s.output_filter().is_some() { s.output_gain(hz) } else { 1.0 };
        Pos::new(axes.x(hz), axes.y(20.0 * gain.log10() as f32))
    }

    pub(super) fn bands(&mut self, ui: &mut Ui, rect: Rect, color: Color) {
        let t = ui.theme;
        let s = self.core.settings();
        let axes = Axes { rect: rect.inset(1.0) };
        let reach = (axes.rect.w as f64 * (48.0f64).ln() / (HIGHEST / LOWEST).ln()) as f32;

        // What can be taken hold of, the top one first: the slope, the corner, the line.
        // Low, where the corner's dot never is.
        let slope = Rect::new(rect.right() - 82.0, rect.bottom() - 42.0, 76.0, 22.0);
        let menu = Ui::id("filter-slope");
        let pick = ui.interact(menu, slope);
        let dot = self.corner(&axes);
        let cutoff = Pull { index: params::CUTOFF, reach: (axes.rect.w as f64 * (200.0f64).ln() / (HIGHEST / LOWEST).ln()) as f32, snap: 0.0 };
        let (on_dot, moving) = self.pull(ui, Ui::id("corner"), Rect::new(dot.x - 11.0, dot.y - 11.0, 22.0, 22.0), [Some(cutoff), None]);
        let half = axes.x(s.taken_rate() * 0.5);
        let rate = Pull { index: params::RATE, reach, snap: 0.0 };
        let strip = Rect::new(half - 7.0, rect.y, 14.0, rect.h);
        let (on_line, turning) = self.pull(ui, Ui::id("half-rate"), strip, [Some(rate), None]);
        if on_dot || on_line {
            ui.set_cursor(MouseCursor::EwResize);
        }
        self.hover(ui, rect, HINT);
        if on_line {
            self.hint = RATE_HINT.to_owned();
        }
        if on_dot {
            self.hint = CORNER_HINT.to_owned();
        }

        ui.well(rect);
        for hz in [100.0, 1_000.0, 10_000.0] {
            let x = axes.x(hz);
            ui.p.vline(x, axes.rect.y, axes.rect.bottom(), t.border.alpha(0.5));
            let label = Rect::new(x + 4.0, rect.bottom() - 16.0, 40.0, 14.0);
            ui.p.text_in(label, if hz < 1_000.0 { "100" } else if hz < 10_000.0 { "1k" } else { "10k" }, Text::new(9.5, t.text_faint));
        }
        let bin = self.bin;
        let bottom = axes.rect.bottom();
        let (dry, wet) = (axes.line(&self.dry_bands, bin), axes.line(&self.wet_bands, bin));
        ui.p.clipped(axes.rect, |p| {
            // The land of mirrors.
            p.rect(Rect::new(half, axes.rect.y, axes.rect.right() - half, axes.rect.h), color.alpha(0.05));
            p.polygon(&ground(&dry, bottom), t.text_faint.alpha(0.32));
            p.polygon(&ground(&wet, bottom), color.alpha(0.24));
            p.polyline(&wet, 1.4, color);
        });
        look::dashes(ui, half, (axes.rect.y, bottom), if on_line { t.text } else { color.alpha(0.8) });
        if turning.is_some() || on_line {
            look::tag(ui, Pos::new(half, rect.y + 40.0), &format!("rate {}", look::hertz(s.taken_rate())), t.text, axes.rect);
        }

        let filtered = s.output_filter().is_some() || s.dull_filter();
        let steps = (axes.rect.w / 3.0) as usize;
        let curve: Vec<Pos> = (0..=steps)
            .map(|i| {
                let x = axes.rect.x + i as f32 * 3.0;
                Pos::new(x, axes.y(20.0 * (s.output_gain(axes.hz(x)) as f32).max(1e-6).log10()))
            })
            .collect();
        ui.p.clipped(axes.rect, |p| p.polyline(&curve, 1.6, t.text.alpha(if filtered { 0.85 } else { 0.25 })));
        ui.p.circle(dot, 6.0, if on_dot { t.text } else if s.output_filter().is_some() { t.text_dim } else { t.text_faint });
        ui.p.circle(dot, 3.0, t.well);
        if on_dot || moving.is_some() {
            let hz = s.output_filter().map_or("open".to_owned(), |(_, hz)| look::hertz(hz));
            look::tag(ui, Pos::new(dot.x, dot.y + 20.0), &hz, t.text, axes.rect);
        }

        // The slope, as a small list.
        ui.p.rrect(slope, 4.0, if pick.hovered { t.control_hover } else { t.control.alpha(0.9) });
        let now = self.core.params.get(params::FILTER).max(0.0) as usize;
        let name = if now == 0 { "its own filter" } else if now == 1 { "no filter" } else { FILTER_LABELS[now.min(FILTER_LABELS.len() - 1)] };
        ui.p.text_in(slope, name, Text::new(t.font_small, t.text).align(Align::Center));
        self.hover(ui, slope, SLOPE_HINT);
        if pick.hovered {
            ui.set_cursor(MouseCursor::Hand);
        }
        if pick.clicked {
            let rows = ["The machine's own", "No filter", "6 dB per octave", "12 dB", "24 dB", "36 dB"];
            ui.open_menu(menu, slope, rows.map(str::to_owned).to_vec(), Some(now));
        }
        if let Some(choice) = ui.menu_result(menu) {
            if choice >= 2 && !matches!(s.filter, Filter::Own(..)) {
                if let Some((_, hz)) = s.output_filter() {
                    self.core.param_set(params::CUTOFF, hz);
                }
            }
            self.core.param_set(params::FILTER, choice as f64);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_place_in_the_picture_is_a_frequency_and_back() {
        let axes = Axes { rect: Rect::new(10.0, 5.0, 400.0, 200.0) };
        for hz in [50.0, 440.0, 11_025.0] {
            assert!((axes.hz(axes.x(hz)) / hz - 1.0).abs() < 1e-3);
        }
        assert_eq!((axes.y(6.0), axes.y(-500.0)), (5.0, 205.0));
        // One tone among 513 frequencies is as high in the line as in the list.
        let mut heights = vec![-120.0; 513];
        heights[100] = -10.0;
        let top = axes.line(&heights, 46.875).iter().map(|p| p.y).fold(f32::INFINITY, f32::min);
        assert!((top - axes.y(-10.0)).abs() < 1e-3);
    }
}
