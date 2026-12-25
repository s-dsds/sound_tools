//! The editor of an LFO: its curve and how it runs.

use super::curve_edit::{self as edit, GRIDS};
use super::look::{self, source_color, INK};
use super::{Editor, Tab};
use bass_engine::curve::Compiled;
use bass_engine::params::{lfo, LFO};
use bass_engine::patch::{Curve, LFOS};
use ui_kit::{Align, Color, MouseCursor, Pos, Rect, Text, Ui};

pub(super) struct View {
    pub hold: Option<Hold>,
    grid: usize,
    seed: u64,
}

impl Default for View {
    fn default() -> Self {
        Self { hold: None, grid: 3, seed: 1 }
    }
}

/// What the pointer holds of the curve.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Hold {
    Point(usize),
    Line(usize),
}

impl Editor {
    pub(super) fn curve_view(&mut self, ui: &mut Ui, area: Rect, i: usize) {
        let i = i.min(LFOS - 1);
        let mut rest = area;
        let side = rest.take_right(214.0);
        rest.take_right(14.0);
        self.curve_tools(ui, rest.take_top(24.0), i);
        rest.take_top(6.0);
        self.curve_canvas(ui, rest, i);
        self.lfo_settings(ui, side, i);
    }

    fn lfo_settings(&mut self, ui: &mut Ui, area: Rect, i: usize) {
        let first = LFO.at(i, 0);
        let mut rest = area;
        let mut row = rest.take_top(24.0);
        self.choice(ui, first + lfo::MODE, row.take_left(100.0).inset_xy(0.0, 1.0));
        row.take_left(14.0);
        self.switch(ui, first + lfo::SYNC, row, "Sync");
        rest.take_top(6.0);
        let (rate, label) = if self.is_on(first + lfo::SYNC) { (lfo::RATE, "Rate") } else { (lfo::HZ, "Speed") };
        let knobs = [(rate, label), (lfo::SMOOTH, "Smooth"), (lfo::PHASE, "Phase"), (lfo::RISE, "Rise")];
        for (k, (offset, label)) in knobs.into_iter().enumerate() {
            self.knob(ui, first + offset, rest.row(k / 2, 2, 8.0).column(k % 2, 2, 8.0), label);
        }
    }

    fn curve_tools(&mut self, ui: &mut Ui, area: Rect, i: usize) {
        let t = ui.theme;
        let color = source_color(Tab::Lfo(i).source());
        let mut row = area;
        let id = Ui::id("curve-shape");
        for (k, name) in edit::SHAPES.iter().enumerate() {
            let rect = row.take_left(33.0);
            row.take_left(3.0);
            let it = ui.interact(Ui::id_n(id, k), rect);
            ui.p.rrect(rect, t.radius - 1.0, if it.hovered { t.control_hover } else { t.control });
            let shape = edit::shape(k, 0x9e37_79b9);
            let line: Vec<f32> = (0..=30).map(|x| shape.eval((x as f32 / 30.0).min(0.9999))).collect();
            ui.p.polyline(&look::trace(rect.inset_xy(6.0, 6.0), &line), 1.5, if it.hovered { color } else { t.text_dim });
            if it.hovered {
                ui.set_cursor(MouseCursor::Hand);
            }
            if it.clicked {
                self.curve.seed = self.curve.seed.wrapping_mul(0x9e37_79b9_7f4a_7c15).wrapping_add(0x1234_5677);
                let seed = self.curve.seed;
                self.change(|p| p.lfos[i] = edit::shape(k, seed));
            }
            self.hover(ui, rect, &format!("{name}{}", if k + 1 == edit::SHAPES.len() { ": another one with every click." } else { "" }));
        }
        row.take_left(6.0);
        for (k, (name, hint)) in [("Flip", "Upside down."), ("Reverse", "Back to front.")].into_iter().enumerate() {
            let rect = row.take_left(if k == 0 { 38.0 } else { 56.0 });
            row.take_left(3.0);
            if look::small_button(ui, Ui::id_n(id, 50 + k), rect, name, None) {
                self.change(|p| if k == 0 { edit::invert(&mut p.lfos[i]) } else { edit::reverse(&mut p.lfos[i]) });
            }
            self.hover(ui, rect, hint);
        }
        let grid = row.take_right(74.0);
        let menu = Ui::id("curve-grid");
        if look::select_box(ui, menu, grid, GRIDS[self.curve.grid].0) {
            ui.open_menu(menu, grid, GRIDS.iter().map(|(n, _)| (*n).to_owned()).collect(), Some(self.curve.grid));
        }
        if let Some(k) = ui.menu_result(menu).filter(|k| *k < GRIDS.len()) {
            self.curve.grid = k;
        }
        self.hover(ui, grid, "Where points snap to. Hold Shift while dragging to place them freely.");
    }

