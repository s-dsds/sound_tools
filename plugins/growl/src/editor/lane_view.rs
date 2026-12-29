//! The wobble lane: a pattern of wobbles drawn as they will be heard, and what changes the step
//! that is selected.

use super::lane_edit::{self, Edge, Follower, Tool, PATTERNS};
use super::look::{self, INK, LIME};
use super::Editor;
use crate::core::RATE_KEY_NAMES;
use bass_engine::curve::Compiled;
use bass_engine::lanes;
use bass_engine::params::{wobble, RATE_BEATS, RATE_LABELS, WOBBLE};
use bass_engine::patch::{Wobble, WobbleShape, WobbleStep};
use std::sync::LazyLock;
use ui_kit::{Align, Color, MouseCursor, Pos, Rect, Text, Ui};

/// The wobble shapes as the engine plays them.
static SHAPES: LazyLock<[Compiled; 8]> = LazyLock::new(|| std::array::from_fn(|i| Compiled::new(&WobbleShape::ALL[i].curve())));
/// What the choices of `wobble::SPEEDS` do.
const SPEEDS: [f64; 5] = [0.25, 0.5, 1.0, 2.0, 4.0];

#[derive(Default)]
pub(super) struct View {
    selected: usize,
    pub drag: Option<(usize, Edge)>,
    follower: Follower,
}

const TOOLS: [(Tool, &str, f32, &str); 5] = [
    (Tool::Add, "+ Step", 50.0, "Adds a plain wobble after the selected step."),
    (Tool::Duplicate, "Copy", 40.0, "The selected step once more."),
    (Tool::Split, "Split", 40.0, "Cuts the selected step in two halves."),
    (Tool::Twice, "x 2", 32.0, "The whole pattern twice, to change the second half."),
    (Tool::Delete, "Delete", 46.0, "Removes the selected step."),
];

impl Editor {
    pub(super) fn lane_view(&mut self, ui: &mut Ui, area: Rect) {
        let mut rest = area;
        self.lane_tools(ui, rest.take_top(20.0));
        rest.take_top(6.0);
        let grids = rest.take_bottom(72.0);
        rest.take_bottom(7.0);
        let knobs = rest.take_right(140.0);
        rest.take_right(6.0);
        self.lane_steps(ui, rest);
        self.lane_side(ui, knobs);
        if self.ready_made().is_some() {
            self.ready_made_note(ui, grids);
        } else {
            self.step_grids(ui, grids);
        }
    }

