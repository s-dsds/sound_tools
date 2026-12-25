//! A cream hollow body, checks, and a wall in one strong colour.

use super::art::flat;
use super::strings::{frets, marks};
use super::{Art, Board};
use ui_kit::{Color, Painter, Pos, Rect, Shade};

const HEIGHT: f32 = 102.0;
const INK: u32 = 0x161412;
const PICKUPS: [f32; 3] = [716.0, 790.0, 864.0];

pub(super) fn draw(art: &mut Art, b: &Board) {
    let bridge = b.bridge - b.stage.x;
    art.block((0.0, 0.0), (1180.0, 2.0 * HEIGHT), 0.0, art.down(-HEIGHT, HEIGHT, Color::hex(0x1a8a80), Color::hex(0x0e625b)));
    checks(art, -HEIGHT);
    checks(art, HEIGHT - 26.0);
    body(art);
    head(art);

    // The neck, bound in cream.
    let (a, z) = (b.half(b.nut) + 9.0, b.half(b.stage.x + 694.0) + 9.0);
    let nut = b.nut - b.stage.x;
    art.shadow((560.0, 5.0), (136.0, 2.0 * z), 8.0, Color::BLACK.alpha(0.4));
    art.shape(&[(nut, -a), (696.0, -z), (696.0, z), (nut, a)], flat(0xf4e8c8));
    art.shape(
        &[(nut, 2.6 - a), (693.5, 2.6 - z), (693.5, z - 2.6), (nut, a - 2.6)],
        art.down(-z, z, Color::hex(0x4a2a1b), Color::hex(0x2b150c)),
    );
    for (x, double) in marks(b) {
        // Blocks of pearl.
        let w = if double { 20.0 } else { 15.0 };
        art.block((x - 0.5 * w, 0.0), (w, 46.0), 2.0, art.down(-23.0, 23.0, Color::hex(0xfaf6ea), Color::hex(0xc9c6b8)));
    }
    frets(art, b, 0xd9dade, 0xf6f0de);

    // Bridge and tailpiece.
    for i in 0..6 {
        let y = 41.0 * (1.0 - 0.4 * i as f32);
        art.line(&[(bridge, y), (1088.0, y * 0.9)], 1.8, Color::hex(0xd9d3c0));
    }
    art.shadow((bridge - 6.0, 4.0), (16.0, 106.0), 6.0, Color::BLACK.alpha(0.35));
    art.block((bridge - 6.0, 0.0), (14.0, 106.0), 3.0, flat(INK));
    art.block((bridge - 3.0, 0.0), (7.0, 98.0), 2.5, art.down(-49.0, 49.0, Color::hex(0xf7e3a0), Color::hex(0xb98b2c)));
    art.shape(
        &[(1084.0, -46.0), (1094.0, -46.0), (1190.0, -20.0), (1190.0, 20.0), (1094.0, 46.0), (1084.0, 46.0)],
        art.down(-46.0, 46.0, Color::hex(0xf5dc8e), Color::hex(0xa87a25)),
    );
    art.shape(&[(1102.0, -32.0), (1190.0, -9.0), (1190.0, 9.0), (1102.0, 32.0)], flat(0xe9d9b0));
    for (x, y) in [(1020.0, -78.0), (1062.0, -86.0)] {
        art.disc((x + 1.0, y + 3.0), 12.0, Shade::Flat(Color::BLACK.alpha(0.3)));
        art.disc((x, y), 11.5, art.down(y - 11.0, y + 11.0, Color::hex(0xf7e3a0), Color::hex(0xa87a25)));
        art.disc((x, y), 7.5, art.down(y - 7.0, y + 7.0, Color::hex(0xc99a3a), Color::hex(0xf2d98a)));
    }
}

/// Two rows of checks from `y` down.
fn checks(art: &mut Art, y: f32) {
    art.block((0.0, y + 13.0), (1180.0, 26.0), 0.0, flat(0xfbf5e6));
    for i in 0..91 {
        for row in 0..2 {
            if (i + row) % 2 == 0 {
                art.block((13.0 * i as f32, y + 6.5 + 13.0 * row as f32), (13.0, 13.0), 0.0, flat(INK));
            }
        }
    }
}

