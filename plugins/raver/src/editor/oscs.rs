//! The oscillators as the waves they draw, and what they do together: the sub, sync and the rest,
//! the unison.

use super::controls::{param_id, Axis};
use super::look;
use super::Editor;
use raver_engine::osc::{place, side, Wave};
use raver_engine::params::{self, osc, COPIES, UNISON_COUNT};
use ui_kit::{Color, MouseCursor, Pos, Rect, Text, Ui};

/// Cycles drawn.
const CYCLES: f32 = 2.0;
const HEAD: f32 = 20.0;

/// The line of a wave in `rect`, as loud as `level`.
fn wave_line(rect: Rect, wave: Wave, width: f64, level: f32) -> Vec<Pos> {
    let half = 0.5 * rect.h * level;
    let mid = rect.center().y;
    if wave == Wave::Noise {
        // Brighter noise moves faster.
        let points = (8.0 + 90.0 * width) as u32;
        let at = |i: u32| raver_engine::shape::chance(7, i) * half;
        return (0..=points).map(|i| Pos::new(rect.x + rect.w * i as f32 / points as f32, mid - at(i))).collect();
    }
    // Every corner gets a point just before and just after it, so that jumps are upright.
    let mut phases: Vec<f64> = (0..=96).map(|i| f64::from(i) / 96.0).collect();
    phases.extend([width - 1e-6, width + 1e-6]);
    phases.sort_by(f64::total_cmp);
    let last = 1.0 - 1e-6;
    let cycle = |n: f32| phases.iter().map(move |p| (n + *p as f32, p.min(last)));
    let line = (0..CYCLES as usize).flat_map(|n| cycle(n as f32));
    line.map(|(x, p)| Pos::new(rect.x + rect.w * x / CYCLES, mid - half * (wave.value(p, width) / 1.3).clamp(-1.0, 1.0))).collect()
}

impl Editor {
    /// The waves to choose from, drawn small.
    fn wave_row(&mut self, ui: &mut Ui, index: usize, row: Rect, waves: &[Wave], color: Color) {
        let current = self.get(index) as usize;
        for (i, wave) in waves.iter().enumerate() {
            let cell = row.column(i, waves.len(), 2.0);
            let it = ui.interact(Ui::id_n(param_id(index), i + 1), cell);
            let on = i == current;
            if on {
                ui.p.rrect(cell, 4.0, color);
            } else {
                look::plate(ui, cell, it.hovered);
            }
            let line = wave_line(cell.inset_xy(4.0, 4.0), *wave, if *wave == Wave::CutSaw { 0.6 } else { 0.4 }, 0.95);
            ui.p.polyline(&line, 1.2, if on { look::INK } else if it.hovered { ui.theme.text } else { ui.theme.text_dim });
            if it.hovered {
                ui.set_cursor(MouseCursor::Hand);
            }
            if it.clicked && !on {
                self.core.param_set(index, i as f64);
            }
        }
        self.say(ui, row, index);
    }

    /// The well a wave is drawn in: up and down is how loud it is.
    fn wave_well(&mut self, ui: &mut Ui, id: u64, well: Rect, wave: Wave, width: f64, level: usize, across: Option<usize>, color: Color) {
        ui.well(well);
        let it = self.grip(ui, id, well, across.map(|i| Axis::new(i, well.w)), Some(Axis::new(level, 0.8 * well.h)));
        let area = well.inset_xy(1.0, 5.0);
        let loud = self.position(level);
        ui.p.hline(well.x + 2.0, well.right() - 2.0, well.center().y, ui.theme.border);
        let color = if loud > 0.0 { color } else { ui.theme.text_faint };
        let line = wave_line(area, wave, width, loud);
        ui.p.clipped(well.inset(1.0), |p| {
            look::fill_to(p, &line, well.center().y, color.alpha(0.2));
            look::glow(p, &line, if it.hovered || it.held { 2.0 } else { 1.6 }, color);
        });
        let text = if loud > 0.0 { self.words(level) } else { "off".to_owned() };
        let place = Rect::new(well.x + 6.0, well.bottom() - 15.0, well.w - 12.0, 12.0);
        ui.p.text_in(place, &text, Text::new(9.5, ui.theme.text_faint));
    }

    pub(super) fn osc_card(&mut self, ui: &mut Ui, rect: Rect, n: usize) {
        let color = look::OSC[n];
        let first = params::osc(n);
        let mut inner = self.card(ui, rect, ["Oscillator 1", "Oscillator 2", "Oscillator 3"][n], color);
        let row = inner.take_top(HEAD);
        self.wave_row(ui, first + osc::WAVE, row, &Wave::ALL, color);
        inner.take_top(5.0);
        let numbers = inner.take_bottom(30.0);
        inner.take_bottom(5.0);
        let wave = Wave::ALL[(self.get(first + osc::WAVE) as usize).min(5)];
        let wide = matches!(wave, Wave::Pulse | Wave::CutSaw | Wave::Noise).then_some(first + osc::WIDTH);
        let width = f64::from(self.get(first + osc::WIDTH));
        self.wave_well(ui, param_id(first + osc::LEVEL), inner, wave, width, first + osc::LEVEL, wide, color);
        for (i, (offset, label)) in [(osc::OCTAVE, "Octave"), (osc::SEMI, "Semi"), (osc::FINE, "Fine")].into_iter().enumerate() {
            self.number(ui, first + offset, numbers.column(i, 3, 4.0), label);
        }
    }

