//! One moving picture for each kind: voices on their way, the notches they leave, or horn and drum from above.

use super::{Editor, MOVE, SIDES, TURN};
use std::f32::consts::TAU;
use sway_engine::params::*;
use sway_engine::picture::{response, voices};
use sway_engine::{db, moves};
use ui_kit::{Align, MouseCursor, Pos, Rect, Text, Ui};

/// What the response shows: Hz from left to right, dB from bottom to top.
const HZ: [f64; 2] = [50.0, 16_000.0];
const DB: [f32; 2] = [-36.0, 15.0];
/// The longest delay shown, ms.
const LONGEST: f64 = 16.0;

fn on_circle(c: Pos, radius: f32, turn: f32) -> Pos {
    // A turn begins at the top and runs clockwise.
    let (sin, cos) = (TAU * turn).sin_cos();
    Pos::new(c.x + radius * sin, c.y - radius * cos)
}

impl Editor {
    pub(super) fn picture(&mut self, ui: &mut Ui, card: Rect) {
        ui.well(card);
        let r = card.inset(10.0);
        match self.settings.choice(KIND) {
            CHORUS | ENSEMBLE => self.draw_voices(ui, r),
            PHASER | FLANGER => self.draw_notches(ui, r),
            _ => self.draw_rotor(ui, r),
        }
        let across = match self.settings.choice(KIND) {
            CHORUS | ENSEMBLE => (RATE, 420.0),
            FLANGER if self.settings.on(THROUGH_ZERO) => (RATE, 420.0),
            PHASER | FLANGER => (MIDDLE, r.w * (5000.0f32 / 100.0).ln() / (HZ[1] / HZ[0]).ln() as f32),
            _ => (WIDTH, 300.0),
        };
        let it = self.drag(ui, Ui::id("picture"), card, Some(across), Some((DEPTH, 220.0)));
        self.wheel(ui, it.hovered && !it.held, DEPTH);
        if it.hovered || it.held {
            ui.set_cursor(MouseCursor::EwResize);
        }
    }

    fn sides(&self, ui: &mut Ui, r: Rect) {
        let t = ui.theme;
        let mut row = r.inset(2.0).take_top(14.0);
        for (name, color) in [("Right", SIDES[1]), ("Left", SIDES[0])] {
            ui.p.text_in(row.take_right(38.0), name, Text::new(t.font_small, color).align(Align::Right));
        }
    }

    /// Left: where each voice is in its turn. Right: how late it is, the dry sound at 0.
    fn draw_voices(&self, ui: &mut Ui, mut r: Rect) {
        let t = ui.theme;
        let turns = self.telemetry.turns.map(f64::from);
        let all = voices(&self.settings, turns);
        let round = r.take_left(0.36 * r.w);
        let (c, radius) = (round.center(), 0.5 * round.w.min(round.h) - 14.0);
        ui.p.circle_stroke(c, radius, 1.5, t.border);
        for v in &all {
            let at = on_circle(c, radius, v.turn as f32);
            ui.p.line(c, at, 1.0, SIDES[v.side].alpha(0.35));
            ui.p.circle(at, 7.0, SIDES[v.side]);
        }
        ui.p.circle(c, 4.0, t.text_dim);

        r.take_left(20.0);
        let plot = Rect::new(r.x, r.y + 16.0, r.w, r.h - 32.0);
        let x = |ms: f64| plot.x + plot.w * (ms / LONGEST) as f32;
        for ms in (0..=16).step_by(4) {
            let at = x(f64::from(ms));
            ui.p.vline(at, plot.y, plot.bottom(), t.border.alpha(0.5));
            let align = if ms == 16 { Align::Right } else { Align::Left };
            let left = if ms == 16 { at - 40.0 } else { at };
            let under = Rect::new(left, plot.bottom() + 2.0, 40.0, 12.0);
            ui.p.text_in(under, &format!("{ms} ms"), Text::new(9.0, t.text_faint).align(align));
        }
        let middle = plot.center().y;
        ui.p.hline(plot.x, plot.right(), middle, t.border);
        ui.p.line(Pos::new(plot.x + 1.0, plot.y), Pos::new(plot.x + 1.0, plot.bottom()), 3.0, t.text);
        // Left above the line, right below, each voice in a lane of its own.
        let count = all.len() / 2;
        for (i, v) in all.iter().enumerate() {
            let lane = 0.5 * plot.h / (count as f32 + 0.5) * ((i % count) as f32 + 1.0);
            let y = if v.side == 0 { middle - lane } else { middle + lane };
            let color = SIDES[v.side];
            ui.p.hline(plot.x, plot.right(), y, t.border.alpha(0.3));
            ui.p.line(Pos::new(plot.x, y), Pos::new(x(v.ms), y), 2.0, color.alpha(0.35));
            ui.p.circle(Pos::new(x(v.ms), y), 6.0, color);
        }
        self.sides(ui, r);
    }

