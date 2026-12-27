//! The chosen player's dynamics: velocity from left to right, breath from bottom to top.

use super::{draw_handle, Editor, COLORS};
use horns_engine::gesture::Style;
use horns_engine::params::{play, player};
use ui_kit::{Align, MouseCursor, Pos, Rect, Text, Ui};

/// The Dynamics value whose curve has gone the share `up` (0..1) of the way at half velocity.
pub(super) fn curve_through(up: f32) -> f32 {
    let power = up.clamp(0.03, 0.97).ln() / 0.5f32.ln();
    (-power.log2() / 1.6).clamp(-1.0, 1.0)
}

fn point(area: Rect, style: &Style, velocity: f32) -> Pos {
    Pos::new(area.x + area.w * velocity, area.bottom() - area.h * style.force(velocity))
}

impl Editor {
    pub(super) fn dynamics(&mut self, ui: &mut Ui, area: Rect) {
        let t = ui.theme;
        let who = self.chosen;
        let color = COLORS[who];
        ui.well(area);
        let inner = area.inset_xy(12.0, 10.0);
        let style = self.style(who);
        let handles = [
            (play::SOFT, 0.0, "Breath of the lowest velocity. Drag up and down."),
            (play::CURVE, 0.5, "How the middle velocities are blown. Drag up for harder."),
            (play::LOUD, 1.0, "Breath of the highest velocity. Near the top the brass blares."),
        ];
        let mut active = [false; 3];
        for (i, (offset, velocity, hint)) in handles.into_iter().enumerate() {
            let at = point(inner, &style, velocity);
            let index = player(who, offset);
            let rect = Rect::new(at.x - 12.0, at.y - 12.0, 24.0, 24.0);
            let it = ui.interact(Ui::id_n(Ui::id("dynamics"), i), rect);
            if it.pressed {
                self.grab(index);
            }
            if it.pressed && it.double {
                self.turn(index, Self::spec(index).default);
            } else if it.held && it.delta.y != 0.0 {
                let up = ((inner.bottom() - ui.input.mouse.y) / inner.h).clamp(0.0, 1.0);
                let value = if offset == play::CURVE { curve_through((up - style.soft) / (style.loud - style.soft)) } else { up };
                if value.is_finite() {
                    self.turn(index, value);
                }
            }
            if it.hovered || it.held {
                ui.set_cursor(MouseCursor::NsResize);
                active[i] = true;
            }
            if it.held {
                self.hint = format!("{} {}", Self::spec(index).name, self.text(index));
            }
            self.hover(ui, rect, hint);
        }
        let style = self.style(who);
        let line: Vec<Pos> = (0..=48).map(|i| point(inner, &style, i as f32 / 48.0)).collect();
        let mut under = line.clone();
        under.extend([Pos::new(inner.right(), inner.bottom()), Pos::new(inner.x, inner.bottom())]);
        ui.p.polygon_gradient(&under, (inner.y, inner.bottom()), color.alpha(0.42), color.alpha(0.03));
        if self.playing && self.tel.players[who].key.is_some() {
            let y = inner.bottom() - inner.h * self.tel.players[who].breath.clamp(0.0, 1.0);
            ui.p.hline(inner.x, inner.right(), y, t.text.alpha(0.5));
        }
        ui.p.polyline(&line, 2.0, color);
        for (i, (_, velocity, _)) in handles.into_iter().enumerate() {
            draw_handle(ui, point(inner, &style, velocity), color, active[i]);
        }
        let small = Text::new(10.0, t.text_faint);
        ui.p.text_in(Rect::new(inner.x + 4.0, inner.y - 4.0, 120.0, 14.0), "breath", small);
        ui.p.text_in(Rect::new(inner.right() - 124.0, inner.bottom() - 10.0, 110.0, 14.0), "velocity", small.align(Align::Right));
        self.hover(ui, area, "How hard this player blows for each velocity.");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use horns_engine::params::defaults;

    #[test]
    fn the_middle_of_the_curve_goes_where_it_is_dragged() {
        let mut style = Style::read(&defaults(), 0);
        (style.soft, style.loud) = (0.0, 1.0);
        for up in [0.2, 0.5, 0.75] {
            style.curve = curve_through(up);
            assert!((style.force(0.5) - up).abs() < 1e-3, "{up}: {}", style.force(0.5));
        }
        assert_eq!((curve_through(-3.0), curve_through(9.0)), (-1.0, 1.0));
    }
}