    /// The ready-made lane that plays instead of the patch's own, if one is chosen.
    fn ready_made(&self) -> Option<&'static Wobble> {
        lanes::lane(self.core.params.get(WOBBLE.at(0, wobble::LANE)) as usize)
    }

    /// The steps of the lane that plays.
    fn lane_playing(&self) -> Vec<WobbleStep> {
        self.ready_made().unwrap_or(&self.doc.wobble).0.clone()
    }

    /// In the place of the step's settings while a ready-made lane plays: the way to change it.
    fn ready_made_note(&mut self, ui: &mut Ui, area: Rect) {
        let mut rest = area;
        rest.take_top(15.0);
        let text = "A ready-made lane plays, not the one drawn for this sound. Songs can switch lanes while they play.";
        ui.p.text_in(rest.take_top(18.0), text, Text::new(11.5, ui.theme.text_dim));
        rest.take_top(6.0);
        let button = rest.take_top(22.0).take_left(150.0);
        if look::small_button(ui, Ui::id("lane-adopt"), button, "Copy it to draw on", None) {
            if let Some(lane) = self.ready_made() {
                self.lane.selected = 0;
                self.change(|p| p.wobble = lane.clone());
                self.core.param_set(WOBBLE.at(0, wobble::LANE), 0.0);
            }
        }
        self.hover(ui, button, "Puts this lane in the place of the sound's own, where it can be changed.");
    }

    fn lane_tools(&mut self, ui: &mut Ui, area: Rect) {
        let mut row = area;
        let id = Ui::id("lane-tool");
        let patterns = row.take_left(82.0);
        let menu = Ui::id("lane-patterns");
        if look::select_box(ui, menu, patterns, "Patterns") {
            ui.open_menu(menu, patterns, PATTERNS.iter().map(|(name, _)| (*name).to_owned()).collect(), None);
        }
        if let Some(lane) = ui.menu_result(menu).and_then(lane_edit::pattern) {
            self.lane.selected = 0;
            self.change(|p| p.wobble = lane);
            self.core.param_set(WOBBLE.at(0, wobble::LANE), 0.0);
        }
        self.hover(ui, patterns, "Ready-made patterns to start from.");
        row.take_left(8.0);
        let at = self.lane.selected;
        let own = self.ready_made().is_none();
        let mut chosen = None;
        for (i, (tool, name, w, hint)) in TOOLS.into_iter().enumerate() {
            let rect = row.take_left(w);
            row.take_left(3.0);
            let live = own && lane_edit::can(&self.doc.wobble, at, tool);
            if live && look::small_button(ui, Ui::id_n(id, i), rect, name, None) {
                chosen = Some(tool);
            } else if !live {
                ui.p.rrect(rect, ui.theme.radius - 1.0, ui.theme.control.alpha(0.4));
                ui.p.text_in(rect, name, Text::new(11.0, ui.theme.text_faint.alpha(0.6)).align(Align::Center));
            }
            self.hover(ui, rect, hint);
        }
        for (i, (tool, way)) in [(Tool::Earlier, -1.0), (Tool::Later, 1.0)].into_iter().enumerate() {
            let rect = row.take_left(22.0);
            row.take_left(3.0);
            let live = own && lane_edit::can(&self.doc.wobble, at, tool);
            if look::icon_button(ui, Ui::id_n(id, 20 + i), rect, live, |p, c, color| look::arrow(p, c, way, color)) {
                chosen = Some(tool);
            }
            self.hover(ui, rect, "Moves the selected step earlier or later.");
        }
        if let Some(tool) = chosen {
            self.lane.selected = self.change(|p| lane_edit::apply(&mut p.wobble, at, tool));
        }
        let first = WOBBLE.at(0, 0);
        self.switch(ui, first + wobble::KEYS, row.take_right(82.0), "Rate keys");
        row.take_right(8.0);
        self.choice(ui, first + wobble::SPEED, row.take_right(58.0));
        row.take_right(4.0);
        self.choice(ui, first + wobble::MODE, row.take_right(68.0));
        row.take_right(4.0);
        self.choice(ui, first + wobble::LANE, row.take_right(116.0));
    }

    /// Smooth, Depth and Shift, and the rate key held.
    fn lane_side(&mut self, ui: &mut Ui, area: Rect) {
        let t = ui.theme;
        let first = WOBBLE.at(0, 0);
        let mut rest = area;
        self.knob_row(ui, first, rest.take_top(62.0), &[(wobble::SMOOTH, "Smooth"), (wobble::DEPTH, "Depth"), (wobble::SHIFT, "Shift")]);
        rest.take_top(6.0);
        let held = self.tel.wobble_key.filter(|_| self.playing).and_then(|k| RATE_KEY_NAMES.get(usize::from(k)));
        let plate = rest.take_top(28.0);
        match held {
            Some(name) => {
                ui.p.rrect(plate, t.radius, LIME);
                ui.p.text_in(plate, &format!("Key {name}"), Text::new(13.0, INK).bold().align(Align::Center));
            }
            None => {
                ui.p.rrect_stroke(plate, t.radius, 1.0, t.border);
                let text = if self.core.rate_keys() { "no rate key" } else { "keys off" };
                ui.p.text_in(plate, text, Text::new(10.5, t.text_faint).align(Align::Center));
            }
        }
        self.hover(ui, plate, "Hold a key from C6 to B6 to play the speed of the wobble by hand, over the pattern.");
    }

    /// How far Rate Shift moves the speeds just now, in entries of the list.
    fn rate_shift(&self) -> isize {
        let index = WOBBLE.at(0, wobble::SHIFT);
        self.core.params.def(index).from_normalized(f64::from(self.live(index))).round() as isize
    }

    /// Beats from the start of the lane to the playhead.
    fn lane_playhead(&mut self) -> Option<f64> {
        if !self.playing {
            self.lane.follower.restart();
            return None;
        }
        let steps = self.lane_playing();
        let at = usize::from(self.tel.wobble_step).min(steps.len().checked_sub(1)?);
        let speed = SPEEDS[(self.core.params.get(WOBBLE.at(0, wobble::SPEED)) as usize).min(4)];
        let cycle = match self.tel.wobble_key {
            Some(key) => RATE_KEY_NAMES.get(usize::from(key)).and_then(|n| RATE_LABELS.iter().position(|l| l == n)).map_or(1.0, |i| RATE_BEATS[i]),
            None => lane_edit::beats(shifted(steps[at].rate, self.rate_shift())) / speed,
        };
        self.lane.follower.follow(at, self.tel.wobble_phase.clamp(0.0, 1.0), cycle);
        let start: f64 = steps[..at].iter().map(|s| lane_edit::beats(s.length)).sum();
        let length = lane_edit::beats(steps[at].length);
        Some(start + self.lane.follower.beats.clamp(0.0, length * 0.999))
    }

    fn lane_steps(&mut self, ui: &mut Ui, area: Rect) {
        let t = ui.theme;
        ui.p.rrect(area, t.radius, t.well);
        let steps = self.lane_playing();
        let own = self.ready_made().is_none();
        self.lane.selected = self.lane.selected.min(steps.len().saturating_sub(1));
        let total = lane_edit::total_beats(&steps);
        let inner = area.inset_xy(2.0, 2.0);
        let wave = Rect::new(inner.x, inner.y + 15.0, inner.w, inner.h - 21.0);
        let playing_step = self.playing.then_some(usize::from(self.tel.wobble_step));

        // The ruling: beats, and bars stronger.
        let gap = lane_edit::ruling(total);
        for i in 1..(total / gap).ceil() as usize {
            let beat = i as f64 * gap;
            let x = inner.x + inner.w * (beat / total) as f32;
            let strength = if beat % 4.0 == 0.0 { 1.0 } else if beat % 1.0 == 0.0 { 0.75 } else { 0.35 };
            ui.p.vline(x, inner.y, inner.bottom(), t.border.alpha(strength));
        }

        let first = WOBBLE.at(0, 0);
        let depth = self.live(first + wobble::DEPTH);
        let smooth = self.live(first + wobble::SMOOTH);
        let speed = SPEEDS[(self.core.params.get(first + wobble::SPEED) as usize).min(4)];
        let shift = self.rate_shift();
        for (i, (step, (from, to))) in steps.iter().zip(lane_edit::spans(&steps)).enumerate() {
            let cell = Rect::new(inner.x + inner.w * from, inner.y, inner.w * (to - from), inner.h);
            let on = own && i == self.lane.selected;
            if on {
                ui.p.rrect(cell.inset_xy(1.0, 0.0), 3.0, LIME.alpha(0.1));
            }
            let line = step_line(Rect::new(cell.x, wave.y, cell.w, wave.h), &WobbleStep { rate: shifted(step.rate, shift), ..*step }, speed, smooth, depth);
            let lit = playing_step == Some(i);
            let color = if on || lit { LIME } else { LIME.mix(t.panel, 0.4) };
            look::fill_to(&mut ui.p, &line, wave.bottom(), (wave.y, wave.bottom()), color.alpha(if on { 0.42 } else { 0.24 }));
            ui.p.polyline(&line, 1.7, color);
            if i > 0 {
                ui.p.vline(cell.x, cell.y, cell.bottom(), t.text_faint.alpha(0.7));
            }
            let label = Rect::new(cell.x + 6.0, cell.y + 1.0, cell.w - 8.0, 13.0);
            let rate = RATE_LABELS[usize::from(step.rate).min(RATE_LABELS.len() - 1)];
            if cell.w > 26.0 {
                look::text_in(&mut ui.p, label, rate, Text::new(11.0, if on { LIME } else { t.text_dim }).bold());
            }
            if on {
                ui.p.rrect_stroke(cell.inset_xy(1.0, 0.0), 3.0, 1.3, LIME);
            }
        }
        if own {
            self.lane_pointer(ui, inner, wave, &steps);
        }
        if let Some(beat) = self.lane_playhead() {
            let x = inner.x + inner.w * (beat / total) as f32;
            ui.p.rect(Rect::new(x - 3.0, inner.y, 7.0, inner.h), Color::WHITE.alpha(0.12));
            ui.p.vline(x, inner.y, inner.bottom(), Color::WHITE);
        }
    }

    /// Clicks select, drags move the nearer end of the wobble, the wheel changes its speed.
    fn lane_pointer(&mut self, ui: &mut Ui, area: Rect, wave: Rect, steps: &[WobbleStep]) {
        let it = ui.interact(Ui::id("lane"), area);
        let mouse = ui.input.mouse;
        let under = lane_edit::step_at(steps, (mouse.x - area.x) / area.w);
        let height = ((wave.bottom() - mouse.y) / wave.h).clamp(0.0, 1.0);
        if let (true, Some(i)) = (it.pressed, under) {
            self.lane.selected = i;
            self.begin_gesture();
            if it.double {
                self.change(|p| {
                    if let Some(s) = p.wobble.0.get_mut(i) {
                        (s.low, s.high) = (0.0, 1.0);
                    }
                });
            } else {
                self.lane.drag = Some((i, lane_edit::edge_at(&steps[i], height)));
            }
        }
        if let Some((i, edge)) = self.lane.drag {
            if it.held && it.delta.y != 0.0 && it.from_press.y.abs() > 3.0 {
                self.change(|p| {
                    if let Some(s) = p.wobble.0.get_mut(i) {
                        // Whole percents: easy to get two steps alike.
                        let to = (height * 100.0).round() / 100.0;
                        match edge {
                            Edge::Low => s.low = to,
                            Edge::High => s.high = to,
                        }
                    }
                });
            }
            if let Some(s) = self.doc.wobble.0.get(i) {
                self.hint = format!("Step {}: from {:.0} % to {:.0} %", i + 1, s.low * 100.0, s.high * 100.0);
            }
        }
        if it.released {
            self.lane.drag = None;
            self.end_gesture();
        }
        if it.hovered || it.held {
            ui.set_cursor(MouseCursor::NsResize);
        }
        if let (true, Some(i)) = (it.hovered && !it.held && ui.input.wheel.y != 0.0, under) {
            self.lane.selected = i;
            let up = ui.input.wheel.y > 0.0;
            self.change(|p| {
                let Some(s) = p.wobble.0.get_mut(i) else { return };
                s.rate = if up { (s.rate + 1).min(RATE_LABELS.len() as u8 - 1) } else { s.rate.saturating_sub(1) };
            });
        }
        if !it.held {
            self.hover(ui, area, "Click a step to select it, drag up or down for how far it opens, wheel for its speed, double click for the full range.");
        }
    }

    /// Speed, length and shape of the selected step.
    fn step_grids(&mut self, ui: &mut Ui, area: Rect) {
        let at = self.lane.selected;
        let Some(step) = self.doc.wobble.0.get(at).copied() else { return };
        const GRID_W: f32 = 296.0;
        let mut rest = area;
        let speed = rest.take_left(GRID_W);
        rest.take_left(12.0);
        let length = rest.take_left(GRID_W);
        rest.take_left(12.0);
        if let Some(rate) = self.rate_grid(ui, speed, "WOBBLE SPEED", "step-rate", step.rate, LIME) {
            self.set_step(at, |s| s.rate = rate);
        }
        self.hover(ui, speed, "How fast the selected step wobbles. Rows: straight, dotted, triplets.");
        if let Some(rate) = self.rate_grid(ui, length, "STEP LENGTH", "step-length", step.length, ui.theme.text) {
            self.set_step(at, |s| s.length = rate);
        }
        self.hover(ui, length, "How long the selected step is. Rows: straight, dotted, triplets.");

        look::heading(ui, rest.take_top(13.0), "SHAPE");
        rest.take_top(2.0);
        let t = ui.theme;
        for (i, shape) in WobbleShape::ALL.into_iter().enumerate() {
            let rect = rest.row(i / 4, 2, 3.0).column(i % 4, 4, 3.0);
            let on = step.shape == shape;
            let it = ui.interact(Ui::id_n(Ui::id("step-shape"), i), rect);
            ui.p.rrect(rect, t.radius - 1.0, if on { LIME } else if it.hovered { t.control_hover } else { t.control });
            let icon = rect.centered(26.0_f32.min(rect.w - 6.0), rect.h - 13.0);
            let line: Vec<f32> = (0..=24).map(|k| SHAPES[i].eval((k as f32 / 24.0).min(0.999), 0.0, true)).collect();
            ui.p.polyline(&look::trace(icon, &line), 1.7, if on { INK } else { t.text });
            if it.hovered {
                ui.set_cursor(MouseCursor::Hand);
            }
            if it.clicked {
                self.set_step(at, |s| s.shape = shape);
            }
            let hint = match shape {
                WobbleShape::Mouth => "Mouth: opens fast, stays, closes. The yoi.",
                WobbleShape::Open => "Open: stays open for the whole step.",
                WobbleShape::Closed => "Closed: stays shut for the whole step, a rest.",
                WobbleShape::Down => "Down: opens at once and closes slowly.",
                WobbleShape::Up => "Up: opens slowly and shuts.",
                other => other.name(),
            };
            self.hover(ui, rect, hint);
        }
    }

    fn set_step(&mut self, at: usize, edit: impl FnOnce(&mut WobbleStep)) {
        self.change(|p| {
            if let Some(step) = p.wobble.0.get_mut(at) {
                edit(step);
            }
        });
    }

    /// Every note length as a button. Returns the one clicked.
    fn rate_grid(&mut self, ui: &mut Ui, area: Rect, title: &str, id: &str, current: u8, color: Color) -> Option<u8> {
        let t = ui.theme;
        let mut rest = area;
        look::heading(ui, rest.take_top(13.0), title);
        rest.take_top(2.0);
        let mut picked = None;
        for row in 0..3 {
            for column in 0..lane_edit::COLUMNS {
                let Some(rate) = lane_edit::rate_at(column, row) else { continue };
                let rect = rest.row(row, 3, 2.0).column(column, lane_edit::COLUMNS, 2.0);
                let on = rate == current;
                let it = ui.interact(Ui::id_n(Ui::id(id), usize::from(rate)), rect);
                ui.p.rrect(rect, 3.0, if on { color } else if it.hovered { t.control_hover } else { t.control });
                let dim = if row == 0 { t.text } else { t.text_dim };
                let style = Text { bold: on, ..Text::new(10.5, if on { INK } else { dim }) };
                ui.p.text_in(rect, RATE_LABELS[usize::from(rate)], style.align(Align::Center));
                if it.hovered {
                    ui.set_cursor(MouseCursor::Hand);
                }
                if it.clicked {
                    picked = Some(rate);
                }
            }
        }
        picked
    }
}

