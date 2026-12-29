//! The reed piano: the reed in the slot of its charged plate, seen from the end, both to be moved.

use super::look::{self, INK, STEEL, VOLT};
use super::{Editor, HARDNESS, MIDDLE};
use keys_engine::params::{reed as p, REED};
use keys_engine::reed;
use ui_kit::{Align, Color, Pos, Rect, Text, Ui};

/// Pixels of a millimetre.
const MM: f32 = 38.0;
/// Half the width of the reed, pixels.
const HALF: f32 = 74.0;
const GAP: usize = REED.at(p::GAP);
const HEIGHT: usize = REED.at(p::HEIGHT);
const DRIVE: usize = REED.at(p::DRIVE);

fn middle(r: Rect) -> Pos {
    Pos::new(r.x + 0.60 * r.w, r.y + 0.44 * r.h)
}

/// The two halves of the plate.
fn plates(r: Rect, gap: f64, height: f64) -> [Rect; 2] {
    let c = middle(r);
    let (gap, down) = (reed::gap(MIDDLE, gap) as f32 * MM, reed::rest(MIDDLE, height) as f32 * MM);
    let thick = reed::PLATE as f32 * MM;
    let y = c.y + down - 0.5 * thick;
    let (left, right) = (c.x - HALF - gap, c.x + HALF + gap);
    [Rect::new(left - 90.0, y, 90.0, thick), Rect::new(right, y, 90.0, thick)]
}

impl Editor {
    pub(super) fn reed_picture(&mut self, ui: &mut Ui, r: Rect) {
        let c = middle(r);
        let plates = plates(r, self.get(GAP), self.get(HEIGHT));
        // Out is wider; the plate goes with the pointer up and down.
        let down = 1.0 / (3.2 * f64::from(MM));
        let left = self.handle(ui, Ui::id("reed-left"), plates[0], &[(GAP, [-1.0 / 75.0, 0.0]), (HEIGHT, [0.0, down])]);
        let right = self.handle(ui, Ui::id("reed-right"), plates[1], &[(GAP, [1.0 / 75.0, 0.0]), (HEIGHT, [0.0, down])]);
        let on = [left, right].iter().any(|it| it.hovered || it.held);
        let area = Rect::new(c.x - 40.0, r.bottom() - 84.0, 80.0, 82.0);
        let at_hammer = self.handle(ui, Ui::id("reed-hammer"), area, &[(HARDNESS, [0.0, -1.0 / 110.0])]);

        let (gap, rest) = (reed::gap(MIDDLE, self.get(GAP)), reed::rest(MIDDLE, self.get(HEIGHT)));
        let charge = reed::capacitance(rest, gap, MIDDLE) as f32;
        let t = ui.theme;
        ui.p.clipped(r, |paint| {
            // The charge between the walls and the edge of the reed, where they face each other.
            let thick = reed::REED as f32 * MM;
            for (plate, wall, edge) in [(plates[0], plates[0].right(), c.x - HALF), (plates[1], plates[1].x, c.x + HALF)] {
                for k in 0..9 {
                    let u = (k as f32 + 0.5) / 9.0;
                    let (a, b) = (plate.y + plate.h * u, c.y + thick * (u - 0.5));
                    paint.line(Pos::new(wall, a), Pos::new(edge, b), 1.2, VOLT.alpha(0.08 + 0.55 * charge));
                }
            }
            for plate in plates {
                let color = if on { STEEL } else { STEEL.mix(INK, 0.22) };
                paint.rrect_gradient(plate, 3.0, color, color.mix(INK, 0.45));
                paint.text_in(plate, "+", Text::new(18.0, INK.alpha(0.7)).bold().align(Align::Center));
            }
            let swing = if self.playing { (self.tel.swing * MM).min(90.0) } else { 0.0 };
            let reed_at = |dy: f32| Rect::new(c.x - HALF, c.y - 0.5 * thick + dy, 2.0 * HALF, thick);
            if swing > 0.5 {
                for k in 1..=4 {
                    for way in [1.0, -1.0] {
                        paint.rrect(reed_at(way * swing * k as f32 / 4.0), 3.0, STEEL.alpha(0.10));
                    }
                }
            }
            paint.rrect_gradient(reed_at(0.0), 3.0, STEEL.mix(Color::WHITE, 0.3), STEEL.mix(INK, 0.3));

            // The same reed from the side, small: clamped, with its drop of solder.
            let side = Rect::new(r.x + 18.0, c.y - 40.0, 150.0, 80.0);
            paint.rrect_gradient(Rect::new(side.x, c.y - 16.0, 26.0, 32.0), 3.0, STEEL.mix(INK, 0.45), STEEL.mix(INK, 0.7));
            let small = 0.3 * swing;
            let end = Pos::new(side.right() - 14.0, c.y);
            if small > 0.3 {
                paint.polygon(&[Pos::new(side.x + 26.0, c.y), Pos::new(end.x, end.y - small), Pos::new(end.x, end.y + small)], STEEL.alpha(0.2));
            }
            paint.line(Pos::new(side.x + 24.0, c.y), end, 3.0, STEEL);
            let solder = [(-18.0, -1.0), (-12.0, -12.0), (-2.0, -12.0), (0.0, -1.0)].map(|(x, y)| Pos::new(end.x + x, c.y + y));
            paint.polygon(&solder, STEEL.mix(INK, 0.3));
            paint.text(Pos::new(side.x, c.y + 34.0), "from the side", Text::new(10.0, t.text_faint));

            let hard = self.get(HARDNESS) as f32;
            let top = c.y + 0.5 * thick + 4.0 + (r.bottom() - c.y - 0.5 * thick - 66.0) * (1.0 - self.flight());
            look::hammer(paint, Pos::new(c.x, top), hard, r.bottom(), at_hammer.hovered || at_hammer.held);
            let style = |on: bool| Text::new(11.0, if on { t.text } else { t.text_dim });
            paint.text(Pos::new(c.x, c.y - 0.5 * thick - 14.0 - rest.min(0.0).abs() as f32 * 4.0), "Reed", style(false).align(Align::Center));
            paint.text(Pos::new(plates[1].right() - 4.0, plates[1].y - 12.0), "Charged plate", style(on).align(Align::Right));
            paint.text(Pos::new(c.x + 34.0, r.bottom() - 18.0), "Hammer", style(at_hammer.hovered || at_hammer.held));
        });
        let words = format!("Slot {} ({gap:.2} mm)  \u{b7}  height {}", self.text(GAP), self.text(HEIGHT));
        if left.held || right.held {
            self.hint = words;
        } else {
            let more = "A tight slot bites, a wide one is smooth. Level with the plate the reed is hollow, to a side it is full.";
            for plate in plates {
                self.hover(ui, plate, &format!("{words}.  {more}"));
            }
        }
        self.hammer_hint(ui, area, at_hammer.held, "", None);
        self.bar(ui, DRIVE, Rect::new(r.right() - 186.0, r.bottom() - 46.0, 170.0, 34.0), true);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_plate_stays_in_the_picture_and_the_reed_outside_it() {
        let r = super::super::areas(Rect::new(0.0, 0.0, super::super::WIDTH, super::super::HEIGHT)).picture;
        for gap in [0.0, 1.0] {
            for height in [-1.0, 1.0] {
                let [a, b] = plates(r, gap, height);
                assert!(a.x > r.x + 100.0 && b.right() < r.right() && a.y > r.y && a.bottom() < r.bottom(), "{a:?} {b:?} {r:?}");
                assert!(a.right() < middle(r).x - HALF && b.x > middle(r).x + HALF);
            }
        }
    }
}
