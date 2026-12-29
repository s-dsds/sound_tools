//! The cards of the chain beside the three stages: punch, click, tail with sub, out.

use super::controls::Axis;
use super::look;
use super::Editor;
use stomp_engine::params::*;
use stomp_engine::Cut;
use ui_kit::{Color, Pos, Rect, Text, Ui};

pub(super) const ROW: f32 = 19.0;
pub(super) const BETWEEN: f32 = 4.0;

/// The next row of a card.
pub(super) fn row(rest: &mut Rect) -> Rect {
    let row = rest.take_top(ROW);
    rest.take_top(BETWEEN);
    row
}

impl Editor {
    /// A card of the chain, with the switch that makes it the last one heard.
    pub(super) fn link(&mut self, ui: &mut Ui, rect: Rect, name: &str, color: Color, cut: Cut) -> Rect {
        let inner = self.card(ui, rect, name, color);
        let on = self.core.heard() == cut;
        let button = Rect::new(rect.right() - 42.0, rect.y + 5.0, 34.0, 16.0);
        let index = Cut::ALL.iter().position(|c| *c == cut).unwrap_or(0);
        if look::button(ui, Ui::id_n(Ui::id("hear"), index), button, "Hear", (on && cut != Cut::Out).then_some(color)) {
            self.core.hear(if on { Cut::Out } else { cut });
        }
        if ui.hovers(button) {
            self.hint = if cut == Cut::Out {
                "Hear all of it".to_owned()
            } else {
                "Hear the chain up to here and no further. Only for the ear: it is not saved, and closing the window ends it".to_owned()
            };
        }
        // What lies behind the cut is dark.
        let last = Cut::ALL.iter().position(|c| *c == self.core.heard()).unwrap_or(Cut::ALL.len() - 1);
        if index > last {
            ui.p.rrect_stroke(rect, ui.theme.radius, 1.0, ui.theme.danger.alpha(0.35));
        }
        inner
    }

    /// Sliders under each other.
    pub(super) fn sliders(&mut self, ui: &mut Ui, rest: &mut Rect, color: Color, all: &[(usize, &str)]) {
        for (index, label) in all {
            let at = row(rest);
            self.slider(ui, *index, at, label, color);
        }
    }

    pub(super) fn punch_card(&mut self, ui: &mut Ui, rect: Rect) {
        let color = look::PUNCH;
        let mut rest = self.link(ui, rect, "Punch", color, Cut::Punch);
        let all = [(PUNCH_LEVEL, "Level"), (PUNCH_LENGTH, "Length"), (PUNCH_DRIVE, "Drive"), (PUNCH_TONE, "Tone"), (PUNCH_TONE_GAIN, "Tone gain")];
        self.sliders(ui, &mut rest, color, &all);
        // A sine and what the drive makes of it.
        self.bent(ui, rest, PUNCH_DRIVE, dsp_kit::clip::Curve::Soft, color);
    }

    pub(super) fn click_card(&mut self, ui: &mut Ui, rect: Rect) {
        let color = look::CLICK;
        let mut rest = self.link(ui, rect, "Click", color, Cut::Click);
        self.sliders(ui, &mut rest, color, &[(CLICK_LEVEL, "Level"), (CLICK_FREQ, "Freq"), (CLICK_TIME, "Time")]);
        ui.well(rest);
        let across = Axis::new(CLICK_TIME, rest.w);
        let it = self.grip(ui, Ui::id("click-picture"), rest, Some(across), Some(Axis::new(CLICK_LEVEL, 0.5 * rest.h)));
        let area = rest.inset_xy(4.0, 6.0);
        let (hz, time, level) = (self.get(CLICK_FREQ), self.get(CLICK_TIME), self.get(CLICK_LEVEL));
        // The first eight milliseconds.
        let line: Vec<Pos> = (0..=400)
            .map(|i| i as f32 / 400.0)
            .map(|u| {
                let ms = 8.0 * u;
                let y = level * (-ms / time).exp() * (std::f32::consts::TAU * hz * ms / 1000.0).sin();
                Pos::new(area.x + area.w * u, area.center().y - 0.5 * area.h * y)
            })
            .collect();
        ui.p.polyline(&line, if it.hovered { 1.6 } else { 1.2 }, color);
    }

    pub(super) fn tail_card(&mut self, ui: &mut Ui, rect: Rect) {
        let mut rest = self.link(ui, rect, "Tail + sub", look::SUB, Cut::Sub);
        self.sliders(ui, &mut rest, look::TAIL, &[(TAIL_LEVEL, "Tail"), (TAIL_LOW_CUT, "Low cut"), (SWELL, "Swell")]);
        rest.take_top(6.0);
        self.sliders(ui, &mut rest, look::SUB, &[(SUB_LEVEL, "Sub"), (SUB_HARMONICS, "Harmonics")]);
        let style = Text::new(9.5, ui.theme.text_faint);
        for line in ["The tail's drives leave", "the bottom to the sub:", "clean, in tune, mono."] {
            if rest.h >= 12.0 {
                ui.p.text_in(rest.take_top(12.0), line, style);
            }
        }
    }

    pub(super) fn out_card(&mut self, ui: &mut Ui, rect: Rect) {
        let color = look::OUT;
        let mut rest = self.link(ui, rect, "Out", color, Cut::Out);
        self.sliders(ui, &mut rest, color, &[(SHELF, "Highs"), (WIDTH, "Width"), (TUNE, "Tune"), (VOLUME, "Volume")]);
        rest.take_top(6.0);
        self.sliders(ui, &mut rest, color, &[(VEL_LEVEL, "Vel. level"), (VEL_DRIVE, "Vel. drive")]);
    }
}
