//! Pitch and stretch: which part of the sound is read when. Time goes to the right, the place in the
//! sound upwards. The grey line is the sound itself; the machine reads along the coloured pieces, steeper
//! for a higher pitch, and jumps back into line after every cycle. Beside it, holding a beat.

use super::look::{self, Pull, INK};
use super::Editor;
use crate::params::{self, HOLD_LABELS};
use std::time::{Duration, Instant};
use ui_kit::{Align, Color, MouseCursor, Pos, Rect, Text, Ui};

const HINT: &str = "Drag up or down for pitch (Shift: between semitones), sideways for the cycle: short ones ring like metal, long ones stutter.";
const FADE_HINT: &str = "The crossfade over each jump. Drag sideways: none clicks, a long one blurs.";
const HOLD_HINT: &str = "Catches the last beat or part of one and repeats it. Click to keep it, or hold it down; any key held does the same.";
const LENGTH_HINT: &str = "How much is caught.";

/// Milliseconds the picture can span.
const SPANS: [f32; 7] = [10.0, 20.0, 50.0, 100.0, 200.0, 400.0, 800.0];
/// Held down for longer than this, the hold ends when it is let go.
const TAP: Duration = Duration::from_millis(300);
/// Hold lengths that have a button of their own, by index in [`HOLD_LABELS`].
const CHIPS: [usize; 6] = [0, 3, 6, 9, 12, 15];

/// The span that shows two cycles and a bit.
fn span(cycle: f32) -> f32 {
    SPANS.into_iter().find(|s| *s >= 2.1 * cycle).unwrap_or(SPANS[SPANS.len() - 1])
}

impl Editor {
    pub(super) fn cycles(&mut self, ui: &mut Ui, rect: Rect, color: Color) {
        let t = ui.theme;
        let s = self.core.settings();
        let (cycle, ratio) = (s.cycle as f32, s.ratio() as f32);
        let stretch = if s.hold || self.telemetry.held >= 0.0 { s.stretch as f32 } else { 1.0 };
        let shifted = ratio != 1.0 || stretch != 1.0;
        let span = span(cycle);
        let area = rect.inset(1.0);
        let x = |ms: f32| area.x + ms / span * area.w;
        let y = |ms: f32| area.bottom() - ms / span * area.h;
        let fade = cycle * s.crossfade as f32;

        // The end of the first crossfade is a handle.
        let handle = Pos::new(x(cycle + fade), area.bottom() - 9.0);
        let reach = (cycle * 0.5 / span * area.w).max(30.0);
        let crossfade = Pull { index: params::CROSSFADE, reach, snap: 0.0 };
        let (on_fade, _) = self.pull(ui, Ui::id("crossfade"), Rect::new(handle.x - 9.0, handle.y - 9.0, 18.0, 18.0), [Some(crossfade), None]);
        let pulls = [Pull { index: params::CYCLE, reach: 460.0, snap: 0.0 }, Pull { index: params::PITCH, reach: 300.0, snap: 1.0 }];
        let (lit, way) = self.pull(ui, Ui::id("cycles"), rect, pulls.map(Some));
        if on_fade {
            ui.set_cursor(MouseCursor::EwResize);
        } else if lit {
            ui.set_cursor(match way {
                Some(0) => MouseCursor::EwResize,
                Some(_) => MouseCursor::NsResize,
                None => MouseCursor::Move,
            });
        }
        self.hover(ui, rect, if on_fade { FADE_HINT } else { HINT });

        ui.well(rect);
        let strong = if shifted { 1.0 } else { 0.35 };
        ui.p.clipped(area, |p| {
            p.line(Pos::new(x(0.0), y(0.0)), Pos::new(x(span), y(span)), 1.0, t.text_faint);
            for n in 0..(span / cycle).ceil().min(120.0) as usize {
                let start = n as f32 * cycle;
                // Going up it begins further back, so as not to run out of sound.
                let from = start / stretch - ((ratio - 1.0) * cycle).max(0.0);
                let at = |ms: f32| Pos::new(x(start + ms), y(from + ms * ratio));
                if n > 0 && fade > 0.0 {
                    p.rect(Rect::new(x(start), area.y, fade / span * area.w, area.h), color.alpha(0.08 * strong));
                }
                p.line(at(0.0), at(cycle), 2.2, color.alpha(strong));
                p.line(at(cycle), at(cycle + fade), 1.4, color.alpha(0.35 * strong));
            }
        });
        let grip = if on_fade { t.text } else { color.alpha(0.8) };
        ui.p.polygon(&[Pos::new(handle.x - 5.0, area.bottom() - 2.0), Pos::new(handle.x, area.bottom() - 11.0), Pos::new(handle.x + 5.0, area.bottom() - 2.0)], grip);

        let top = Rect::new(area.x + 10.0, area.y + 5.0, area.w - 20.0, 22.0);
        let style = |on: bool| Text::new(17.0, if on || lit { t.text } else { t.text_dim }).bold();
        ui.p.text_in(top, &params::DEFS[params::PITCH].text(s.pitch).replace(".00", ""), style(way == Some(1)));
        let right = Rect::new(area.x + area.w * 0.5, area.bottom() - 36.0, area.w * 0.5 - 10.0, 18.0);
        let text = format!("cycle {}", params::DEFS[params::CYCLE].text(s.cycle));
        ui.p.text_in(right, &text, Text::new(t.font, if way == Some(0) || lit { t.text } else { t.text_dim }).align(Align::Right));
        let foot = Rect::new(right.x, right.bottom(), right.w, 14.0);
        ui.p.text_in(foot, &format!("picture: {span:.0} ms"), Text::new(9.5, t.text_faint).align(Align::Right));
    }