    fn curve_canvas(&mut self, ui: &mut Ui, area: Rect, i: usize) {
        let t = ui.theme;
        let color = source_color(Tab::Lfo(i).source());
        ui.well(area);
        let rect = area.inset_xy(10.0, 10.0);
        let grid = GRIDS[self.curve.grid].1;
        let lines = if grid == 0 { 4 } else { grid };
        for k in 0..=lines {
            let strong = k % (lines / 2).max(1) == 0;
            ui.p.vline(rect.x + rect.w * k as f32 / lines as f32, rect.y, rect.bottom(), t.border.alpha(if strong { 1.0 } else { 0.55 }));
        }
        for k in 0..=4 {
            ui.p.hline(rect.x, rect.right(), rect.y + rect.h * k as f32 / 4.0, t.border.alpha(if k % 2 == 0 { 1.0 } else { 0.5 }));
        }
        self.curve_pointer(ui, area, rect, i);

        let curve: Curve = self.doc.lfos[i].clone();
        let raw: Vec<Pos> = sampled(&curve, rect);
        let first = LFO.at(i, 0);
        let smooth = self.live(first + lfo::SMOOTH);
        let cycles = self.core.params.get(first + lfo::MODE) < 1.5;
        let shown = if smooth > 0.004 {
            let played = Compiled::new(&curve);
            let levels: Vec<f32> = (0..=240).map(|k| played.eval((k as f32 / 240.0).min(0.99999), smooth, cycles)).collect();
            ui.p.polyline(&raw, 1.0, color.alpha(0.4));
            look::trace(rect, &levels)
        } else {
            raw
        };
        look::fill_to(&mut ui.p, &shown, rect.bottom(), (rect.y, rect.bottom()), color.alpha(0.3));
        look::glow_line(&mut ui.p, &shown, 2.0, color);
        let hot = if self.wiring() { None } else { self.curve.hold.or_else(|| under(&curve, rect, ui.input.mouse)).filter(|_| ui.input.mouse_in && area.contains(ui.input.mouse)) };
        if let Some(Hold::Line(k)) = hot {
            if let (Some(a), Some(b)) = (curve.0.get(k), curve.0.get(k + 1)) {
                let part: Vec<Pos> = shown.iter().copied().filter(|p| p.x >= edit::place(rect, a).x && p.x <= edit::place(rect, b).x).collect();
                ui.p.polyline(&part, 3.0, color.mix(Color::WHITE, 0.5));
            }
        }
        for (k, p) in curve.0.iter().enumerate() {
            let at = edit::place(rect, p);
            let lit = hot == Some(Hold::Point(k));
            ui.p.circle(at, if lit { 6.5 } else { 4.6 }, t.well);
            ui.p.circle(at, if lit { 5.0 } else { 3.2 }, if lit { Color::WHITE } else { color });
        }
        if self.playing {
            let x = rect.x + rect.w * self.tel.lfo_phase[i].clamp(0.0, 1.0);
            ui.p.vline(x, rect.y, rect.bottom(), Color::WHITE.alpha(0.7));
            if let Some(v) = self.source_now(Tab::Lfo(i).source()) {
                let at = Pos::new(x, rect.bottom() - rect.h * v.clamp(0.0, 1.0));
                ui.p.circle(at, 6.0, INK);
                ui.p.circle(at, 4.5, Color::WHITE);
            }
        }
        let count = format!("{} points", curve.0.len());
        ui.p.text_in(Rect::new(rect.right() - 72.0, rect.y + 1.0, 68.0, 12.0), &count, Text::new(9.5, t.text_faint).align(Align::Right));
    }

