//! What stands still behind the strings: the dark, the instrument as a glow at the right, its neck. Four
//! outlines of nobody's instruments.

use super::board::{Board, BRIDGE, NUT};
use string_engine::Kind;
use ui_kit::{Color, Painter, Pos, Rect, Shade, Theme};

/// Points of a curve.
const PARTS: usize = 18;

/// An outline made of curves, in pixels from the corner of the stage.
struct Outline {
    points: Vec<Pos>,
    corner: Pos,
}

impl Outline {
    fn from(b: &Board, x: f32, y: f32) -> Self {
        let corner = Pos::new(b.stage.x, b.stage.y);
        Self { points: vec![corner + Pos::new(x, y)], corner }
    }

    /// A curve pulled towards two points on its way to a third.
    fn curve(mut self, towards: [(f32, f32); 2], to: (f32, f32)) -> Self {
        let a = self.points[self.points.len() - 1];
        let [b, c, d] = [towards[0], towards[1], to].map(|(x, y)| self.corner + Pos::new(x, y));
        self.points.extend((1..=PARTS).map(|i| {
            let t = i as f32 / PARTS as f32;
            let u = 1.0 - t;
            let at = |a: f32, b: f32, c: f32, d: f32| u * u * u * a + 3.0 * u * u * t * b + 3.0 * u * t * t * c + t * t * t * d;
            Pos::new(at(a.x, b.x, c.x, d.x), at(a.y, b.y, c.y, d.y))
        }));
        self
    }

    fn line(mut self, x: f32, y: f32) -> Self {
        self.points.push(self.corner + Pos::new(x, y));
        self
    }

    /// The same outline so many pixels further in. Good enough for the small steps used here.
    fn inside(&self, by: f32) -> Vec<Pos> {
        let n = self.points.len();
        (0..n)
            .map(|i| {
                let (a, b) = (self.points[i.saturating_sub(1)], self.points[(i + 1).min(n - 1)]);
                let (dx, dy) = (b.x - a.x, b.y - a.y);
                let long = dx.hypot(dy).max(1e-3);
                self.points[i] + Pos::new(-dy / long * by, dx / long * by)
            })
            .collect()
    }
}

/// The body from the lower end of the neck round to its upper end, clockwise as it is seen.
fn outline(b: &Board) -> Outline {
    match b.kind {
        // Shoulders that fall away from the neck, and the waist where the bow needs room.
        Kind::Upright => Outline::from(b, 356.0, 216.0)
            .curve([(420.0, 222.0), (452.0, 300.0), ], (610.0, 330.0))
            .line(872.0, 330.0)
            .curve([(900.0, 300.0), (930.0, 281.0)], (1010.0, 280.0))
            .curve([(1090.0, 279.0), (1118.0, 300.0)], (1140.0, 330.0))
            .line(1270.0, 330.0)
            .line(1270.0, -40.0)
            .line(1140.0, -40.0)
            .curve([(1118.0, -12.0), (1090.0, 9.0)], (1010.0, 8.0))
            .curve([(930.0, 7.0), (900.0, -12.0)], (872.0, -40.0))
            .line(610.0, -40.0)
            .curve([(452.0, -14.0), (420.0, 62.0)], (356.0, 68.0)),
        // Hollow, with a full shoulder and one round bay for the hand.
        Kind::Offbeat => Outline::from(b, 712.0, 226.0)
            .curve([(690.0, 236.0), (640.0, 246.0)], (604.0, 340.0))
            .line(1270.0, 340.0)
            .line(1270.0, -40.0)
            .line(1000.0, -40.0)
            .curve([(930.0, 2.0), (860.0, 26.0)], (800.0, 14.0))
            .curve([(764.0, 6.0), (742.0, -14.0)], (712.0, -6.0))
            .curve([(684.0, 4.0), (692.0, 40.0)], (724.0, 50.0))
            .curve([(734.0, 54.0), (738.0, 58.0)], (738.0, 66.0)),
        // Solid, with two horns like flames.
        Kind::Wacka => Outline::from(b, 772.0, 232.0)
            .curve([(774.0, 246.0), (738.0, 240.0)], (712.0, 252.0))
            .curve([(672.0, 272.0), (706.0, 308.0)], (770.0, 296.0))
            .curve([(850.0, 280.0), (900.0, 288.0)], (980.0, 330.0))
            .line(1270.0, 330.0)
            .line(1270.0, -40.0)
            .line(1060.0, -40.0)
            .curve([(960.0, 10.0), (880.0, 34.0)], (806.0, 14.0))
            .curve([(764.0, 0.0), (726.0, 6.0)], (736.0, 28.0))
            .curve([(744.0, 44.0), (782.0, 38.0)], (782.0, 58.0)),
        // Solid and long, its lower horn reaching far up the neck.
        Kind::Roots | Kind::Dubwise => Outline::from(b, 746.0, 226.0)
            .curve([(746.0, 246.0), (690.0, 232.0)], (642.0, 240.0))
            .curve([(582.0, 252.0), (610.0, 296.0)], (676.0, 292.0))
            .curve([(780.0, 284.0), (850.0, 270.0)], (930.0, 330.0))
            .line(1270.0, 330.0)
            .line(1270.0, -40.0)
            .line(1040.0, -40.0)
            .curve([(950.0, 22.0), (860.0, 30.0)], (790.0, 16.0))
            .curve([(724.0, 0.0), (690.0, 14.0)], (706.0, 34.0))
            .curve([(720.0, 50.0), (760.0, 44.0)], (764.0, 64.0)),
    }
}