/// One cutaway, on the side of the high strings.
fn outline(by: f32) -> Vec<(f32, f32)> {
    let around = [
        (560.0, 40.0, -0.4, 1.0),
        (590.0, 50.0, -0.5, 0.9),
        (620.0, 74.0, -0.7, 0.7),
        (650.0, 104.0, -0.7, 0.7),
        (700.0, 132.0, -0.5, 0.9),
        (900.0, 150.0, 0.0, 1.0),
        (1200.0, 150.0, 0.0, 1.0),
        (1200.0, -150.0, 0.0, -1.0),
        (900.0, -150.0, 0.0, -1.0),
        (720.0, -138.0, -0.6, -0.8),
        (672.0, -118.0, -0.9, -0.4),
        (662.0, -96.0, -1.0, 0.1),
        (680.0, -76.0, -0.6, 0.6),
        (688.0, -60.0, -1.0, 0.0),
        (672.0, -46.0, -0.3, 0.9),
        (620.0, -41.0, -0.1, -0.6),
        (570.0, -38.0, -0.3, -0.8),
    ];
    around.iter().map(|&(x, y, nx, ny)| (x + nx * by, y + ny * by)).collect()
}

fn body(art: &mut Art) {
    art.blob(&outline(9.0), Shade::Flat(Color::BLACK.alpha(0.22)));
    art.blob(&outline(4.5), flat(INK));
    art.blob(&outline(1.5), flat(0xd8b24d));
    let cream = art.glow(850.0, -20.0, (60.0, 420.0), Color::hex(0xfffaec), Color::hex(0xe2cd9f));
    art.blob(&outline(-1.5), cream);
    art.outline(&outline(-6.0), 1.0, Color::hex(0xb9994f).alpha(0.7));
    for side in [-1.0f32, 1.0] {
        let at = |points: &[(f32, f32)]| -> Vec<(f32, f32)> { points.iter().map(|&(x, y)| (x, y * side)).collect() };
        // On one side the arm would cover it; it is there all the same.
        art.curve(
            &at(&[
                (812.0, 86.0), (802.0, 79.0), (808.0, 68.0), (830.0, 66.0), (858.0, 72.0), (886.0, 79.0), (908.0, 77.0),
                (914.0, 66.0), (902.0, 60.0),
            ]),
            6.0, Color::hex(INK),
        );
        for (x, y) in at(&[(813.0, 84.0), (901.0, 62.0)]) {
            art.disc((x, y), 5.0, flat(INK));
        }
    }
}

fn head(art: &mut Art) {
    for (i, x) in [10.0, 32.0].into_iter().enumerate() {
        for side in [-1.0, 1.0] {
            let y = side * (52.0 + 3.0 * i as f32);
            art.line(&[(x, side * 36.0), (x, y)], 4.0, Color::hex(0xc9a043));
            art.block(
                (x - 8.0, y + side * 5.0), (16.0, 12.0), 5.0,
                art.down(y - 4.0, y + 12.0, Color::hex(0xf7e3a0), Color::hex(0xa87a25)),
            );
        }
    }
    art.blob(
        &[(66.0, -40.0), (40.0, -45.0), (0.0, -50.0), (-30.0, -50.0), (-30.0, 50.0), (0.0, 50.0), (40.0, 45.0), (66.0, 40.0)],
        flat(0xf4e8c8),
    );
    art.blob(
        &[(64.0, -37.0), (40.0, -42.0), (0.0, -47.0), (-30.0, -47.0), (-30.0, 47.0), (0.0, 47.0), (40.0, 42.0), (64.0, 37.0)],
        flat(INK),
    );
}

/// The pickups; those that listen shine.
pub(super) fn pickups(p: &mut Painter, b: &Board, lit: [bool; 3]) {
    let accent = Color::hex(0xd8402c);
    for (i, on) in lit.into_iter().enumerate() {
        let c = Pos::new(b.stage.x + PICKUPS[i], b.mid);
        let r = Rect::new(c.x - 14.0, c.y - 50.0, 28.0, 100.0);
        p.shadow(r, 4.0, 5.0, Color::BLACK.alpha(0.35));
        p.rrect(r, 4.0, Color::hex(if on { 0xd9b04a } else { 0xb8a67c }));
        p.rrect(r.inset(2.5), 3.0, Color::hex(INK));
        for k in 0..6 {
            let y = b.y(k, c.x);
            p.circle(Pos::new(c.x, y), 3.6, if on { Color::hex(0xf7e3a0) } else { Color::hex(0x6d675a) });
        }
        if on {
            p.rrect(Rect::new(c.x - 6.0, r.bottom() - 5.5, 12.0, 2.5), 1.2, accent);
        }
    }
}
