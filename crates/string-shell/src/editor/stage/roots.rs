//! A black bass with a pearl guard before a wall of speakers.

use super::art::flat;
use super::strings::{frets, marks};
use super::{Art, Board};
use ui_kit::{Color, Painter, Pos, Rect, Shade};

const HEIGHT: f32 = 102.0;
/// The first pickup is at the neck, the second in two halves, the third by the bridge.
const PICKUPS: [f32; 3] = [752.0, 842.0, 946.0];

pub(super) fn draw(art: &mut Art, b: &Board) {
    let bridge = b.bridge - b.stage.x;
    speakers(art);
    body(art);
    head(art);

    let (a, z) = (b.half(b.nut) + 10.0, b.half(b.stage.x + 714.0) + 9.0);
    let nut = b.nut - b.stage.x;
    art.shadow((640.0, 5.0), (76.0, 2.0 * z), 8.0, Color::BLACK.alpha(0.6));
    art.shape(&[(nut, -a), (716.0, -z), (716.0, z), (nut, a)], flat(0x9a6b34));
    art.shape(
        &[(nut, 2.0 - a), (714.0, 2.0 - z), (714.0, z - 2.0), (nut, a - 2.0)],
        art.down(-z, z, Color::hex(0x50301e), Color::hex(0x2a160d)),
    );
    for (x, double) in marks(b) {
        for y in if double { &[-15.0, 15.0][..] } else { &[0.0] } {
            art.disc((x, *y), 5.6, art.down(y - 6.0, y + 6.0, Color::hex(0xf5f0e0), Color::hex(0xb9b3a0)));
        }
    }
    frets(art, b, 0xcfcfca, 0xe8e0cc);

    art.shadow((bridge - 12.0, 4.0), (58.0, 108.0), 8.0, Color::BLACK.alpha(0.6));
    art.block((bridge - 12.0, 0.0), (58.0, 106.0), 5.0, art.down(-53.0, 53.0, Color::hex(0xe9e7e0), Color::hex(0x77746d)));
    for i in 0..4 {
        let y = 39.0 * (1.0 - 2.0 * i as f32 / 3.0);
        art.block((bridge - 6.0, y), (24.0, 17.0), 3.0, art.down(y - 8.0, y + 8.0, Color::hex(0xfbfaf5), Color::hex(0x8d8a83)));
        art.line(&[(bridge + 18.0, y), (bridge + 42.0, y)], 2.4, Color::hex(0x55524c));
    }
}

/// Eight boxes, four wide and two high, on each side of the neck.
fn speakers(art: &mut Art) {
    art.block((0.0, 0.0), (1180.0, 2.0 * HEIGHT), 0.0, flat(0x070807));
    for i in 0..8 {
        for side in [-1.0f32, 1.0] {
            let (x, y) = (8.0 + 147.0 * i as f32, side * 60.0);
            let r = Rect::new(x, 0.0, 143.0, 116.0);
            art.block((r.x, y), (r.w, r.h), 4.0, art.down(y - 58.0, y + 58.0, Color::hex(0x2d3227), Color::hex(0x181b15)));
            let c = (x + 0.5 * r.w, y - side * 2.0);
            art.disc(c, 55.0, flat(0x0a0b09));
            art.ring(c, 53.0, 2.4, Color::hex(0x5f6555));
            // The surround, the cone, the cap.
            art.disc(c, 49.0, flat(0x191c17));
            art.disc(c, 43.0, art.glow(c.0, c.1, (6.0, 44.0), Color::hex(0x0e100c), Color::hex(0x4a4f42)));
            art.ring(c, 30.0, 1.0, Color::hex(0x4a4f43).alpha(0.5));
            art.disc(c, 15.0, art.glow(c.0 - 4.0, c.1 - 5.0, (1.0, 18.0), Color::hex(0x5d6354), Color::hex(0x1b1e18)));
        }
    }
    // Three lights along the top of the wall.
    for (i, color) in [0xd9382c, 0xf2b632, 0x2f9450].into_iter().enumerate() {
        art.block((0.0, -HEIGHT + 1.5 + 3.0 * i as f32), (1180.0, 3.0), 0.0, flat(color));
    }
}

fn outline(by: f32) -> Vec<(f32, f32)> {
    let around = [
        (690.0, 42.0, -0.2, -0.6),
        (650.0, 50.0, 0.1, -1.0),
        (606.0, 58.0, -0.2, -1.0),
        (572.0, 70.0, -0.8, -0.6),
        (562.0, 90.0, -1.0, 0.0),
        (580.0, 114.0, -0.8, 0.6),
        (640.0, 138.0, -0.4, 0.9),
        (780.0, 150.0, 0.0, 1.0),
        (960.0, 148.0, 0.1, 1.0),
        (1070.0, 122.0, 0.6, 0.8),
        (1126.0, 68.0, 0.9, 0.4),
        (1140.0, 0.0, 1.0, 0.0),
        (1126.0, -68.0, 0.9, -0.4),
        (1070.0, -122.0, 0.6, -0.8),
        (960.0, -148.0, 0.1, -1.0),
        (780.0, -150.0, 0.0, -1.0),
        (686.0, -134.0, -0.4, -0.9),
        (642.0, -112.0, -0.9, -0.5),
        (632.0, -92.0, -1.0, 0.0),
        (646.0, -75.0, -0.7, 0.7),
        (680.0, -64.0, -0.1, 1.0),
        (704.0, -52.0, -0.4, 0.8),
        (708.0, -43.0, -0.4, 0.4),
    ];
    around.iter().map(|&(x, y, nx, ny)| (x + nx * by, y + ny * by)).collect()
}

