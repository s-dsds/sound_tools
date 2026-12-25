//! The wah pedal, seen from the side, with a foot on it: a platform shoe under a flared leg.

use super::art::smooth;
use super::Board;
use crate::looks::Look;
use ui_kit::{Align, Color, Painter, Pos, Rect, Text};

pub(super) struct View {
    /// 0 is the heel down, 1 the toe.
    pub at: f32,
    pub on: bool,
    pub held: bool,
}

/// Where the pedal can be taken hold of.
pub(super) fn area(b: &Board) -> Rect {
    Rect::new(b.stage.x + 1026.0, b.stage.y + 34.0, 150.0, b.stage.h - 38.0)
}

/// The left end of the pedal on the floor.
fn corner(b: &Board) -> Pos {
    Pos::new(b.stage.x + 1034.0, b.stage.bottom() - 16.0)
}

/// What does not move: the base, a flat box with the lamp.
pub(super) fn base(p: &mut Painter, b: &Board, look: &Look, on: bool) {
    let Pos { x: left, y: floor } = corner(b);
    let t = &look.theme;
    let at = |x: f32, y: f32| Pos::new(left + x, floor - y);
    p.shadow(Rect::new(left, floor - 8.0, 134.0, 10.0), 3.0, 9.0, Color::BLACK.alpha(0.7));
    p.polygon(
        &[at(0.0, 0.0), at(0.0, 16.0), at(48.0, 22.0), at(86.0, 22.0), at(134.0, 16.0), at(134.0, 0.0)], Color::hex(0x120b07),
    );
    p.polygon(
        &[at(2.0, 2.0), at(2.0, 14.5), at(48.0, 20.0), at(86.0, 20.0), at(132.0, 14.5), at(132.0, 2.0)], Color::hex(0x55504a),
    );
    p.line(at(3.0, 14.0), at(48.0, 19.5), 1.2, Color::hex(0xb5aea2));
    p.circle(at(67.0, 11.0), 3.4, if on { t.accent } else { Color::hex(0x2a2521) });
    if on {
        p.circle(at(67.0, 11.0), 7.0, t.accent.alpha(0.25));
    }
    p.text(at(104.0, 8.0), "WAH", Text::new(9.0, Color::hex(0xf6e3bf)).bold().align(Align::Center));
}

/// What moves with the foot.
pub(super) fn draw(p: &mut Painter, b: &Board, look: &Look, view: View) {
    let Pos { x: left, y: floor } = corner(b);
    let t = &look.theme;
    let at = |x: f32, y: f32| Pos::new(left + x, floor - y);
    // The treadle turns around its middle; the toe is on the left.
    let lean = (view.at - 0.5) * 0.46;
    let (sin, cos) = lean.sin_cos();
    let c = at(67.0, 31.0);
    let on = |x: f32, y: f32| Pos::new(c.x + x * cos + y * sin, c.y - (y * cos - x * -sin));
    p.polygon(&[at(60.0, 20.0), at(74.0, 20.0), on(5.0, 0.0), on(-5.0, 0.0)], Color::hex(0x2f2a26));
    p.polyline(&[on(-64.0, 1.0), on(64.0, 1.0)], 9.0, Color::hex(0x0e0806));
    p.polyline(&[on(-63.0, 2.5), on(63.0, 2.5)], 4.0, Color::hex(0x7b736a));
    let ribs: Vec<Pos> = (0..26).map(|i| on(-60.0 + 5.0 * (i / 2 * 2 + i % 2) as f32, if i / 2 % 2 == 0 { 7.5 } else { 5.0 })).collect();
    p.polyline(&ribs, 2.0, Color::hex(0x0e0806));

    // The shoe: a sole as thick as they get, stripes, a round toe.
    let dim = if view.on { 1.0 } else { 0.45 };
    let tone = |rgb: u32| Color::hex(rgb).mix(look.stage, 1.0 - dim);
    let sole = [
        on(-58.0, 8.0), on(-60.0, 17.0), on(-52.0, 22.0), on(24.0, 24.0), on(28.0, 26.0), on(62.0, 26.0), on(60.0, 8.0),
        on(30.0, 8.0), on(24.0, 13.0), on(16.0, 8.0),
    ];
    p.polygon(&sole, tone(0xf6e3bf));
    p.polyline(&[on(-57.0, 13.0), on(18.0, 13.0)], 3.0, tone(0xf5841f));
    p.polyline(&[on(33.0, 13.0), on(60.0, 13.0)], 3.0, tone(0xf5841f));
    p.polyline(&[on(33.0, 19.0), on(61.0, 19.0)], 3.0, tone(0xc8401f));
    let upper = smooth(
        &[
            on(-58.0, 21.0), on(-60.0, 30.0), on(-48.0, 41.0), on(-24.0, 46.0), on(-4.0, 58.0), on(20.0, 72.0), on(58.0, 72.0),
            on(64.0, 46.0), on(62.0, 26.0), on(20.0, 22.0), on(-30.0, 20.0),
        ],
        true,
    );
    p.polygon(&upper, tone(0xa8341a));
    p.polyline(&smooth(&[on(-56.0, 28.0), on(-40.0, 33.0), on(-22.0, 45.0)], false), 2.0, tone(0xecb93d));
    // The leg swings a little with the ankle.
    let hem = [on(-24.0, 56.0), on(74.0, 54.0)];
    let top = b.stage.y - 6.0;
    let leg = [
        hem[0], Pos::new(c.x + 6.0, c.y - 96.0), Pos::new(c.x + 20.0, top), Pos::new(c.x + 70.0, top),
        Pos::new(c.x + 62.0, c.y - 96.0), hem[1],
    ];
    p.polygon(&leg, tone(0x5a3b86).mix(Color::hex(0x2a1409), 0.15));
    p.polyline(&[hem[0], hem[1]], 5.0, tone(0xecb93d));
    p.polyline(
        &[Pos::new(c.x + 45.0, top), Pos::new(c.x + 36.0, c.y - 96.0), Pos::new(0.5 * (hem[0].x + hem[1].x), hem[0].y - 3.0)],
        1.4, Color::BLACK.alpha(0.35),
    );

    if view.held {
        // How far it goes.
        let r = Rect::new(left - 4.0, floor - 116.0, 6.0, 90.0);
        p.rrect(r, 2.5, Color::BLACK.alpha(0.5));
        p.rrect(Rect::new(r.x, r.bottom() - r.h * view.at, r.w, (r.h * view.at).max(2.0)), 2.5, t.accent);
    }
}
