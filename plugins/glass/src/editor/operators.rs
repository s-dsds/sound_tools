//! One operator: its envelope as a curve, its level and ratio, and the rest as numbers.

use super::controls::{param_id, Axis};
use super::look;
use super::Editor;
use glass_engine::algorithm::Algorithm;
use glass_engine::params::{self, op, SILENT};
use ui_kit::{Align, Pos, Rect, Text, Ui};

const CELL: f32 = 29.0;
const BETWEEN: f32 = 3.0;

/// How wide a stretch of time is drawn: every doubling as wide as the last one.
fn width(ms: f32) -> f32 {
    (1.0 + ms / 4.0).log2()
}

/// The height of a level: 60 dB from the top to the bottom.
fn height(level: f32) -> f32 {
    (1.0 + 20.0 * level.max(1e-6).log10() / 60.0).clamp(0.0, 1.0)
}

impl Editor {
    pub(super) fn operator_card(&mut self, ui: &mut Ui, rect: Rect, n: usize) {
        let at = params::operator(n);
        let a = Algorithm::of(self.get(params::ALGORITHM) as usize);
        let bent: Vec<String> = a.edges.iter().filter(|(from, _)| *from == n).map(|(_, to)| (to + 1).to_string()).collect();
        let quiet = self.get(at + op::LEVEL) <= SILENT;
        let color = if quiet { ui.theme.text_faint } else if bent.is_empty() { look::HEARD } else { look::BENDS };
        let role = if quiet { "off".to_owned() } else if bent.is_empty() { "heard".to_owned() } else { format!("bends {}", bent.join(" ")) };
        let mut inner = self.card(ui, rect, &(n + 1).to_string(), color);
        let head = Rect::new(inner.x + 24.0, rect.y + 6.0, inner.w - 24.0, 14.0);
        ui.p.text_in(head, &role, Text::new(10.5, color).align(Align::Right));

        let grid = inner.take_bottom(5.0 * CELL + 4.0 * BETWEEN);
        inner.take_bottom(5.0);
        let ratio = inner.take_bottom(20.0);
        inner.take_bottom(BETWEEN);
        self.slider(ui, at + op::LEVEL, inner.take_bottom(20.0), "Level", color);
        inner.take_bottom(5.0);
        let fixed = self.is_on(at + op::FIXED);
        self.slider(ui, at + if fixed { op::HZ } else { op::RATIO }, ratio, if fixed { "Frequency" } else { "Ratio" }, color);
        self.curve(ui, inner, n, color);

        let cell = |i: usize| grid.row(i / 3, 5, BETWEEN).column(i % 3, 3, BETWEEN);
        let numbers = [
            (op::FINE, "Fine"), (op::VEL, "Velocity"), (op::RATE, "Key Rate"), (op::LOW, "Low Keys"), (op::HIGH, "High Keys"), (op::PAN, "Pan"),
            (op::DELAY, "Delay"), (op::ATTACK, "Attack"), (op::DECAY1, "Decay 1"), (op::BREAK, "Break"), (op::DECAY2, "Decay 2"),
            (op::SUSTAIN, "Sustain"), (op::RELEASE, "Release"),
        ];
        for (i, (offset, label)) in numbers.into_iter().enumerate() {
            self.number(ui, at + offset, cell(i), label);
        }
        let last = cell(13);
        self.switch(ui, at + op::FIXED, Rect { w: 2.0 * last.w + BETWEEN, ..last }, "Fixed Frequency", color);
    }

    /// The envelope; dragged, it moves the turning point between the two falls.
    fn curve(&mut self, ui: &mut Ui, rect: Rect, n: usize, color: ui_kit::Color) {
        let at = params::operator(n);
        ui.well(rect);
        let id = Ui::id_n(Ui::id("curve"), param_id(at) as usize);
        let it = self.grip(ui, id, rect, Some(Axis::new(at + op::DECAY1, 260.0)), Some(Axis::new(at + op::BREAK, rect.h)));
        let get = |offset: usize| self.get(at + offset);
        let area = rect.inset(5.0);
        // From level to level a fall takes its part of the time for 60 dB.
        let (top, broken, sustain) = (1.0f32, height(get(op::BREAK)), height(get(op::SUSTAIN)));
        let times = [
            get(op::DELAY), get(op::ATTACK), (top - broken) * get(op::DECAY1), (broken - sustain).abs() * get(op::DECAY2), 60.0,
            sustain * get(op::RELEASE),
        ];
        let widths = times.map(width);
        // The whole width holds what is long; what is short leaves some of it empty.
        let scale = area.w / widths.iter().sum::<f32>().max(26.0);
        let mut x = area.x;
        let mut line = vec![Pos::new(x, area.bottom())];
        for (w, level) in widths.into_iter().zip([0.0, top, broken, sustain, sustain, 0.0]) {
            x += w * scale;
            line.push(Pos::new(x, area.bottom() - level * area.h));
        }
        look::glow(&mut ui.p, &line, if it.hovered { 2.0 } else { 1.6 }, color);
        if self.playing && self.tel.ops[n] > 0.0 {
            let y = area.bottom() - height(self.tel.ops[n]) * area.h;
            ui.p.hline(area.x, area.right(), y, look::LEVEL.alpha(0.8));
        }
    }
}