/// The holes of a hollow one: a line with its width, and dots at its ends.
fn holes(b: &Board) -> Vec<(Outline, f32, f32)> {
    match b.kind {
        Kind::Upright => vec![
            (Outline::from(b, 1010.0, 28.0).curve([(1034.0, 66.0), (1104.0, 14.0)], (1130.0, 50.0)), 5.0, 6.0),
            (Outline::from(b, 1010.0, 262.0).curve([(1034.0, 224.0), (1104.0, 276.0)], (1130.0, 240.0)), 5.0, 6.0),
        ],
        Kind::Offbeat => vec![
            (Outline::from(b, 900.0, 34.0).curve([(960.0, 22.0), (1010.0, 26.0)], (1072.0, 20.0)), 9.0, 4.5),
            (Outline::from(b, 900.0, 268.0).curve([(960.0, 280.0), (1010.0, 276.0)], (1072.0, 282.0)), 9.0, 4.5),
        ],
        _ => Vec::new(),
    }
}

/// Everything that stands still. `frets`: whether there are any.
pub fn paint(p: &mut Painter, b: &Board, t: &Theme, frets: bool) {
    let s = b.stage;
    p.rect(s, t.bg);
    let light = Pos::new(s.x + 1010.0, b.mid);
    p.rrect_shaded(s, 0.0, Shade::Around(light, (0.0, 760.0), t.accent.mix(t.danger, 0.25).alpha(0.13), t.accent.alpha(0.0)));
    p.rrect_shaded(s, 0.0, Shade::Along(Pos::new(s.x, 0.0), Pos::new(s.x + 420.0, 0.0), t.accent.alpha(0.05), t.accent.alpha(0.0)));
    body(p, b, t);
    neck(p, b, t, frets);
    bridge(p, b, t);
    // The stage ends in the dark.
    let edge = Rect::new(s.x, s.bottom() - 26.0, s.w, 26.0);
    p.rrect_gradient(edge, 0.0, t.bg.alpha(0.0), t.bg.alpha(0.55));
}

