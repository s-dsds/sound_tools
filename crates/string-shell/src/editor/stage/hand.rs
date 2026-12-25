//! The striking hand, and the palm (or the foam) that mutes.
//!
//! Drawn like a cut-out: flat colours and one line around every finger. Up to a point of Attack
//! it plucks with two fingers, past it a pick is held, unless the style says what it holds.

use super::{Board, Stage};
use string_engine::Kind;
use ui_kit::{Align, Color, Painter, Pos, Rect, Shade, Text};

/// From this Attack on the hand holds a pick.
pub(super) const PICK: f32 = 0.62;

/// What the striking hand holds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Grip {
    #[default]
    Nothing,
    Pick,
    Bow,
    /// Knocks on the wood below the strings.
    Knock,
}

impl Grip {
    /// For the style with this key and an Attack.
    pub fn of(style: &str, hard: f32) -> Self {
        match style {
            "bow" => Grip::Bow,
            "pick" => Grip::Pick,
            "knock" => Grip::Knock,
            "pluck" | "thumb" | "slap" => Grip::Nothing,
            _ if hard >= PICK => Grip::Pick,
            _ => Grip::Nothing,
        }
    }
}

/// How far a hand with a bow goes to either side of the middle, and the seconds most of it takes.
const BOWING: (f32, f64) = (26.0, 0.9);