    fn curve_pointer(&mut self, ui: &mut Ui, area: Rect, rect: Rect, i: usize) {
        let it = ui.interact(Ui::id("curve"), area);
        let mouse = ui.input.mouse;
        let (x, y) = edit::read(rect, mouse);
        let grid = if ui.input.shift { 0 } else { GRIDS[self.curve.grid].1 };
        if it.pressed {
            self.begin_gesture();
            let curve = &self.doc.lfos[i];
            let there = under(curve, rect, mouse);
            if it.double {
                self.curve.hold = None;
                match there {
                    Some(Hold::Point(k)) => {
                        self.change(|p| edit::remove(&mut p.lfos[i], k));
                    }
                    _ => {
                        let added = self.change(|p| edit::add(&mut p.lfos[i], edit::snap(x, grid), edit::snap(y, grid)));
                        self.curve.hold = added.map(Hold::Point);
                        if added.is_none() && self.doc.lfos[i].0.len() >= bass_engine::patch::POINTS {
                            self.notify("A curve has at most 32 points", true);
                        }
                    }
                }
            } else {
                self.curve.hold = there;
            }
        }
        if it.held && it.delta != Pos::default() {
            match self.curve.hold {
                Some(Hold::Point(k)) if it.from_press.distance(Pos::default()) > 2.0 => {
                    self.change(|p| edit::move_to(&mut p.lfos[i], k, edit::snap(x, grid), edit::snap(y, grid)));
                }
                Some(Hold::Line(k)) => self.change(|p| edit::bend_by(&mut p.lfos[i], k, -it.delta.y / 90.0)),
                _ => {}
            }
        }
        if it.released {
            self.curve.hold = None;
            self.end_gesture();
        }
        if it.hovered || it.held {
            ui.set_cursor(match self.curve.hold.or_else(|| under(&self.doc.lfos[i], rect, mouse)) {
                Some(Hold::Point(_)) => MouseCursor::Move,
                _ => MouseCursor::NsResize,
            });
        }
        self.hover(ui, area, "Drag points, drag a line up or down to bend it, double click adds or removes a point. Shift: no snapping.");
    }
}

/// What of the curve is under the pointer: a point, else the line there.
fn under(curve: &Curve, rect: Rect, mouse: Pos) -> Option<Hold> {
    let point = edit::point_at(curve, rect, mouse).map(Hold::Point);
    point.or_else(|| edit::line_at(curve, edit::read(rect, mouse).0).map(Hold::Line))
}

/// The curve as a line whose corners and jumps are exact.
fn sampled(curve: &Curve, rect: Rect) -> Vec<Pos> {
    const PER_LINE: usize = 14;
    let mut line = Vec::with_capacity(curve.0.len() * PER_LINE);
    for pair in curve.0.windows(2) {
        let (a, b) = (edit::place(rect, &pair[0]), edit::place(rect, &pair[1]));
        for k in 0..=PER_LINE {
            let u = k as f32 / PER_LINE as f32;
            line.push(Pos::new(a.x + (b.x - a.x) * u, a.y + (b.y - a.y) * bass_engine::curve::bend(u, pair[0].bend)));
        }
    }
    line
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_curve_is_drawn_from_end_to_end_through_all_its_points() {
        let rect = Rect::new(10.0, 10.0, 300.0, 100.0);
        for curve in [Curve::square(), Curve::sine(), Curve::mouth()] {
            let line = sampled(&curve, rect);
            for p in &curve.0 {
                let at = edit::place(rect, p);
                assert!(line.iter().any(|q| q.distance(at) < 0.01), "{p:?}");
            }
        }
        assert!(sampled(&Curve(Vec::new()), rect).is_empty());
    }

    #[test]
    fn a_point_is_taken_before_the_line_it_is_on() {
        let rect = Rect::new(0.0, 0.0, 300.0, 100.0);
        assert_eq!(under(&Curve::triangle(), rect, Pos::new(151.0, 3.0)), Some(Hold::Point(1)));
        assert_eq!(under(&Curve::triangle(), rect, Pos::new(75.0, 80.0)), Some(Hold::Line(0)));
        assert_eq!(under(&Curve(Vec::new()), rect, Pos::new(75.0, 80.0)), None);
    }
}
