//! The tine piano, seen from the side: tine and tone bar, hammer, and the pickup to drag around.

use super::look::{self, COPPER, INK, STEEL};
use super::{Editor, HARDNESS, MIDDLE};
use keys_engine::params::{tine as p, TINE};
use keys_engine::tine;
use ui_kit::{Align, Color, Pos, Rect, Text, Ui};

/// Pixels of a millimetre around the tip. (Along the tine there is no scale.)
const MM: f32 = 20.0;
const GAP: usize = TINE.at(p::GAP);
const HEIGHT: usize = TINE.at(p::HEIGHT);

/// Where the tine rests, from its root to its tip.
fn line(r: Rect) -> (Pos, Pos) {
    let y = r.y + 0.48 * r.h;
    (Pos::new(r.x + 104.0, y), Pos::new(r.x + 0.68 * r.w, y))
}

/// The face of the magnet: its middle.
fn face(r: Rect, gap: f64, height: f64) -> Pos {
    let tip = line(r).1;
    Pos::new(tip.x + tine::gap(MIDDLE, gap) as f32 * MM, tip.y + tine::rest(MIDDLE, height) as f32 * MM)
}

/// What can be taken of the pickup.
pub(super) fn pickup(r: Rect, gap: f64, height: f64) -> Rect {
    let face = face(r, gap, height);
    Rect::new(face.x - 6.0, face.y - 40.0, 110.0, 80.0)
}

/// How far the tine is bent at `u` of its length, 1 at the tip.
fn bend(u: f32) -> f32 {
    u * u * (3.0 - u) * 0.5
}