fn body(art: &mut Art) {
    art.blob(&outline(10.0), Shade::Flat(Color::BLACK.alpha(0.55)));
    art.blob(&outline(2.0), flat(0x9b8a55));
    let black = art.glow(860.0, -70.0, (20.0, 430.0), Color::hex(0x33352f), Color::hex(0x070807));
    art.blob(&outline(0.0), black);
    art.curve(
        &[(620.0, 128.0), (582.0, 106.0), (573.0, 86.0), (590.0, 72.0), (640.0, 60.0)], 2.2, Color::hex(0xffffff).alpha(0.30),
    );
    // Pearl, in clouds.
    let guard = [
        (704.0, -60.0), (724.0, -82.0), (780.0, -92.0), (880.0, -88.0), (930.0, -72.0), (1000.0, -74.0), (1060.0, -92.0),
        (1100.0, -84.0), (1106.0, -66.0), (1060.0, -58.0), (988.0, -56.0), (930.0, -48.0), (908.0, 0.0), (900.0, 58.0),
        (860.0, 74.0), (780.0, 78.0), (700.0, 76.0), (650.0, 82.0), (634.0, 74.0), (660.0, 60.0), (700.0, 54.0),
    ];
    let under: Vec<(f32, f32)> = guard.iter().map(|&(x, y)| (x, y + 3.0)).collect();
    art.blob(&under, Shade::Flat(Color::BLACK.alpha(0.5)));
    art.blob(&guard, art.down(-92.0, 82.0, Color::hex(0xf6f3e6), Color::hex(0xc4c1b2)));
    let clouds = [
        (740.0, -70.0, 26.0), (800.0, -76.0, 34.0), (866.0, -68.0, 28.0), (726.0, 62.0, 22.0), (790.0, 64.0, 34.0),
        (850.0, 58.0, 24.0), (676.0, 70.0, 16.0), (1040.0, -72.0, 20.0),
    ];
    for (i, (x, y, w)) in clouds.into_iter().enumerate() {
        let tint = if i % 2 == 0 { 0xffffff } else { 0xa9b1a6 };
        art.blob(
            &[
                (x - w, y), (x - 0.3 * w, y - 7.0), (x + 0.6 * w, y - 4.0), (x + w, y + 2.0), (x + 0.2 * w, y + 7.0),
                (x - 0.6 * w, y + 5.0),
            ],
            Shade::Flat(Color::hex(tint).alpha(0.42)),
        );
    }
    art.outline(&guard, 1.4, Color::hex(0x2b2c27));
    for (x, y) in [(728.0, -72.0), (860.0, -82.0), (690.0, 68.0), (886.0, 60.0), (980.0, -65.0)] {
        art.disc((x, y), 2.3, flat(0x7d7c72));
    }
    for (x, y) in [(1032.0, -76.0), (1078.0, -76.0)] {
        art.disc((x + 1.0, y + 3.0), 12.0, Shade::Flat(Color::BLACK.alpha(0.5)));
        art.disc((x, y), 11.5, art.down(y - 11.0, y + 11.0, Color::hex(0xf0efe9), Color::hex(0x6d6b64)));
        art.disc((x, y), 7.5, art.down(y - 7.0, y + 7.0, Color::hex(0xa3a199), Color::hex(0xe4e2da)));
    }
}

fn head(art: &mut Art) {
    for x in [2.0, 34.0] {
        for side in [-1.0, 1.0] {
            art.line(&[(x, side * 34.0), (x, side * 52.0)], 5.0, Color::hex(0x8d8a83));
            art.block(
                (x - 11.0, side * 57.0), (22.0, 15.0), 7.0,
                art.down(side * 57.0 - 7.0, side * 57.0 + 7.0, Color::hex(0xeceae3), Color::hex(0x77746d)),
            );
        }
    }
    art.blob(
        &[(64.0, -38.0), (36.0, -41.0), (0.0, -44.0), (-30.0, -40.0), (-30.0, 44.0), (0.0, 46.0), (40.0, 42.0), (64.0, 38.0)],
        flat(0x9b8a55),
    );
    art.blob(
        &[(64.0, -36.0), (36.0, -39.0), (0.0, -42.0), (-30.0, -38.0), (-30.0, 42.0), (0.0, 44.0), (40.0, 40.0), (64.0, 36.0)],
        flat(0x0e100d),
    );
}

/// Covers with a lamp in those that listen. The middle one is split, as on the bass everybody
/// knows.
pub(super) fn pickups(p: &mut Painter, b: &Board, lit: [bool; 3]) {
    let mut cover = |x: f32, from: usize, to: usize, on: bool| {
        let (x, top, bottom) = (b.stage.x + x, b.y(to, b.stage.x + x) - 11.0, b.y(from, b.stage.x + x) + 11.0);
        let r = Rect::new(x - 16.0, top, 32.0, bottom - top);
        p.shadow(r, 4.0, 5.0, Color::BLACK.alpha(0.5));
        p.rrect_gradient(r, 4.0, Color::hex(0x34372f), Color::hex(0x10120f));
        p.rrect_stroke(r, 4.0, 1.0, if on { Color::hex(0xf2b632) } else { Color::hex(0x565a4e) });
        for k in from..=to {
            let y = b.y(k, x);
            for d in [-5.5, 5.5] {
                p.circle(Pos::new(x, y + d), 3.0, Color::hex(if on { 0xf2b632 } else { 0x6c6f63 }));
            }
        }
    };
    cover(PICKUPS[0], 0, 3, lit[0]);
    cover(PICKUPS[1] - 18.0, 0, 1, lit[1]);
    cover(PICKUPS[1] + 18.0, 2, 3, lit[1]);
    cover(PICKUPS[2], 0, 3, lit[2]);
}