    pub(super) fn holding(&mut self, ui: &mut Ui, rect: Rect, color: Color) {
        let t = ui.theme;
        let mut area = rect;
        let button = area.take_top(44.0);
        let on = self.core.params.get(params::HOLD) >= 0.5;
        let it = ui.interact(Ui::id("hold"), button);
        if it.pressed {
            self.held_since = (!on).then(Instant::now);
            self.core.param_set(params::HOLD, if on { 0.0 } else { 1.0 });
        } else if it.released && self.held_since.take().is_some_and(|since| since.elapsed() > TAP) {
            self.core.param_set(params::HOLD, 0.0);
        }
        if it.hovered {
            ui.set_cursor(MouseCursor::Hand);
        }
        let place = self.telemetry.held;
        let lit = on || place >= 0.0;
        ui.p.rrect(button, t.radius, if lit { color } else if it.hovered { t.control_hover } else { t.control });
        if place >= 0.0 {
            // The place in the piece that is held.
            ui.p.rrect(Rect::new(button.x, button.bottom() - 5.0, button.w * place, 5.0), 2.0, INK.alpha(0.6));
        }
        ui.p.text_in(button, "HOLD", Text::new(17.0, if lit { INK } else { t.text }).bold().align(Align::Center));
        self.hover(ui, button, HOLD_HINT);

        area.take_top(8.0);
        let mut row = area.take_top(24.0);
        let more = row.take_right(64.0);
        row.take_right(4.0);
        let now = self.core.params.get(params::HOLD_LENGTH).max(0.0) as usize;
        let id = Ui::id("hold-length");
        for (i, index) in CHIPS.into_iter().enumerate() {
            let chip = row.column(i, CHIPS.len(), 3.0);
            let it = ui.interact(Ui::id_n(id, i), chip);
            let lit = now == index;
            ui.p.rrect(chip, 4.0, if lit { color.mix(t.panel, 0.15) } else if it.hovered { t.control_hover } else { t.control });
            ui.p.text_in(chip, HOLD_LABELS[index], Text::new(t.font_small, if lit { INK } else { t.text }).align(Align::Center));
            if it.clicked {
                self.core.param_set(params::HOLD_LENGTH, index as f64);
            }
        }
        if let Some(index) = ui.dropdown(id, more, &HOLD_LABELS, now) {
            self.core.param_set(params::HOLD_LENGTH, index as f64);
        }
        self.hover(ui, Rect::new(rect.x, row.y, rect.w, row.h), LENGTH_HINT);
        area.take_top(8.0);
        self.bar(ui, params::STRETCH, area.take_top(24.0), color);
        area.take_top(8.0);

        // The tempo it goes by.
        let mut foot = area.take_top(24.0);
        self.switch(ui, params::SYNC, foot.take_left(128.0), color);
        if self.core.transport.from_host() {
            let text = format!("{:.1} bpm, the host's", self.core.transport.bpm());
            ui.p.text_in(foot, &text, Text::new(t.font_small, t.text_dim).align(Align::Right));
        } else {
            self.bar(ui, params::BPM, foot, look::color(grit_engine::Model::Micro8));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_cycles_always_fit_the_picture() {
        for cycle in [2.0, 9.0, 40.0, 200.0] {
            assert!(span(cycle) >= 2.0 * cycle, "{cycle}");
        }
        let labels: Vec<&str> = CHIPS.iter().map(|i| HOLD_LABELS[*i]).collect();
        assert_eq!(labels, ["1/1", "1/2", "1/4", "1/8", "1/16", "1/32"]);
    }
}
