//! What moves by itself: the two LFOs, and the matrix that says what moves what.

use super::controls::{param_id, Axis};
use super::look;
use super::Editor;
use raver_engine::matrix::source;
use raver_engine::params::{self, lfo, slot, SLOTS};
use raver_engine::shape::Turns;
use ui_kit::{Color, Pos, Rect, Text, Ui};

const ROW: f32 = 18.0;

impl Editor {
    pub(super) fn lfo_card(&mut self, ui: &mut Ui, rect: Rect, n: usize) {
        let color = look::LFO;
        let first = params::lfo(n);
        let mut inner = self.card(ui, rect, ["LFO 1", "LFO 2"][n], color);
        let top = inner.take_top(ROW);
        self.choice(ui, first + lfo::SHAPE, top.column(0, 2, 4.0), None);
        self.choice(ui, first + lfo::MODE, top.column(1, 2, 4.0), None);
        inner.take_top(5.0);
        let foot = inner.take_bottom(2.0 * ROW + 4.0);
        inner.take_bottom(5.0);
        let synced = self.is_on(first + lfo::SYNC);
        let speed = if synced { first + lfo::RATE } else { first + lfo::HZ };

        ui.well(inner);
        // More turns in the picture the faster it is.
        let quick = if synced { 1.0 - self.position(speed) } else { self.position(speed) };
        let turns = 1.0 + 7.0 * quick;
        let shape = self.get(first + lfo::SHAPE) as usize;
        let it = self.grip(ui, param_id(speed), inner, Some(Axis::new(speed, 1.5 * inner.w)), None);
        let area = inner.inset_xy(2.0, 7.0);
        let y_of = |v: f32| area.center().y - 0.5 * area.h * v;
        ui.p.hline(area.x, area.right(), area.center().y, ui.theme.border);
        let points = 160;
        let line: Vec<Pos> = (0..=points)
            .map(|i| i as f32 / points as f32)
            .map(|u| Pos::new(area.x + area.w * u, y_of(Turns(f64::from(u * turns)).value(shape, n as u32 + 1))))
            .collect();
        ui.p.clipped(inner.inset(1.0), |p| look::glow(p, &line, if it.hovered || it.held { 2.0 } else { 1.6 }, color));
        if self.playing && self.tel.ms.is_some() {
            let now = self.tel.lfos[n];
            let value = Turns(f64::from(now)).value(shape, n as u32 + 1);
            ui.p.circle(Pos::new(area.x + area.w * now / turns, y_of(value)), 3.2, Color::WHITE);
        }
        let speed_row = foot.row(0, 2, 4.0);
        self.switch(ui, first + lfo::SYNC, speed_row.column(0, 2, 4.0), "Tempo", color);
        let place = speed_row.column(1, 2, 4.0);
        if synced {
            self.choice(ui, first + lfo::RATE, place, None);
        } else {
            self.slider(ui, first + lfo::HZ, place, "", color);
        }
        self.slider(ui, first + lfo::FADE, foot.row(1, 2, 4.0), "Fade in", color);
    }

    pub(super) fn matrix_card(&mut self, ui: &mut Ui, rect: Rect) {
        let inner = self.card(ui, rect, "What moves what", Color::hex(0x7fe0d0));
        let style = Text::new(9.0, ui.theme.text_faint);
        ui.p.text_in(Rect::new(rect.right() - 90.0, rect.y + 6.0, 84.0, 14.0), "scaled by", style);
        for n in 0..SLOTS {
            let first = params::slot(n);
            let mut row = inner.row(n, SLOTS, 2.0);
            let clear = row.take_right(row.h);
            row.take_right(3.0);
            let via = row.take_right(78.0);
            row.take_right(4.0);
            let from = row.take_left(84.0);
            let arrow = row.take_left(12.0);
            let to = row.take_left(94.0);
            row.take_left(4.0);
            let what = self.get(first + slot::SOURCE) as usize;
            let used = what != source::NONE && self.get(first + slot::TARGET) >= 1.0;
            let color = look::source_color(what);
            self.choice(ui, first + slot::SOURCE, from, Some(if what == source::NONE { ui.theme.text_faint } else { color }));
            look::arrow(&mut ui.p, arrow.center(), 1.0, if used { color } else { ui.theme.text_faint.alpha(0.5) });
            let dim = Some(if used { ui.theme.text } else { ui.theme.text_faint });
            self.choice(ui, first + slot::TARGET, to, dim);
            self.slider(ui, first + slot::AMOUNT, row, "", if used { color } else { ui.theme.text_faint });
            let scaled = self.get(first + slot::VIA) >= 1.0;
            self.choice(ui, first + slot::VIA, via, Some(if scaled { ui.theme.text } else { ui.theme.text_faint }));
            let any = (0..slot::LEN).any(|k| self.get(first + k) != 0.0);
            if look::icon_button(ui, Ui::id_n(Ui::id("clear-slot"), n), clear, any, look::cross) {
                self.core.params_set(&std::array::from_fn::<_, { slot::LEN }, _>(|k| (first + k, 0.0)));
            }
        }
    }
}
