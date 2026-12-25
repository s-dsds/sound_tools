//! Chaos: where it has been lately, or, while nothing plays, what it would be like.

use super::look::{self, source_color};
use super::Editor;
use bass_engine::params::{chaos, CHAOS};
use bass_engine::Source;
use std::collections::VecDeque;
use ui_kit::{Align, Color, Pos, Rect, Text, Ui};

/// Values kept, one a frame.
const KEPT: usize = 240;
/// Seconds of the preview.
const SECONDS: f32 = 4.0;

#[derive(Default)]
pub(super) struct View {
    past: VecDeque<f32>,
}

/// An example of chaos, 0..=1: new goals at `rate` a second, `smooth` as the engine means it.
fn example(rate: f32, smooth: f32) -> Vec<f32> {
    let mut seed = 0x1234_5678u32;
    let mut next = || {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (seed >> 8) as f32 / (1u32 << 24) as f32
    };
    let (mut from, mut to, mut phase) = (next(), next(), 0.0f32);
    let step = (rate * SECONDS / KEPT as f32).min(1.0);
    (0..KEPT)
        .map(|_| {
            phase += step;
            if phase >= 1.0 {
                phase -= 1.0;
                (from, to) = (to, next());
            }
            let u = if phase >= smooth { 1.0 } else { phase / smooth };
            from + (to - from) * u * u * (3.0 - 2.0 * u)
        })
        .collect()
}

impl Editor {
    pub(super) fn chaos_view(&mut self, ui: &mut Ui, area: Rect) {
        let t = ui.theme;
        let color = source_color(Source::Chaos);
        let first = CHAOS.at(0, 0);
        let mut rest = area;
        let side = rest.take_right(88.0);
        rest.take_right(12.0);
        ui.well(rest);
        let rect = rest.inset(10.0);
        for k in 0..=4 {
            ui.p.hline(rect.x, rect.right(), rect.y + rect.h * k as f32 / 4.0, t.border.alpha(if k == 2 { 1.0 } else { 0.5 }));
        }
        match self.source_now(Source::Chaos) {
            Some(value) if !self.hold => {
                self.chaos.past.push_back(0.5 + 0.5 * value.clamp(-1.0, 1.0));
                if self.chaos.past.len() > KEPT {
                    self.chaos.past.pop_front();
                }
            }
            _ => self.chaos.past.clear(),
        }
        let live = self.chaos.past.len() > 1;
        let line = if live {
            // The newest at the right edge.
            let w = rect.w * (self.chaos.past.len() - 1) as f32 / (KEPT - 1) as f32;
            look::trace(Rect::new(rect.right() - w, rect.y, w, rect.h), self.chaos.past.make_contiguous())
        } else {
            let value = |o: usize| self.core.params.get(first + o) as f32;
            look::trace(rect, &example(value(chaos::RATE), value(chaos::SMOOTH)))
        };
        look::glow_line(&mut ui.p, &line, 1.8, if live { color } else { color.alpha(0.75) });
        if let (true, Some(last)) = (live, line.last()) {
            ui.p.circle(Pos::new(last.x, last.y), 4.0, Color::WHITE);
        }
        if !live {
            let note = Rect::new(rect.x, rect.y, rect.w - 4.0, 14.0);
            ui.p.text_in(note, "about four seconds of it", Text::new(10.5, t.text_faint).align(Align::Right));
        }
        self.hover(ui, rest, "Chaos wanders at random and never repeats itself.");
        self.knob(ui, first + chaos::RATE, side.row(0, 2, 6.0), "Rate");
        self.knob(ui, first + chaos::SMOOTH, side.row(1, 2, 6.0), "Smooth");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_example_stays_in_range_and_smooth_makes_it_smoother() {
        let jumps = |v: &[f32]| v.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f32::max);
        for rate in [0.05, 4.0, 50.0] {
            for smooth in [0.0, 0.5, 1.0] {
                assert!(example(rate, smooth).iter().all(|v| (0.0..=1.0).contains(v)));
            }
        }
        assert!(jumps(&example(2.0, 1.0)) < 0.5 * jumps(&example(2.0, 0.0)));
    }
}
