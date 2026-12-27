//! The rotary speaker from above: horn and drum turn as they do in the engine, and the two
//! microphones are dragged to where they should stand.

use super::look::{CREAM, GOLD, GREEN, INK, RED, RUST};
use super::Editor;
use bubble_engine::params::*;
use std::f32::consts::{PI, TAU};
use ui_kit::{Align, Color, Pos, Rect, Text, Ui};

/// Nearest and farthest a microphone is drawn from the axis, as parts of the picture's radius.
const NEAR: f32 = 0.70;
const FAR: f32 = 0.96;

/// The box, as a part of the picture's radius. Behind it nothing stands.
const BOX: f32 = 0.62;

/// The picture's middle and radius.
pub(super) fn picture(inside: Rect) -> (Pos, f32) {
    let h = inside.h - 96.0;
    let r = (0.355 * inside.w).min((h - 8.0) / (BOX + FAR));
    (Pos::new(inside.x + 0.36 * inside.w, inside.y + BOX * r + 2.0), r)
}

/// Where a microphone stands: `side` -1 left, 1 right; the front of the box is at the bottom.
pub(super) fn microphone(inside: Rect, distance: f32, spread: f32, side: f32) -> Pos {
    let (c, r) = picture(inside);
    let angle = 0.5 * PI - side * 0.5 * spread.to_radians();
    let away = r * (NEAR + (FAR - NEAR) * distance);
    Pos::new(c.x + away * angle.cos(), c.y + away * angle.sin())
}

impl Editor {
    pub(super) fn rotary(&mut self, ui: &mut Ui, rect: Rect) {
        let inside = Self::panel(ui, rect, "ROTARY");
        self.switch(ui, Rect::new(rect.x + 76.0, rect.y + 7.0, 70.0, 20.0), ROTARY_ON, "On", GREEN);
        let on = self.is_on(ROTARY_ON);
        let (c, r) = picture(inside);
        self.microphones(ui, inside);

        // The box, the drum with its scoop, the horn with its blind twin.
        let fade = |color: Color| if on { color } else { color.alpha(0.3) };
        ui.p.circle(c, r * BOX, ui.theme.well);
        ui.p.circle_stroke(c, r * BOX, 1.5, ui.theme.border);
        let [horn, drum] = self.places;
        let ahead = 0.5 * PI;
        // Seen from above the horn turns one way and the drum the other.
        let drum = ahead + TAU * drum;
        ui.p.arc(c, r * 0.52, drum + 0.55, drum + TAU - 0.55, r * 0.10, fade(RUST.mix(INK, 0.35)));
        ui.p.arc(c, r * 0.52, drum - 0.45, drum + 0.45, r * 0.05, fade(RUST));
        let horn = ahead - TAU * horn;
        let along = |angle: f32, away: f32, aside: f32| {
            let (s, k) = angle.sin_cos();
            Pos::new(c.x + r * (away * k - aside * s), c.y + r * (away * s + aside * k))
        };
        for (angle, color) in [(horn + PI, CREAM.mix(INK, 0.55)), (horn, CREAM)] {
            // One side of the flare out to its mouth, and the other side back.
            let flare = [(0.04, 0.035), (0.22, 0.05), (0.33, 0.09), (0.41, 0.17)];
            let there = flare.iter().map(|(away, aside)| along(angle, *away, *aside));
            let back = flare.iter().rev().map(|(away, aside)| along(angle, *away, -*aside));
            let points: Vec<Pos> = there.chain(back).collect();
            ui.p.polygon(&points, fade(color));
        }
        ui.p.circle(c, r * 0.07, fade(GOLD));

        let mut side = Rect::new(inside.x + 0.74 * inside.w, inside.y, 0.26 * inside.w, inside.h - 96.0);
        let speeds = [("Fast", 2, RED), ("Slow", 1, GREEN), ("Brake", 0, CREAM)];
        let now = self.value(ROTARY_SPEED) as usize;
        for (label, value, color) in speeds {
            let button = side.take_top(34.0);
            side.take_top(5.0);
            if ui.button_ex(Ui::id_n(Ui::id("speed"), value), button, label, now == value, color) {
                self.core.param_set(ROTARY_SPEED, value as f64);
            }
            if ui.hovers(button) {
                self.hint = format!("Rotary Speed  \u{b7}  {}", TABLE[ROTARY_SPEED].spec.hint);
            }
        }
        if self.playing {
            for (i, (name, color)) in [("Horn", CREAM), ("Drum", RUST)].into_iter().enumerate() {
                let line = side.take_top(16.0);
                let text = format!("{name} {:.0}", self.tel.speed[i] * 60.0);
                ui.p.text_in(line, &text, Text::new(11.0, color).align(Align::Left));
            }
        }

        let foot = Rect::new(inside.x, inside.bottom() - 90.0, inside.w, 90.0);
        let all = [
            [(HORN_SLOW, "Horn Slow"), (HORN_FAST, "Horn Fast"), (INERTIA, "Inertia")],
            [(DRUM_SLOW, "Drum Slow"), (DRUM_FAST, "Drum Fast"), (CROSSOVER, "Crossover")],
        ];
        for (i, row) in all.into_iter().enumerate() {
            for (k, (index, label)) in row.into_iter().enumerate() {
                self.slider(ui, foot.row(i, 3, 4.0).column(k, 3, 14.0), index, label, GREEN);
            }
        }
        self.slider(ui, foot.row(2, 3, 4.0), BALANCE, "More Drum to More Horn", GREEN);
    }