    /// How loud every note comes out now, left and right.
    fn draw_notches(&self, ui: &mut Ui, r: Rect) {
        let t = ui.theme;
        let mut plot = r;
        plot.take_bottom(14.0);
        let octaves = (HZ[1] / HZ[0]).log2();
        let x = |hz: f64| plot.x + plot.w * ((hz / HZ[0]).log2() / octaves) as f32;
        let y = |db: f32| plot.bottom() - plot.h * ((db.clamp(DB[0], DB[1]) - DB[0]) / (DB[1] - DB[0]));
        for (hz, label) in [(100.0, "100"), (1000.0, "1 k"), (10_000.0, "10 k")] {
            ui.p.vline(x(hz), plot.y, plot.bottom(), t.border.alpha(0.5));
            ui.p.text_in(Rect::new(x(hz) + 2.0, plot.bottom() + 1.0, 40.0, 12.0), label, Text::new(9.0, t.text_faint));
        }
        for level in [-24.0, -12.0, 0.0, 12.0] {
            ui.p.hline(plot.x, plot.right(), y(level), t.border.alpha(if level == 0.0 { 1.0 } else { 0.4 }));
            ui.p.text_in(Rect::new(plot.x + 2.0, y(level) - 12.0, 30.0, 12.0), &format!("{level}"), Text::new(9.0, t.text_faint));
        }
        let turn = f64::from(self.telemetry.turns[0]);
        let steps = plot.w as usize;
        for side in [1, 0] {
            let line: Vec<Pos> = (0..=steps)
                .map(|i| {
                    let hz = HZ[0] * (octaves * i as f64 / steps as f64).exp2();
                    Pos::new(plot.x + i as f32, y(db(response(&self.settings, turn, side, hz)) as f32))
                })
                .collect();
            ui.p.polyline(&line, 1.8, SIDES[side]);
        }
        self.sides(ui, r);
    }

    /// Horn and drum from above, and the two microphones.
    fn draw_rotor(&self, ui: &mut Ui, r: Rect) {
        let t = ui.theme;
        let s = &self.settings;
        let turns = self.telemetry.turns.map(f64::from);
        let heard = moves::rotor(turns[0], turns[1], s.get(DEPTH), s.get(WIDTH));
        let c = Pos::new(r.center().x, r.y + 0.42 * r.h);
        let radius = 0.36 * r.h;
        ui.p.circle_stroke(c, radius, 1.5, t.border);
        ui.p.circle_stroke(c, 0.6 * radius, 1.5, t.border);
        // The microphones stand below: what points down points at them. The drum runs the other way round.
        let (horn, drum) = (0.5 - turns[0] as f32, 0.5 + turns[1] as f32);
        ui.p.line(on_circle(c, -0.3 * radius, horn), on_circle(c, radius, horn), 7.0, MOVE);
        ui.p.circle(on_circle(c, radius, horn), 9.0, MOVE);
        ui.p.line(c, on_circle(c, 0.6 * radius, drum), 5.0, TURN.alpha(0.8));
        ui.p.circle(c, 5.0, t.text_dim);
        for (side, heard) in heard.iter().enumerate() {
            let away = moves::microphone(side, s.get(WIDTH)) as f32;
            let at = on_circle(c, 1.35 * radius, 0.5 - away);
            // As large as what it hears is loud.
            ui.p.circle(at, 9.0 + 14.0 * (heard.horn * heard.horn) as f32 * 0.6, SIDES[side].alpha(0.3));
            ui.p.circle(at, 7.0, SIDES[side]);
        }
        let mut names = r;
        for (name, color) in [("Horn", MOVE), ("Drum", TURN)] {
            ui.p.text_in(names.take_top(16.0), name, Text::new(t.font_small, color));
        }
        self.sides(ui, r);
    }
}