    pub(super) fn sub_card(&mut self, ui: &mut Ui, rect: Rect) {
        const WAVES: [Wave; 3] = [Wave::Sine, Wave::Triangle, Wave::Pulse];
        let mut inner = self.card(ui, rect, "Sub", look::SUB);
        let row = inner.take_top(HEAD);
        self.wave_row(ui, params::SUB_WAVE, row, &WAVES, look::SUB);
        inner.take_top(5.0);
        let direct = inner.take_bottom(18.0);
        inner.take_bottom(3.0);
        let octave = inner.take_bottom(18.0);
        inner.take_bottom(5.0);
        let wave = WAVES[(self.get(params::SUB_WAVE) as usize).min(2)];
        self.wave_well(ui, param_id(params::SUB_LEVEL), inner, wave, 0.5, params::SUB_LEVEL, None, look::SUB);
        self.segments(ui, params::SUB_OCTAVE, octave, &["0", "-1", "-2"], look::SUB);
        self.switch(ui, params::SUB_DIRECT, direct, "Past filter", look::SUB);
    }

    /// What oscillators 1 and 2 do to each other.
    pub(super) fn cross_card(&mut self, ui: &mut Ui, rect: Rect) {
        let inner = self.card(ui, rect, "1 with 2", look::OSC[1]);
        let row = |i: usize| inner.row(i, 5, 4.0);
        self.switch(ui, params::SYNC, row(0), "Sync 2 to 1", look::OSC[1]);
        self.slider(ui, params::FM, row(1), "Bend", look::OSC[1]);
        self.slider(ui, params::RING, row(2), "Ring", look::OSC[1]);
        self.slider(ui, params::DRIFT, row(3), "Drift", look::UNISON);
        self.switch(ui, params::RESTART, row(4), "Restart", look::UNISON);
    }

    /// The copies: how far they are detuned from left to right, and where they sit in the room.
    pub(super) fn unison_card(&mut self, ui: &mut Ui, rect: Rect) {
        let color = look::UNISON;
        let mut inner = self.card(ui, rect, "Unison", color);
        let pips = inner.take_top(HEAD);
        let count = self.get(UNISON_COUNT) as usize;
        for i in 0..COPIES {
            let cell = pips.column(i, COPIES, 2.0);
            let label = (i + 1).to_string();
            if look::button(ui, Ui::id_n(param_id(UNISON_COUNT), i + 1), cell, &label, (i < count).then_some(color.mix(ui.theme.control, if i + 1 == count { 0.0 } else { 0.5 }))) {
                self.core.param_set(UNISON_COUNT, (i + 1) as f64);
            }
        }
        self.say(ui, pips, UNISON_COUNT);
        inner.take_top(5.0);
        ui.well(inner);
        let across = Axis::new(params::DETUNE, 0.46 * inner.w);
        let it = self.grip(ui, param_id(params::DETUNE), inner, Some(across), Some(Axis::new(params::SPREAD, 0.8 * inner.h)));
        let t = ui.theme;
        let c = inner.center();
        ui.p.vline(c.x, inner.y + 4.0, inner.bottom() - 4.0, t.border);
        ui.p.hline(inner.x + 4.0, inner.right() - 4.0, c.y, t.border);
        let (detune, spread) = (self.position(params::DETUNE), self.get(params::SPREAD));
        for i in 0..count {
            let x = c.x + place(i, count) as f32 * detune * (0.5 * inner.w - 12.0);
            let y = c.y + side(i, count) as f32 * spread * (0.5 * inner.h - 16.0);
            ui.p.vline(x, c.y, y, color.alpha(0.4));
            ui.p.circle(Pos::new(x, y), if it.hovered || it.held { 5.0 } else { 4.2 }, color);
        }
        let style = Text::new(9.5, t.text_faint);
        let foot = Rect::new(inner.x + 6.0, inner.bottom() - 15.0, inner.w - 12.0, 12.0);
        let text = format!("{} wide", self.words(params::DETUNE));
        ui.p.text_in(foot, &text, style);
        ui.p.text_in(Rect::new(foot.x, inner.y + 3.0, foot.w, 12.0), "left", style.align(ui_kit::Align::Right));
        ui.p.text_in(foot, "right", style.align(ui_kit::Align::Right));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn waves_stay_in_their_wells() {
        let rect = Rect::new(10.0, 10.0, 180.0, 60.0);
        for wave in Wave::ALL {
            for width in [0.02, 0.5, 0.98] {
                let line = wave_line(rect, wave, width, 1.0);
                assert!(line.len() > 4 && line.windows(2).all(|w| w[1].x >= w[0].x - 0.001), "{wave:?}");
                assert!(line.iter().all(|p| p.y >= rect.y - 0.01 && p.y <= rect.bottom() + 0.01), "{wave:?} {width}");
                assert!((line[line.len() - 1].x - rect.right()).abs() < 0.5);
            }
        }
        assert!(wave_line(rect, Wave::Saw, 0.5, 0.0).iter().all(|p| p.y == rect.center().y), "silence is flat");
    }
}