/// The speed `by` entries further down the list, as the engine moves it.
fn shifted(rate: u8, by: isize) -> u8 {
    usize::from(rate).saturating_add_signed(by).min(RATE_BEATS.len() - 1) as u8
}

/// The wobbles of a step as a line in `rect`.
fn step_line(rect: Rect, step: &WobbleStep, speed: f64, smooth: f32, depth: f32) -> Vec<Pos> {
    let cycles = (lane_edit::beats(step.length) / lane_edit::beats(step.rate) * speed) as f32;
    let shape = &SHAPES[step.shape as usize];
    let points = (rect.w / 1.3).max(8.0) as usize;
    let levels: Vec<f32> = (0..=points)
        .map(|i| {
            // The last point still belongs to this step.
            let phase = (cycles * i as f32 / points as f32).min(cycles - 1e-4).max(0.0).fract();
            (step.low + (step.high - step.low) * shape.eval(phase, smooth, true)) * depth
        })
        .collect();
    look::trace(rect, &levels)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shifted_speed_stays_in_the_list() {
        assert_eq!((shifted(5, 3), shifted(5, -9), shifted(20, 1), shifted(255, 0)), (8, 0, 20, 20));
    }

    #[test]
    fn a_step_is_drawn_between_its_ends_and_opens_as_often_as_it_wobbles() {
        let rect = Rect::new(0.0, 0.0, 400.0, 100.0);
        let step = WobbleStep { length: 9, rate: 15, shape: WobbleShape::Sine, low: 0.2, high: 0.8 };
        let line = step_line(rect, &step, 1.0, 0.0, 1.0);
        assert!(line.iter().all(|p| p.y >= 19.9 && p.y <= 80.1));
        let tops = line.windows(3).filter(|w| w[1].y < w[0].y && w[1].y <= w[2].y).count();
        assert_eq!(tops, 4, "1/16 wobbles in 1/4");
        assert!(!step_line(Rect::default(), &step, 4.0, 1.0, 0.0).is_empty());
    }
}