/// A finger from its knuckle to its tip, and how thick it is.
struct Finger(&'static [(f32, f32)], f32);

/// Points are from the tips, which are on the strings; the arm comes in from below.
const PLUCKING: [Finger; 5] = [
    Finger(&[(72.0, 44.0), (62.0, 22.0), (56.0, 16.0)], 12.5),
    Finger(&[(64.0, 36.0), (46.0, 12.0), (38.0, 8.0)], 13.5),
    Finger(&[(54.0, 30.0), (30.0, 3.0), (14.0, -5.0)], 14.0),
    Finger(&[(42.0, 32.0), (17.0, 9.0), (1.0, 2.0)], 14.0),
    Finger(&[(40.0, 58.0), (12.0, 52.0), (-10.0, 41.0)], 15.5),
];
const PICKING: [Finger; 5] = [
    Finger(&[(76.0, 46.0), (66.0, 24.0), (62.0, 20.0)], 12.0),
    Finger(&[(68.0, 38.0), (54.0, 14.0), (48.0, 12.0)], 13.0),
    Finger(&[(58.0, 32.0), (40.0, 9.0), (32.0, 8.0)], 13.5),
    Finger(&[(44.0, 32.0), (22.0, 13.0), (9.0, 14.0)], 14.0),
    Finger(&[(44.0, 58.0), (22.0, 40.0), (4.0, 20.0)], 15.0),
];

impl Stage {
    /// Where the tips are for a hand at `x`: on the string played last, or in the middle.
    fn tips(&self, x: f32) -> Pos {
        let b = &self.board;
        let guitar = self.kind.is_guitar();
        if self.grip == Grip::Bow {
            // At the end of the bow below the strings: down with one note and up with the next.
            let gone = 1.0 - 2.0 * (-(self.time - self.stroke).max(0.0) / BOWING.1).exp() as f32;
            return Pos::new(x, b.mid + b.half(x) + 16.0 + BOWING.0 * if self.strokes % 2 == 0 { -gone } else { gone });
        }
        if self.grip == Grip::Knock {
            // On the wood in the moment of the knock, then off it again.
            let off = self.stroke_now().map_or(1.0, |t| t * (2.0 - t));
            return Pos::new(x + 5.0 * off, b.mid + b.half(x) + 24.0 + 11.0 * off);
        }
        // Not all the way down to the low strings: there would be little of the hand left to see.
        let string = b.y(self.aim.min(b.count - 1), x) - b.mid;
        let mut at = Pos::new(x, if guitar { b.mid } else { b.mid + 0.65 * string });
        if let Some(t) = self.stroke_now() {
            let way = if self.up { 1.0 } else { -1.0 };
            let swing = (t * std::f32::consts::PI).sin();
            if guitar {
                // Across the strings and back.
                at.y += way * swing * (b.half(x) + 4.0);
            } else {
                at.x += 5.0 * swing;
                at.y += 6.0 * swing;
            }
        }
        at
    }

    /// Whether `at` is on a hand playing at `x`.
    pub(super) fn on_hand(&self, x: f32, at: Pos) -> bool {
        let tips = self.tips(x);
        let (dx, dy) = (at.x - tips.x, at.y - tips.y);
        // The palm and the fingers, and the arm under them.
        let hand = (-14.0..78.0).contains(&dx) && (-12.0..64.0).contains(&dy);
        hand || ((34.0..124.0).contains(&dx) && dy >= 64.0 && at.y < self.board.stage.bottom())
    }

    pub(super) fn hand(&self, p: &mut Painter, place: f32, hard: f32) {
        let look = &self.look.hand;
        let tips = self.tips(self.board.place(place));
        let at = |x: f32, y: f32| Pos::new(tips.x + x, tips.y + y);
        let floor = self.board.stage.bottom() - tips.y + 30.0;
        let pick = matches!(self.grip, Grip::Pick | Grip::Bow);
        if self.grip == Grip::Bow {
            self.bow(p, tips);
        }

        if let Some(t) = self.stroke_now().filter(|t| self.grip == Grip::Knock && *t < 0.8) {
            // The wood shakes around the spot.
            for k in 0..3 {
                let r = 15.0 + 9.0 * k as f32 + 22.0 * t;
                p.arc(at(6.0, 0.0), r, 2.2, 4.4, 2.0, look.cuff.alpha((0.8 - t) * (0.9 - 0.25 * k as f32)));
            }
        }
        // Its shadow on the instrument.
        for (x, y) in if pick { [(12.0, 16.0), (8.0, 28.0)] } else { [(6.0, 8.0), (-6.0, 48.0)] } {
            p.polyline(&[at(66.0, 56.0), at(x + 22.0, y + 5.0), at(x, y)], 19.0, Color::BLACK.alpha(0.22));
        }
        // The arm, in its sleeve.
        let wrist = [(62.0, 56.0), (80.0, 96.0), (92.0, floor)];
        let line: Vec<Pos> = wrist.iter().map(|&(x, y)| at(x, y)).collect();
        p.polyline(&line, 39.0, look.line);
        p.polyline(&line, 36.0, look.fill);
        let sleeve = |p: &mut Painter, from: f32, wide: f32, color: Color, edge: Color| {
            let x = 62.0 + (from - 56.0) * 0.46;
            let points = [
                at(x - wide, from + 0.42 * wide), at(x + wide, from - 0.42 * wide), at(x + wide + 40.0, floor + 20.0),
                at(x - wide + 34.0, floor + 20.0),
            ];
            p.polygon(&points, color);
            p.polyline(&points[..2], 2.0, edge);
            p.line(points[0], points[3], 1.6, edge);
            p.line(points[1], points[2], 1.6, edge);
        };
        sleeve(p, 88.0, 25.0, look.cuff, look.line);
        sleeve(p, 99.0, 28.0, look.sleeve, look.line);
        for (i, band) in look.bands.iter().enumerate() {
            let y = 104.0 + 8.0 * i as f32;
            let x = 62.0 + (y - 56.0) * 0.46;
            p.line(at(x - 26.0, y + 11.0), at(x + 28.0, y - 12.0), 6.5, *band);
        }
        if self.kind == Kind::Offbeat {
            // Two rows of checks around the cuff.
            for i in 0..7 {
                for row in 0..2 {
                    if (i + row) % 2 == 0 {
                        let (x, y) = (64.0 + 7.4 * i as f32 + 2.6 * row as f32, 104.0 - 3.3 * i as f32 + 6.6 * row as f32);
                        p.polygon(&[at(x, y), at(x + 7.0, y - 3.1), at(x + 9.6, y + 3.4), at(x + 2.6, y + 6.5)], look.cuff);
                    }
                }
            }
        }
        // The back of the hand.
        let back = [at(38.0, 34.0), at(60.0, 32.0), at(76.0, 46.0), at(80.0, 66.0), at(72.0, 80.0), at(50.0, 74.0), at(36.0, 56.0)];
        let back = super::art::smooth(&back, true);
        let mut around = back.clone();
        around.extend(back.first().copied());
        p.polyline(&around, 3.0, look.line);
        p.polygon(&back, look.fill);

        let fingers = if pick { &PICKING } else { &PLUCKING };
        for (i, Finger(points, width)) in fingers.iter().enumerate() {
            if self.grip == Grip::Pick && i == 4 {
                // Between the index finger and the thumb.
                let shape = [at(-6.0, -7.0), at(16.0, 2.0), at(15.0, 22.0), at(1.0, 14.0)];
                p.polygon(&shape, look.pick);
                p.polyline(&[shape[3], shape[0], shape[1]], 1.4, look.line);
            }
            let line: Vec<Pos> = points.iter().map(|&(x, y)| at(x, y)).collect();
            let line = super::art::smooth(&line, false);
            p.polyline(&line, width + 3.0, look.line);
            p.polyline(&line, *width, look.fill);
            if hard > 0.38 && !pick && i < 4 {
                // Nails show when they are used.
                if let Some(tip) = line.last() {
                    p.circle(Pos::new(tip.x - 2.0, tip.y - 1.0), 3.2, look.cuff);
                }
            }
        }
    }

    /// A bow across the strings, held at `tips`.
    fn bow(&self, p: &mut Painter, tips: Pos) {
        let top = self.board.stage.y - 8.0;
        let (hair, stick) = (tips.x + 2.0, tips.x + 13.0);
        let frog = Rect::new(hair - 3.0, tips.y - 4.0, 16.0, 34.0);
        p.line(Pos::new(hair + 9.0, top), Pos::new(hair + 9.0, tips.y + 20.0), 15.0, Color::BLACK.alpha(0.22));
        p.line(Pos::new(hair, top), Pos::new(hair, tips.y), 5.0, Color::hex(0xf1e8d0));
        p.line(Pos::new(hair + 1.5, top), Pos::new(hair + 1.5, tips.y), 0.8, Color::hex(0xb9ab88));
        p.line(Pos::new(stick, top), Pos::new(stick, tips.y + 44.0), 5.5, Color::hex(0x3a150a));
        p.line(Pos::new(stick - 1.2, top), Pos::new(stick - 1.2, tips.y + 44.0), 1.4, Color::hex(0xa8562c));
        p.rrect(frog, 2.5, Color::hex(0x15110f));
        p.circle(Pos::new(frog.x + 6.0, frog.y + 13.0), 3.0, Color::hex(0xe9e4da));
    }

    /// The handle of the palm.
    pub(super) fn palm_tab(&self, mute: f32) -> Rect {
        let b = &self.board;
        let x = b.bridge - Board::palm(mute);
        Rect::new(x - 44.0, b.mid - b.bridge_half - 38.0, 88.0, 20.0)
    }

    /// Where a palm or a piece of foam lies for this Mute, if it does.
    fn muted(&self, mute: f32) -> Option<Rect> {
        let b = &self.board;
        let (w, half) = (Board::palm(mute), b.bridge_half + 12.0);
        (w > 0.0).then(|| Rect::new(b.bridge - w, b.mid - half, w, 2.0 * half))
    }

    /// The foam under the strings of the bass guitar, with its pores.
    pub(super) fn foam(&self, p: &mut Painter, mute: f32) {
        let Some(r) = self.muted(mute) else { return };
        p.shadow(r, 4.0, 7.0, Color::BLACK.alpha(0.5));
        p.rrect_gradient(r, 4.0, Color::hex(0xd9b44a), Color::hex(0xa9812c));
        let mut seed = 7u32;
        for _ in 0..(r.w * 0.7) as usize {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            let (u, v) = ((seed >> 8 & 0xff) as f32 / 255.0, (seed >> 16 & 0xff) as f32 / 255.0);
            p.circle(
                Pos::new(r.x + 4.0 + u * (r.w - 8.0), r.y + 5.0 + v * (r.h - 10.0)), 1.0 + u, Color::hex(0x7a5a18).alpha(0.55),
            );
        }
    }

    /// The hand that mutes, and its handle.
    pub(super) fn palm(&self, p: &mut Painter, mute: f32) {
        let b = &self.board;
        let look = self.look;
        if let Some(r) = self.muted(mute).filter(|_| self.kind != Kind::Roots) {
            let w = r.w;
            // The edge of a hand laid on the strings, softer where it ends.
            let fill = look.hand.fill;
            p.shadow(r, 14.0, 8.0, Color::BLACK.alpha(0.35));
            let edge = [
                (r.x + 6.0, r.y),
                (r.x, r.y + 0.22 * r.h),
                (r.x + 4.0, r.y + 0.5 * r.h),
                (r.x - 1.0, r.y + 0.78 * r.h),
                (r.x + 8.0, r.bottom()),
                (r.right(), r.bottom() - 4.0),
                (r.right(), r.y + 4.0),
            ];
            let edge = super::art::smooth(&edge.map(|(x, y)| Pos::new(x, y)), true);
            let mut around = edge.clone();
            around.extend(edge.first().copied());
            p.polyline(&around, 2.6, look.hand.line.alpha(0.9));
            let (from, to) = (Pos::new(r.x, r.y), Pos::new(r.right(), r.bottom()));
            p.polygon_shaded(&edge, Shade::Along(from, to, fill.mix(Color::WHITE, 0.10), fill.mix(Color::BLACK, 0.22)));
            // The folds a palm gets when it bends.
            for (at, bow) in [(0.42f32, 0.16f32), (0.68, 0.10)] {
                if w * at > 9.0 {
                    let fold = |y: f32, by: f32| Pos::new(r.x + (at - by) * w, r.y + y * r.h);
                    p.polyline(
                        &super::art::smooth(&[fold(0.16, 0.0), fold(0.45, bow), fold(0.80, 0.04)], false), 1.5,
                        look.hand.line.alpha(0.4),
                    );
                }
            }
        }
        let tab = self.palm_tab(mute);
        let t = &look.theme;
        p.line(Pos::new(tab.center().x, tab.bottom()), Pos::new(tab.center().x, b.mid - b.bridge_half - 8.0), 1.6, t.accent);
        p.rrect(tab, 4.0, t.panel.alpha(0.95));
        p.rrect_stroke(tab, 4.0, 1.0, t.accent.alpha(0.9));
        let what = if self.kind == Kind::Roots { "Foam" } else { "Mute" };
        let text = format!("\u{2039}  {what} {:.0} %  \u{203a}", mute * 100.0);
        p.text_in(tab, &text, Text::new(10.0, t.text).bold().align(Align::Center));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_hand_holds_what_the_style_needs_and_else_what_attack_says() {
        assert_eq!((Grip::of("bow", 0.1), Grip::of("pick", 0.1), Grip::of("thumb", 1.0)), (Grip::Bow, Grip::Pick, Grip::Nothing));
        assert_eq!((Grip::of("finger", 0.2), Grip::of("strum", 0.9)), (Grip::Nothing, Grip::Pick));
    }

    #[test]
    fn a_knock_hits_the_wood_and_not_the_strings() {
        let area = Rect::new(0.0, 0.0, 1100.0, 250.0);
        let mut stage = Stage::new(Kind::Upright, &crate::looks::UPRIGHT, area);
        let x = stage.board.place(0.4);
        assert!(stage.board.spot(stage.tips(x)).is_some(), "plucking is on the strings");
        stage.grip = Grip::of("knock", 0.9);
        let rests = stage.tips(x);
        (stage.stroke, stage.time) = (1.0, 1.0);
        let hits = stage.tips(x);
        for at in [rests, hits] {
            assert!(stage.board.spot(at).is_none() && area.contains(at), "{at:?}");
        }
        assert!(hits.y < rests.y && stage.on_hand(x, hits));
    }
}
