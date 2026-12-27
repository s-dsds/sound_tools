//! The organ itself: nine drawbars and the wave they add up to, or the tabs of the combo.

use super::look::{self, COAL, CREAM, GOLD, INK, RUST};
use super::Editor;
use bubble_engine::params::*;
use bubble_engine::wheels::{bar_level, FOOTAGES};
use std::f32::consts::TAU;
use ui_kit::{Align, Color, Pos, Rect, Text, Ui};

/// Height of the wave over the drawbars, and of a cap.
const WAVE_H: f32 = 58.0;
const CAP_H: f32 = 34.0;

const LABELS: [&str; BARS] = ["16", "5 \u{2153}", "8", "4", "2 \u{2154}", "2", "1 \u{2157}", "1 \u{2153}", "1"];

/// Under the key and a fifth over it in rust, octaves in cream, the others dark.
fn cap_color(bar: usize) -> Color {
    match bar {
        0 | 1 => RUST,
        2 | 3 | 5 | 8 => CREAM,
        _ => COAL,
    }
}

/// Where the drawbars are in the organ's panel, and the rail of one of them.
pub(super) fn bars_area(inside: Rect) -> Rect {
    let mut area = inside;
    area.take_top(WAVE_H + 10.0);
    area.take_bottom(38.0);
    area
}

pub(super) fn cap_rect(area: Rect, bar: usize, step: f32) -> Rect {
    let column = area.column(bar, BARS, 6.0);
    Rect::new(column.x, column.y + 4.0 + (column.h - CAP_H - 4.0) * step / 8.0, column.w, CAP_H)
}

impl Editor {
    pub(super) fn organ(&mut self, ui: &mut Ui, rect: Rect) {
        let combo = self.is_on(MODEL);
        let inside = Self::panel(ui, rect, if combo { "TABS" } else { "DRAWBARS" });
        self.wave(ui, Rect::new(inside.x, inside.y, inside.w, WAVE_H), combo);
        let mut foot = Rect::new(inside.x, inside.bottom() - 28.0, inside.w, 28.0);
        if combo {
            self.tabs(ui, bars_area(inside));
            let sliders = [(REED, "Flute to Reed"), (COMBO_DRIFT, "Drift"), (CLICK, "Key Click")];
            for (i, (index, label)) in sliders.into_iter().enumerate() {
                self.slider(ui, foot.column(i, 3, 18.0), index, label, GOLD);
            }
        } else {
            self.drawbars(ui, bars_area(inside));
            let left = foot.take_left(foot.w * 0.5 - 9.0);
            foot.take_left(18.0);
            self.slider(ui, left, LEAK, "Leakage", GOLD);
            self.slider(ui, foot, CLICK, "Key Click", GOLD);
        }
    }

    fn drawbars(&mut self, ui: &mut Ui, area: Rect) {
        for bar in 0..BARS {
            let index = BAR_16 + bar;
            let column = area.column(bar, BARS, 6.0);
            let travel = area.h - CAP_H - 4.0;
            let it = self.drag(ui, TABLE[index].spec.key, column, &[(index, 0.0, 1.0 / travel)]);
            let step = self.value(index);
            let cap = cap_rect(area, bar, step);
            let color = cap_color(bar);
            let silent = bar == BARS - 1 && self.is_on(PERC_ON);
            // The slot, and the stem that comes out of it with its numbers.
            ui.p.rrect(Rect::new(column.center().x - 3.0, column.y, 6.0, column.h), 3.0, ui.theme.well);
            let stem = Rect::new(column.x + 7.0, column.y, column.w - 14.0, (cap.y - column.y + 4.0).max(0.0));
            ui.p.rrect(stem, 2.0, Color::hex(0xb9ae9a).mix(INK, if silent { 0.6 } else { 0.25 }));
            for n in 1..=step as u32 {
                let y = cap.y - (n as f32 - 0.5) * travel / 8.0;
                let number = (step as u32 + 1 - n).to_string();
                ui.p.text(Pos::new(column.center().x, y), &number, Text::new(10.0, INK).align(Align::Center));
            }
            let lit = it.hovered || it.held;
            ui.p.shadow(cap, 4.0, 6.0, Color::BLACK.alpha(0.5));
            let top = if lit { color.mix(Color::WHITE, 0.25) } else { color.mix(Color::WHITE, 0.08) };
            ui.p.rrect_gradient(cap, 5.0, top, color.mix(INK, 0.28));
            let ink = if color == CREAM { INK } else { Color::WHITE };
            look::centred(ui, cap, LABELS[bar], 12.5, if silent { ink.alpha(0.45) } else { ink });
            if silent && it.hovered {
                self.hint = "1'  \u{b7}  Silent while the percussion is on: they share a contact.".into();
            }
        }
    }