fn body(p: &mut Painter, b: &Board, t: &Theme) {
    let shape = outline(b);
    let (from, to) = (Pos::new(b.stage.x + 640.0, b.stage.y), Pos::new(b.stage.x + 1240.0, b.stage.bottom()));
    p.polygon(&shape.points, t.bg.alpha(0.6));
    p.polygon_shaded(&shape.points, Shade::Along(from, to, t.accent.alpha(0.30), t.danger.alpha(0.13)));
    let lamp = Pos::new(b.stage.x + 860.0, b.stage.y + 10.0);
    p.polygon_shaded(&shape.points, Shade::Around(lamp, (0.0, 420.0), t.accent.mix(t.text, 0.3).alpha(0.16), t.accent.alpha(0.0)));
    // Its edge glows.
    for (width, alpha) in [(18.0, 0.035), (9.0, 0.06), (4.0, 0.10)] {
        p.polyline(&shape.points, width, t.accent.alpha(alpha));
    }
    p.polyline(&shape.points, 1.4, t.accent.alpha(0.62));
    let hollow = matches!(b.kind, Kind::Upright | Kind::Offbeat);
    p.polyline(&shape.inside(-7.0), 1.0, t.accent.alpha(if hollow { 0.28 } else { 0.12 }));
    for (hole, width, dot) in holes(b) {
        let (first, last) = (hole.points[0], hole.points[hole.points.len() - 1]);
        for (color, more) in [(t.accent.alpha(0.30), 2.0), (t.bg.mix(Color::BLACK, 0.3), 0.0)] {
            p.polyline(&hole.points, width + more, color);
            p.circle(first, dot + 0.5 * more, color);
            p.circle(last, dot + 0.5 * more, color);
        }
    }
}

fn neck(p: &mut Painter, b: &Board, t: &Theme, frets: bool) {
    let edge = |x: f32, up: bool| {
        let over = 0.42 * b.gap_at(x) + 2.0;
        if up { b.top(x) - over } else { b.bottom(x) + over }
    };
    let (from, to) = (NUT - 3.0, b.end());
    let board = [
        Pos::new(from, edge(from, true)), Pos::new(to, edge(to, true)), Pos::new(to, edge(to, false)), Pos::new(from, edge(from, false)),
    ];
    p.polygon(&board, t.bg.mix(Color::BLACK, 0.25).alpha(0.86));
    p.polygon_gradient(&board, (board[0].y, board[3].y), t.text.alpha(0.055), t.text.alpha(0.015));
    let line = t.border.mix(t.text_dim, 0.25);
    p.line(board[0], board[1], 1.0, line.alpha(0.9));
    p.line(board[3], board[2], 1.0, line.alpha(0.9));
    p.line(board[1], board[2], 1.0, line.alpha(0.9));
    let numbers = [3u8, 5, 7, 9, 12, 15, 17, 19, 21, 24].into_iter().filter(|f| *f <= b.kind.frets());
    if frets {
        for fret in 1..=b.kind.frets() {
            let x = b.x(f32::from(fret));
            let (a, z) = (Pos::new(x, edge(x, true)), Pos::new(x, edge(x, false)));
            p.line(Pos::new(x + 1.5, a.y), Pos::new(x + 1.5, z.y), 1.0, Color::BLACK.alpha(0.5));
            p.line(a, z, 1.5, line);
        }
    } else {
        // Only the marks a player would have at the side of the neck.
        for fret in numbers.clone() {
            let x = b.x(f32::from(fret));
            p.line(Pos::new(x, edge(x, true)), Pos::new(x, edge(x, false)), 1.0, line.alpha(0.45));
        }
    }
    for fret in numbers {
        let x = b.finger(f32::from(fret), frets);
        for dx in if fret == 12 { &[-3.5, 3.5][..] } else { &[0.0] } {
            p.circle(Pos::new(x + dx, edge(x, false) + 9.0), 2.0, t.text_faint.alpha(0.85));
        }
    }
    // The nut.
    let nut = Rect::new(NUT - 5.0, edge(NUT, true), 5.0, edge(NUT, false) - edge(NUT, true));
    p.rrect(nut, 1.5, t.text_dim.mix(t.bg, 0.35));
}

fn bridge(p: &mut Painter, b: &Board, t: &Theme) {
    let bar = Rect::new(BRIDGE, b.top(BRIDGE) - 20.0, 10.0, b.bottom(BRIDGE) - b.top(BRIDGE) + 40.0);
    p.shadow(bar, 4.0, 14.0, Color::BLACK.alpha(0.6));
    p.rrect_gradient(bar, 3.0, t.text_dim, t.text_dim.mix(t.bg, 0.4));
    for i in 0..b.count {
        p.circle(Pos::new(bar.center().x, b.y(i, BRIDGE)), 3.0, t.bg.alpha(0.75));
    }
}
