//! What moves from the start of the note: pitch, scream, bend, chop; and how keys play it.

use super::controls::Axis;
use super::look;
use super::Editor;
use stomp_engine::params::*;
use stomp_engine::shape::{smooth, Drops};
use ui_kit::{Pos, Rect, Ui};

impl Editor {
    /// Sliders in a grid of `columns`.
    fn grid(&mut self, ui: &mut Ui, area: Rect, columns: usize, color: ui_kit::Color, all: &[(usize, &str)]) {
        let rows = all.len().div_ceil(columns);
        for (i, (index, label)) in all.iter().enumerate() {
            let cell = area.row(i / columns, rows, 4.0).column(i % columns, columns, 4.0);
            self.slider(ui, *index, cell, label, color);
        }
    }

    pub(super) fn pitch_card(&mut self, ui: &mut Ui, rect: Rect) {
        let color = look::PITCH;
        let mut rest = self.card(ui, rect, "Pitch: two falls to the note", color);
        let sliders = rest.take_bottom(42.0);
        rest.take_bottom(5.0);
        self.grid(ui, sliders, 2, color, &[(DROP1, "Drop 1"), (DROP1_TIME, "in"), (DROP2, "Drop 2"), (DROP2_TIME, "in")]);
        ui.well(rest);
        let it = self.grip(ui, Ui::id("falls"), rest, Some(Axis::new(DROP2_TIME, rest.w)), Some(Axis::new(DROP1, 2.0 * rest.h)));
        let secs = |e: &Self, i: usize| f64::from(e.get(i)) / 1000.0;
        let of = |e: &Self, i: usize| f64::from(e.get(i));
        let drops = Drops { fast: (of(self, DROP1), secs(self, DROP1_TIME)), slow: (of(self, DROP2), secs(self, DROP2_TIME)) };
        let area = rest.inset_xy(4.0, 4.0);
        let line: Vec<Pos> = (0..=120)
            .map(|i| i as f32 / 120.0)
            // A fifth of a second, 96 semitones.
            .map(|u| Pos::new(area.x + area.w * u, area.bottom() - area.h * (drops.at(0.2 * f64::from(u)) / 96.0) as f32))
            .collect();
        look::glow(&mut ui.p, &line, if it.hovered { 2.0 } else { 1.6 }, color);
    }

    pub(super) fn scream_card(&mut self, ui: &mut Ui, rect: Rect) {
        let color = look::SCREAM;
        let mut rest = self.card(ui, rect, "Scream", color);
        let place = Rect::new(rect.right() - 148.0, rect.y + 4.0, 140.0, 17.0);
        self.segments(ui, SCREAM_PLACE, place, &PLACES, color);
        let sliders = rest.take_right(170.0);
        rest.take_right(6.0);
        let all = [(SCREAM_GAIN, "Gain"), (SCREAM_FROM, "From"), (SCREAM_TO, "To"), (SCREAM_TIME, "Time"), (SCREAM_Q, "Width")];
        self.grid(ui, sliders, 1, color, &all);
        ui.well(rest);
        let up = Some(Axis::new(SCREAM_TO, rest.h));
        let it = self.grip(ui, Ui::id("scream-way"), rest, Some(Axis::new(SCREAM_TIME, rest.w)), up);
        let area = rest.inset_xy(5.0, 6.0);
        let height = |hz: f32| area.bottom() - area.h * (hz / 100.0).log10() / 80f32.log10();
        let (from, to, time) = (self.get(SCREAM_FROM), self.get(SCREAM_TO), self.get(SCREAM_TIME));
        let line: Vec<Pos> = (0..=60)
            .map(|i| i as f32 / 60.0)
            .map(|u| {
                let way = smooth(f64::from(400.0 * u / time)) as f32;
                Pos::new(area.x + area.w * u, height(from * (to / from).powf(way)))
            })
            .collect();
        // As thick as it is loud.
        ui.p.clipped(rest.inset(1.0), |p| p.polyline(&line, 1.0 + 0.6 * self.get(SCREAM_GAIN), color.alpha(0.25)));
        look::glow(&mut ui.p, &line, if it.hovered { 2.0 } else { 1.6 }, color);
        if self.playing && self.tel.scream > 0.0 && self.tel.ms < 400.0 {
            look::handle(&mut ui.p, Pos::new(area.x + area.w * self.tel.ms / 400.0, height(self.tel.scream)), color, true);
        }
    }

    pub(super) fn bend_card(&mut self, ui: &mut Ui, rect: Rect) {
        let rest = self.card(ui, rect, "Bend", look::PITCH);
        self.grid(ui, rest, 1, look::PITCH, &[(BEND_TO, "To"), (BEND_START, "Start"), (BEND_TIME, "Time")]);
    }

    pub(super) fn chop_card(&mut self, ui: &mut Ui, rect: Rect) {
        let color = look::CHOP;
        let mut rest = self.card(ui, rect, "Chop the tail", color);
        let row = rest.take_top(24.0);
        self.slider(ui, CHOP_DEPTH, row, "Depth", color);
        rest.take_top(6.0);
        let row = rest.take_top(24.0);
        self.choice(ui, CHOP_RATE, row, Some(color));
    }

    pub(super) fn playing_card(&mut self, ui: &mut Ui, rect: Rect) {
        let color = look::OUT;
        let rest = self.card(ui, rect, "Playing", color);
        let cell = |row: usize, column: usize| rest.row(row, 3, 4.0).column(column, 2, 4.0);
        let shot = self.is_on(ONE_SHOT);
        self.switch(ui, ONE_SHOT, cell(0, 0), if shot { "One shot" } else { "As held" }, color);
        self.slider(ui, LENGTH, cell(0, 1), "Length", if shot { color } else { ui.theme.text_faint });
        self.segments(ui, TIED_MODE, cell(1, 0), &["Slide", "Kick"], color);
        self.slider(ui, GLIDE, cell(1, 1), "Glide", if shot { ui.theme.text_faint } else { color });
        self.slider(ui, RELEASE, Rect { w: rest.w, ..cell(2, 0) }, "Release", color);
    }
}