    fn tabs(&mut self, ui: &mut Ui, area: Rect) {
        for (tab, (label, color)) in [("16'", RUST), ("8'", CREAM), ("4'", CREAM), ("Mixture", GOLD)].into_iter().enumerate() {
            let index = TAB_16 + tab;
            let rect = area.column(tab, TABS, 12.0);
            let before = self.value(index);
            let it = self.drag(ui, TABLE[index].spec.key, rect, &[(index, 0.0, -1.0 / (rect.h - 20.0))]);
            if it.clicked && it.from_press.x.hypot(it.from_press.y) < 3.0 && !it.double {
                // Tipped like a rocker.
                self.core.param_set(index, if before > 0.0 { 0.0 } else { 8.0 });
            }
            let level = self.value(index) / 8.0;
            let lit = it.hovered || it.held;
            ui.p.rrect(rect, 8.0, ui.theme.well);
            let body = rect.inset(4.0);
            // A rocker: the lower half comes forward as it is switched on.
            let hinge = body.y + body.h * (0.32 + 0.3 * level);
            let (up, down) = (color.mix(INK, 0.35 + 0.35 * level), color.mix(INK, 0.55 - 0.5 * level));
            ui.p.rrect(Rect::new(body.x, body.y, body.w, body.h), 6.0, down);
            ui.p.rrect(Rect::new(body.x, body.y, body.w, hinge - body.y), 6.0, up);
            ui.p.hline(body.x + 4.0, body.right() - 4.0, hinge, INK.alpha(0.6));
            for n in 1..=8 {
                let y = body.bottom() - 12.0 - (n as f32 - 1.0) * 7.0;
                let on = n as f32 <= level * 8.0 + 0.01;
                ui.p.rrect(Rect::new(body.right() - 18.0, y, 10.0, 4.0), 1.5, if on { ui.theme.accent } else { INK.alpha(0.45) });
            }
            let words = Color::WHITE.mix(INK, if color == RUST { 0.0 } else { 1.0 });
            let text = if level > 0.0 { words } else { ui.theme.text };
            look::centred(ui, Rect::new(body.x, body.y + 8.0, body.w, 24.0), label, 16.0, text);
            if lit {
                ui.p.rrect_stroke(rect, 8.0, 1.5, ui.theme.accent);
            }
        }
    }

    /// One turn of the lowest tone, as the bars or tabs add it up.
    fn wave(&mut self, ui: &mut Ui, rect: Rect, combo: bool) {
        ui.well(rect);
        let reed = self.value(REED);
        let mut parts: Vec<(f32, f32, bool)> = Vec::new();
        if combo {
            let ranks = [(0, -12, 1.0), (1, 0, 1.0), (2, 12, 0.9), (3, 19, 0.6), (3, 24, 0.55), (3, 28, 0.35), (3, 36, 0.4)];
            for (tab, up, level) in ranks {
                parts.push(((up as f32 / 12.0).exp2(), bar_level(self.value(TAB_16 + tab)) * level, true));
            }
        } else {
            let last = if self.is_on(PERC_ON) { BARS - 1 } else { BARS };
            parts.extend((0..last).map(|bar| ((FOOTAGES[bar] as f32 / 12.0).exp2(), bar_level(self.value(BAR_16 + bar)), false)));
        }
        let points = rect.w as usize / 2;
        let turn = |i: usize| i as f32 / points as f32 * 4.0;
        let values: Vec<f32> = (0..=points)
            .map(|i| {
                let one = |&(ratio, level, square): &(f32, f32, bool)| {
                    let x = ratio * turn(i);
                    let round = (TAU * x).sin();
                    // The reed is close to a falling line.
                    if square { level * (round + (0.8 - 1.6 * x.fract() - round) * reed) } else { level * round }
                };
                parts.iter().map(one).sum()
            })
            .collect();
        let top = values.iter().fold(1.0f32, |m, v| m.max(v.abs()));
        let middle = rect.center().y;
        ui.p.hline(rect.x + 6.0, rect.right() - 6.0, middle, ui.theme.border);
        let line: Vec<Pos> = values
            .iter()
            .enumerate()
            .map(|(i, v)| {
                let x = rect.x + 6.0 + (rect.w - 12.0) * i as f32 / points as f32;
                Pos::new(x, middle - v / top * (rect.h * 0.5 - 6.0))
            })
            .collect();
        ui.p.polyline(&line, 1.6, ui.theme.accent);
    }
}
