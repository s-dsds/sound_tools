//! The effects page: ten units in the order the sound goes through them, and the output.

use super::look::{self, INK};
use super::Editor;
use bass_engine::params::{delay, dist, eq, fxfilter, hyper, master, phaser, reverb, shifter, squash, MASTER};
use bass_engine::patch::Fx;
use ui_kit::{Align, Color, MouseCursor, Pos, Rect, Text, Ui};

const COLUMNS: usize = 5;
const GAP: f32 = 8.0;
const OUTPUT_W: f32 = 150.0;
const PAD: f32 = 8.0;
const HEAD_H: f32 = 22.0;

/// The knobs of an effect in one or two rows, and its lists of choices if it has any.
struct Face {
    lists: &'static [usize],
    rows: &'static [&'static [(usize, &'static str)]],
}

fn face(fx: Fx) -> Face {
    let (lists, rows): (&[usize], &[&[(usize, &str)]]) = match fx {
        Fx::Dist1 | Fx::Dist2 => (&[dist::KIND, dist::BAND], &[&[(dist::DRIVE, "Drive"), (dist::BIAS, "Bias"), (dist::TONE, "Tone"), (dist::LOWCUT, "Low cut"), (dist::MIX, "Mix")]]),
        Fx::Filter => (
            &[fxfilter::KIND],
            &[&[(fxfilter::CUTOFF, "Cutoff"), (fxfilter::RESO, "Reso"), (fxfilter::DRIVE, "Drive"), (fxfilter::MORPH, "Morph"), (fxfilter::MIX, "Mix")]],
        ),
        Fx::Squash => (
            &[],
            &[
                &[(squash::DEPTH, "Depth"), (squash::UP, "Up"), (squash::DOWN, "Down"), (squash::TIME, "Time")],
                &[(squash::LOW, "Low"), (squash::MID, "Mid"), (squash::HIGH, "High"), (squash::CATCH, "Catch"), (squash::TILT, "Tilt")],
            ],
        ),
        Fx::Hyper => (&[], &[&[(hyper::RATE, "Rate"), (hyper::DETUNE, "Detune"), (hyper::SIZE, "Size"), (hyper::MIX, "Mix")]]),
        Fx::Phaser => (
            &[phaser::KIND],
            &[&[(phaser::RATE, "Rate"), (phaser::DEPTH, "Depth"), (phaser::CENTER, "Center"), (phaser::FEEDBACK, "Feedb."), (phaser::MIX, "Mix")]],
        ),
        Fx::Shifter => (&[], &[&[(shifter::SHIFT, "Shift"), (shifter::FEEDBACK, "Feedback"), (shifter::MIX, "Mix")]]),
        Fx::Eq => (
            &[],
            &[
                &[(eq::LOW, "Low"), (eq::MID, "Mid"), (eq::HIGH, "High"), (eq::MID_Q, "Mid Q")],
                &[(eq::LOW_FREQ, "Low Hz"), (eq::MID_FREQ, "Mid Hz"), (eq::HIGH_FREQ, "High Hz")],
            ],
        ),
        Fx::Delay => (
            &[],
            &[
                &[(delay::TIME, "Time"), (delay::FEEDBACK, "Feedback"), (delay::MIX, "Mix")],
                &[(delay::PINGPONG, "Ping pong"), (delay::TONE, "Tone"), (delay::DUCK, "Duck")],
            ],
        ),
        Fx::Reverb => (
            &[],
            &[
                &[(reverb::SIZE, "Size"), (reverb::DECAY, "Decay"), (reverb::MIX, "Mix")],
                &[(reverb::DAMP, "Damp"), (reverb::LOWCUT, "Low cut"), (reverb::DUCK, "Duck")],
            ],
        ),
    };
    Face { lists, rows }
}

/// The order after dragging `fx` to place `to`.
fn moved(order: &[Fx; Fx::COUNT], fx: Fx, to: usize) -> [Fx; Fx::COUNT] {
    let mut list: Vec<Fx> = order.iter().copied().filter(|f| *f != fx).collect();
    list.insert(to.min(list.len()), fx);
    list.try_into().unwrap_or(*order)
}

/// Where the unit at `place` (0..10) is.
fn place_rect(area: Rect, place: usize) -> Rect {
    area.row(place / COLUMNS, Fx::COUNT / COLUMNS, GAP).column(place % COLUMNS, COLUMNS, GAP)
}

impl Editor {
    pub(super) fn effects_page(&mut self, ui: &mut Ui, page: Rect) {
        let mut area = page;
        let output = area.take_right(OUTPUT_W);
        area.take_right(GAP);
        let order = self.doc.fx_order;
        for (place, fx) in order.into_iter().enumerate() {
            let rect = place_rect(area, place);
            self.fx_card(ui, rect, fx, place);
            if place % COLUMNS != COLUMNS - 1 {
                look::arrow(&mut ui.p, Pos::new(rect.right() + 0.5 * GAP, rect.y + 19.0), 0.8, ui.theme.text_faint);
            }
        }
        self.output_card(ui, output);
        self.move_fx(ui, area);
    }

    fn fx_card(&mut self, ui: &mut Ui, area: Rect, fx: Fx, place: usize) {
        let t = ui.theme;
        let (block, copy) = fx.block();
        let first = block.at(copy, 0);
        ui.panel(area);
        let mut inner = area.inset(PAD);
        let mut head = inner.take_top(HEAD_H);
        // The switch is the first parameter of every effect.
        let on = self.power(ui, first, head.take_left(20.0));
        let it = ui.interact(Ui::id_n(Ui::id("fx-head"), fx as usize), head);
        if it.held && it.from_press.distance(Pos::default()) > 4.0 {
            self.moving_fx = Some(fx);
        }
        if it.hovered {
            ui.set_cursor(MouseCursor::Hand);
        }
        self.hover(ui, head, "Drag to change the order of the effects.");
        head.take_left(6.0);
        let grip = head.take_right(12.0);
        look::grip(&mut ui.p, grip.center(), if it.hovered { t.text } else { t.text_faint });
        ui.p.text_in(head.take_right(16.0), &(place + 1).to_string(), Text::new(10.0, t.text_faint).align(Align::Center));
        ui.p.text_in(head, &fx.name().to_uppercase(), Text::new(11.5, if on { t.text } else { t.text_dim }).bold());

        inner.take_top(4.0);
        let face = face(fx);
        let row_h = if face.rows.len() > 1 { 52.0 } else { 57.0 };
        for row in face.rows.iter().rev() {
            let area = inner.take_bottom(row_h);
            self.knob_row(ui, first, area, row);
        }
        inner.take_bottom(4.0);
        if !face.lists.is_empty() {
            let row = inner.take_top(20.0);
            for (i, list) in face.lists.iter().enumerate() {
                self.choice(ui, first + list, row.column(i, face.lists.len(), 5.0));
            }
            inner.take_top(5.0);
        }
        self.fx_view(ui, inner, fx);
        if !on {
            let mut rect = area.inset(1.0);
            rect.take_top(PAD + HEAD_H);
            ui.p.rrect(rect, t.radius, t.panel.alpha(0.62));
        }
    }

    /// An effect being dragged: where it would go, and putting it there.
    fn move_fx(&mut self, ui: &mut Ui, area: Rect) {
        let Some(fx) = self.moving_fx else { return };
        let t = ui.theme;
        let mouse = ui.input.mouse;
        let to = (0..Fx::COUNT).find(|p| place_rect(area, *p).inset(-0.5 * GAP).contains(mouse));
        if !ui.input.down {
            self.moving_fx = None;
            if let Some(to) = to.filter(|_| !ui.input.let_go) {
                self.change(|patch| patch.fx_order = moved(&patch.fx_order, fx, to));
            }
            return;
        }
        if let Some(to) = to {
            ui.p.rrect_stroke(place_rect(area, to), t.radius + 2.0, 2.0, t.accent);
        }
        let tag = Rect::new(mouse.x + 10.0, mouse.y - 12.0, 118.0, 26.0);
        ui.p.shadow(tag, 5.0, 10.0, Color::BLACK.alpha(0.6));
        ui.p.rrect(tag, 5.0, t.accent);
        ui.p.text_in(tag, fx.name(), Text::new(12.0, INK).bold().align(Align::Center));
        ui.set_cursor(MouseCursor::HandGrabbing);
        self.hint = match to {
            Some(to) => format!("Let go to make {} number {}", fx.name(), to + 1),
            None => "Drop it on the place where it should be".to_owned(),
        };
    }

    /// What comes after the effects.
    fn output_card(&mut self, ui: &mut Ui, area: Rect) {
        let first = MASTER.at(0, 0);
        ui.panel(area);
        let t = ui.theme;
        let mut inner = area.inset(9.0);
        ui.p.text_in(inner.take_top(HEAD_H), "OUTPUT", Text::new(11.5, t.text).bold());
        inner.take_top(4.0);
        self.switch(ui, first + master::SPLIT, inner.take_top(18.0), "Low split");
        inner.take_top(4.0);
        self.switch(ui, first + master::SUB_ONLY, inner.take_top(18.0), "Sub owns lows");
        inner.take_top(4.0);
        self.knob_row(ui, first, inner.take_top(62.0), &[(master::SPLIT_FREQ, "Split at"), (master::WIDTH, "Width")]);
        inner.take_top(10.0);
        look::heading(ui, inner.take_top(14.0), "CLIP");
        inner.take_top(2.0);
        let mut clip = inner.take_top(62.0);
        let knob = clip.take_left(0.5 * clip.w);
        self.knob(ui, first + master::CLIP, knob, "Clip");
        let view = clip.inset_xy(2.0, 7.0);
        ui.well(view);
        let drive = self.live(first + master::CLIP);
        let line: Vec<f32> = (0..=40).map(|i| 0.5 + 0.46 * ((i as f32 / 20.0 - 1.0) * (1.0 + 4.0 * drive)).tanh()).collect();
        look::glow_line(&mut ui.p, &look::trace(view.inset(4.0), &line), 1.6, t.accent.mix(Color::WHITE, 0.3));
        inner.take_top(10.0);
        look::heading(ui, inner.take_top(14.0), "PUMP");
        inner.take_top(4.0);
        let knobs = inner.take_bottom(60.0);
        inner.take_bottom(6.0);
        let seconds = self.core.params.def(first + master::PUMP_TIME).from_normalized(f64::from(self.live(first + master::PUMP_TIME))) as f32 / 1000.0;
        self.pump_view(ui, inner, self.live(first + master::PUMP), seconds);
        self.knob_row(ui, first, knobs, &[(master::PUMP, "Pump"), (master::PUMP_RATE, "Rate"), (master::PUMP_TIME, "Time")]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dragging_an_effect_keeps_every_other_in_order() {
        let order = Fx::ALL;
        let after = moved(&order, Fx::Dist1, 3);
        assert_eq!(after[..5], [Fx::Filter, Fx::Dist2, Fx::Squash, Fx::Dist1, Fx::Hyper]);
        assert_eq!(moved(&order, Fx::Reverb, 0)[..2], [Fx::Reverb, Fx::Dist1]);
        assert_eq!(moved(&order, Fx::Eq, 7), order, "where it was");
        assert_eq!(moved(&order, Fx::Dist1, 99)[9], Fx::Dist1);
    }

    #[test]
    fn every_parameter_of_every_effect_has_a_control_once() {
        for fx in Fx::ALL {
            let face = face(fx);
            let mut shown: Vec<usize> = face.rows.iter().flat_map(|r| r.iter().map(|(o, _)| *o)).chain(face.lists.iter().copied()).collect();
            shown.push(0);
            shown.sort_unstable();
            assert_eq!(shown, (0..fx.block().0.len()).collect::<Vec<_>>(), "{}", fx.name());
        }
    }
}