    fn microphones(&mut self, ui: &mut Ui, inside: Rect) {
        let (c, r) = picture(inside);
        let (distance, spread) = (self.place(DISTANCE), self.value(SPREAD));
        for side in [-1.0, 1.0] {
            let at = microphone(inside, distance, spread, side);
            let grip = Rect::new(at.x - 12.0, at.y - 12.0, 24.0, 24.0);
            let it = ui.interact(Ui::id_n(Ui::id("microphone"), if side < 0.0 { 0 } else { 1 }), grip);
            if it.pressed {
                self.take(DISTANCE);
                self.take(SPREAD);
            } else if it.held && (it.delta.x != 0.0 || it.delta.y != 0.0) {
                let (dx, dy) = (ui.input.mouse.x - c.x, ui.input.mouse.y - c.y);
                self.put(DISTANCE, f64::from((dx.hypot(dy) / r - NEAR) / (FAR - NEAR)));
                // Its angle from straight ahead, on its own side.
                let angle = (dx * side).atan2(dy).clamp(0.0, 0.5 * PI);
                self.put(SPREAD, f64::from(2.0 * angle / PI));
            }
            if it.released {
                self.let_go();
            }
            let lit = it.hovered || it.held;
            if lit {
                ui.set_cursor(ui_kit::MouseCursor::Move);
                let (away, apart) = (self.text(DISTANCE), self.text(SPREAD));
                let why = "Near ones hear the rotors pass, far ones the whole box.";
                self.hint = format!("Microphones {away} away, {apart} apart  \u{b7}  {why}");
            }
            ui.p.line(c, at, 1.0, ui.theme.border);
            Self::handle(ui, at, if lit { Color::WHITE } else { GREEN }, lit);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_microphones_stand_in_front_of_the_box_on_their_own_sides() {
        let inside = Rect::new(0.0, 0.0, 330.0, 290.0);
        let (c, r) = picture(inside);
        for distance in [0.0, 1.0] {
            let (l, right) = (microphone(inside, distance, 110.0, -1.0), microphone(inside, distance, 110.0, 1.0));
            assert!(l.x < c.x && right.x > c.x && l.y > c.y && (l.y - right.y).abs() < 1e-3);
            assert!(l.distance(c) <= r && l.distance(c) > BOX * r, "outside the box, inside the picture");
        }
        let together = microphone(inside, 0.5, 0.0, 1.0);
        assert!((together.x - c.x).abs() < 1e-3);
    }
}