impl Editor {
    pub(super) fn tine_picture(&mut self, ui: &mut Ui, r: Rect) {
        // On top first: whoever sees the press first has it.
        let taken = pickup(r, self.get(GAP), self.get(HEIGHT));
        // The magnet goes with the pointer: 0.9 decades of distance, twice 3 mm of height.
        let moves = [(GAP, [1.0 / 95.0, 0.0]), (HEIGHT, [0.0, 1.0 / (6.0 * f64::from(MM))])];
        let at_pickup = self.handle(ui, Ui::id("tine-pickup"), taken, &moves);
        let (root, tip) = line(r);
        let long = tip.x - root.x;
        let bell = self.get(TINE.at(p::BELL));
        let strike = root.x + long * tine::strike(MIDDLE, bell) as f32;
        let hammer = Rect::new(strike - 26.0, tip.y + 6.0, 52.0, r.bottom() - tip.y - 8.0);
        let moves = [(TINE.at(p::BELL), [-3.4 / f64::from(long), 0.0]), (HARDNESS, [0.0, -1.0 / 110.0])];
        let at_hammer = self.handle(ui, Ui::id("tine-hammer"), hammer, &moves);
        let bar_index = TINE.at(p::BAR);
        let bar = self.get(bar_index) as f32;
        let bar_area = Rect::new(root.x - 30.0, r.y + 14.0, 0.62 * long + 30.0, 62.0);
        let at_bar = self.handle(ui, Ui::id("tine-bar"), bar_area, &[(bar_index, [0.0, -1.0 / 90.0])]);

        let (gap, height) = (self.get(GAP), self.get(HEIGHT));
        let face = face(r, gap, height);
        let label = Text::new(11.0, ui.theme.text_dim);
        let bright = Text::new(11.0, ui.theme.text);
        ui.p.clipped(r, |paint| {
            // The field: everywhere on an arc through both edges of the face the magnet is seen under the
            // same angle, and that is the field.
            let half = tine::FACE as f32 * MM;
            for (i, level) in [0.75f32, 0.5, 0.33, 0.22, 0.15, 0.1].into_iter().enumerate() {
                let angle = level * std::f32::consts::PI;
                let (radius, middle) = (half / angle.sin(), half / angle.tan());
                let edge = (half / radius).clamp(-1.0, 1.0).asin();
                let edge = if middle < 0.0 { edge } else { std::f32::consts::PI - edge };
                let arc: Vec<Pos> = (0..=32)
                    .map(|k| {
                        let a = edge * (k as f32 / 16.0 - 1.0);
                        Pos::new(face.x - middle - radius * a.cos(), face.y + radius * a.sin())
                    })
                    .collect();
                paint.polyline(&arc, 1.2, COPPER.alpha(0.55 - 0.07 * i as f32));
            }

            // Root, tone bar and tine.
            let thick = 7.0 + 15.0 * bar;
            let bar_y = root.y - 74.0;
            let lit = if at_bar.hovered || at_bar.held { Color::WHITE } else { STEEL };
            let tone_bar = Rect::new(root.x - 34.0, bar_y - 0.5 * thick, 0.62 * long + 34.0, thick);
            paint.rrect_gradient(tone_bar, 3.0, lit.mix(INK, 0.35), lit.mix(INK, 0.62));
            paint.rrect_gradient(Rect::new(root.x - 34.0, bar_y - 14.0, 34.0, 104.0), 5.0, STEEL.mix(INK, 0.45), STEEL.mix(INK, 0.7));
            for y in [bar_y, root.y] {
                paint.circle(Pos::new(root.x - 17.0, y), 5.0, INK.alpha(0.6));
            }
            let swing = if self.playing { (self.tel.swing * MM).min(64.0) } else { 0.0 };
            if swing > 0.3 {
                let side = |way: f32| (0..=24).map(move |k| (k as f32 / 24.0, way));
                let shape: Vec<Pos> =
                    side(1.0).chain(side(-1.0).rev()).map(|(u, way)| Pos::new(root.x + long * u, root.y + way * swing * bend(u))).collect();
                paint.polygon(&shape, STEEL.alpha(0.16));
                for way in [1.0, -1.0] {
                    let edge: Vec<Pos> = side(way).map(|(u, way)| Pos::new(root.x + long * u, root.y + way * swing * bend(u))).collect();
                    paint.polyline(&edge, 1.4, STEEL.alpha(0.6));
                }
            }
            paint.line(Pos::new(root.x - 2.0, root.y), tip, 4.0, STEEL.mix(INK, if swing > 0.3 { 0.35 } else { 0.0 }));
            // The tuning spring.
            for k in 0..7 {
                let x = tip.x - 0.16 * long + 4.0 * k as f32;
                paint.line(Pos::new(x, tip.y - 5.0), Pos::new(x + 2.0, tip.y + 5.0), 1.6, COPPER.mix(STEEL, 0.5));
            }

            // The pickup: a wedge in a coil.
            let on = at_pickup.hovered || at_pickup.held;
            let wedge = [(0.0, -half), (34.0, -23.0), (96.0, -23.0), (96.0, 23.0), (34.0, 23.0), (0.0, half)];
            let wedge: Vec<Pos> = wedge.iter().map(|(x, y)| Pos::new(face.x + x, face.y + y)).collect();
            paint.polygon(&wedge, STEEL.mix(INK, if on { 0.25 } else { 0.45 }));
            let coil = Rect::new(face.x + 40.0, face.y - 36.0, 44.0, 72.0);
            paint.rrect_gradient(coil, 4.0, COPPER.mix(Color::WHITE, if on { 0.25 } else { 0.08 }), COPPER.mix(INK, 0.45));
            for k in 1..9 {
                let x = coil.x + coil.w * k as f32 / 9.0;
                paint.vline(x, coil.y + 3.0, coil.bottom() - 3.0, INK.alpha(0.35));
            }

            // The hammer, flying when a key is struck.
            let hard = self.get(HARDNESS) as f32;
            let top = tip.y + 8.0 + 34.0 * (1.0 - self.flight());
            look::hammer(paint, Pos::new(strike, top), hard, r.bottom(), at_hammer.hovered || at_hammer.held);

            let words = |at: Pos, name: &str, on: bool, align: Align| (at, name.to_owned(), if on { bright } else { label }.align(align));
            for (at, text, style) in [
                words(Pos::new(coil.center().x, face.y + 50.0), "Pickup", on, Align::Center),
                words(Pos::new(strike + 32.0, r.bottom() - 20.0), "Hammer", at_hammer.hovered || at_hammer.held, Align::Left),
                words(Pos::new(root.x + 8.0, bar_y - 24.0), "Tone bar", at_bar.hovered || at_bar.held, Align::Left),
            ] {
                paint.text(at, &text, style);
            }
        });
        let distance = tine::gap(MIDDLE, gap);
        let more = "Closer barks, further is round. Level with the tine the octave sings, off to a side the note itself.";
        self.hover(ui, taken, &format!("Pickup: {distance:.1} mm away, height {}.  {more}", self.text(HEIGHT)));
        if at_pickup.held {
            self.hint = format!("Distance {} ({distance:.1} mm)  \u{b7}  height {}", self.text(GAP), self.text(HEIGHT));
        }
        if !at_pickup.hovered && !at_pickup.held {
            self.hammer_hint(ui, hammer, at_hammer.held, "Left, toward the root: more bell.", Some(TINE.at(p::BELL)));
            self.hover_param(ui, bar_area, bar_index);
        }
    }

    /// The hint of a hammer, whose sideways move is another thing in each instrument.
    pub(super) fn hammer_hint(&mut self, ui: &Ui, rect: Rect, held: bool, sideways: &str, other: Option<usize>) {
        let name = |i: usize| keys_engine::params::table()[i].spec.name.to_lowercase();
        let more = other.map_or(String::new(), |i| format!("  \u{b7}  {} {}", name(i), self.text(i)));
        if held {
            self.hint = format!("Hammer {}{more}", self.text(HARDNESS));
        } else {
            self.hover(ui, rect, &format!("Hammer {}{more}.  Up: a harder tip, that wakes the overtones. {sideways}", self.text(HARDNESS)));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pickup_stays_in_the_picture_wherever_it_is_put() {
        let r = super::super::areas(Rect::new(0.0, 0.0, super::super::WIDTH, super::super::HEIGHT)).picture;
        for gap in [0.0, 0.5, 1.0] {
            for height in [-1.0, 0.0, 1.0] {
                let p = pickup(r, gap, height);
                assert!(p.x > line(r).1.x && p.right() < r.right() && p.y > r.y && p.bottom() < r.bottom(), "{gap} {height}: {p:?} in {r:?}");
            }
        }
        assert!(pickup(r, 0.1, 0.0).x < pickup(r, 0.9, 0.0).x && pickup(r, 0.5, 0.5).y > pickup(r, 0.5, -0.5).y);
    }
}
