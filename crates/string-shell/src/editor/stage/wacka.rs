//! A sunburst guitar in front of seventies stripes.

use super::art::flat;
use super::strings::{frets, marks};
use super::{Art, Board};
use ui_kit::{Color, Painter, Pos, Shade};

const HEIGHT: f32 = 102.0;
const PICKUPS: [f32; 3] = [668.0, 742.0, 816.0];

pub(super) fn draw(art: &mut Art, b: &Board) {
    let bridge = b.bridge - b.stage.x;
    art.block((0.0, 0.0), (1180.0, 2.0 * HEIGHT), 0.0, art.down(-HEIGHT, HEIGHT, Color::hex(0x43230f), Color::hex(0x2a1409)));
    stripes(art);
    body(art);
    head(art);

    // A maple neck.
    let (a, z) = (b.half(b.nut) + 8.0, b.half(b.stage.x + 636.0) + 8.0);
    let nut = b.nut - b.stage.x;
    art.shadow((560.0, 5.0), (78.0, 2.0 * z), 7.0, Color::BLACK.alpha(0.45));
    art.shape(&[(nut, -a), (638.0, -z), (638.0, z), (nut, a)], flat(0x7d4a1c));
    art.shape(
        &[(nut, 1.5 - a), (636.5, 1.5 - z), (636.5, z - 1.5), (nut, a - 1.5)],
        art.down(-z, z, Color::hex(0xefc27a), Color::hex(0xbf8338)),
    );
    for (x, double) in marks(b) {
        for y in if double { &[-17.0, 17.0][..] } else { &[0.0] } {
            art.disc((x, *y), 5.6, flat(0x23130a));
        }
    }
    frets(art, b, 0xf4f0e6, 0xf6ecd2);

    // Bridge: a chrome plate with six saddles.
    art.shadow((bridge - 10.0, 3.0), (40.0, 104.0), 6.0, Color::BLACK.alpha(0.45));
    art.block((bridge - 10.0, 0.0), (40.0, 102.0), 4.0, art.down(-51.0, 51.0, Color::hex(0xf3f1ec), Color::hex(0x8f8b84)));
    for i in 0..6 {
        let y = 41.0 * (1.0 - 0.4 * i as f32);
        art.block((bridge - 5.0, y), (22.0, 12.0), 2.0, art.down(y - 6.0, y + 6.0, Color::hex(0xffffff), Color::hex(0xa9a59d)));
        art.disc((bridge + 23.0, y), 2.4, flat(0x3a3632));
    }
    for (x, y) in [(934.0, -52.0), (962.0, -20.0), (966.0, 20.0)] {
        art.disc((x + 1.0, y + 3.0), 12.5, Shade::Flat(Color::BLACK.alpha(0.35)));
        art.disc((x, y), 12.0, art.down(y - 12.0, y + 12.0, Color::hex(0xfff6df), Color::hex(0xcdb183)));
        art.ring((x, y), 8.0, 1.2, Color::hex(0x9b7f52).alpha(0.7));
        art.line(&[(x - 3.0, y - 4.0), (x - 7.0, y - 9.0)], 2.0, Color::hex(0xc8401f));
    }
}

/// Four bands of colour that come along the floor, duck under the neck and leave at the top.
fn stripes(art: &mut Art) {
    for (i, color) in [0x9c2f16, 0xe06a18, 0xecb93d, 0xf6e3bf].into_iter().enumerate() {
        let d = 15.5 * i as f32;
        art.curve(
            &[
                (-20.0, 92.0 - d), (150.0, 92.0 - d), (270.0 - 0.3 * d, 84.0 - d), (372.0 - d, 30.0 - 0.8 * d),
                (452.0 - d, -44.0 - 0.6 * d), (560.0, -90.0 + 46.0 - d), (720.0, -44.0 - d),
            ],
            15.8,
            Color::hex(color),
        );
        // And behind the pedal, the other way up.
        art.curve(&[(960.0, 130.0), (1010.0 + d, 60.0), (1080.0 + d, 0.0 - 0.6 * d), (1200.0, -36.0 - d)], 15.8, Color::hex(color));
    }
}

/// Two horns, the longer one on the side of the low strings.
fn outline(by: f32) -> Vec<(f32, f32)> {
    let around = [
        (612.0, 41.0, -0.2, -0.6),
        (578.0, 48.0, 0.1, -1.0),
        (540.0, 58.0, -0.2, -1.0),
        (510.0, 70.0, -0.8, -0.6),
        (500.0, 88.0, -1.0, 0.0),
        (514.0, 110.0, -0.8, 0.6),
        (560.0, 134.0, -0.4, 0.9),
        (680.0, 150.0, 0.0, 1.0),
        (860.0, 146.0, 0.2, 1.0),
        (950.0, 118.0, 0.6, 0.8),
        (992.0, 70.0, 0.9, 0.4),
        (1004.0, 10.0, 1.0, 0.0),
        (992.0, -60.0, 0.9, -0.4),
        (950.0, -114.0, 0.6, -0.8),
        (860.0, -146.0, 0.2, -1.0),
        (700.0, -150.0, 0.0, -1.0),
        (600.0, -134.0, -0.4, -0.9),
        (562.0, -112.0, -0.9, -0.5),
        (554.0, -92.0, -1.0, 0.0),
        (568.0, -74.0, -0.7, 0.7),
        (600.0, -62.0, -0.1, 1.0),
        (622.0, -50.0, -0.4, 0.8),
        (626.0, -42.0, -0.4, 0.4),
    ];
    around.iter().map(|&(x, y, nx, ny)| (x + nx * by, y + ny * by)).collect()
}

fn body(art: &mut Art) {
    art.blob(&outline(8.0), Shade::Flat(Color::BLACK.alpha(0.3)));
    art.blob(&outline(2.5), flat(0x160805));
    // Black at the edge, red inside it, amber in the middle.
    let red = art.glow(770.0, 0.0, (110.0, 262.0), Color::hex(0xb8361a), Color::hex(0x1d0805));
    art.blob(&outline(0.0), red);
    let amber = art.glow(780.0, 0.0, (40.0, 185.0), Color::hex(0xf4b244), Color::hex(0xc8431c).alpha(0.0));
    art.blob(&outline(0.0), amber);
    art.curve(&[(548.0, 128.0), (516.0, 104.0), (508.0, 84.0), (520.0, 74.0)], 2.4, Color::hex(0xffb27a).alpha(0.5));
    // The guard.
    let guard = [
        (618.0, -58.0), (640.0, -76.0), (700.0, -86.0), (800.0, -82.0), (858.0, -70.0), (930.0, -78.0), (966.0, -52.0),
        (984.0, 0.0), (976.0, 40.0), (948.0, 34.0), (924.0, 0.0), (906.0, -46.0), (866.0, -56.0), (860.0, 56.0), (800.0, 66.0),
        (700.0, 70.0), (624.0, 68.0), (590.0, 76.0), (566.0, 82.0), (572.0, 64.0), (612.0, 52.0),
    ];
    let under: Vec<(f32, f32)> = guard.iter().map(|&(x, y)| (x, y + 2.5)).collect();
    art.blob(&under, Shade::Flat(Color::BLACK.alpha(0.35)));
    art.blob(&guard, art.down(-86.0, 80.0, Color::hex(0xfff3d8), Color::hex(0xe4cb98)));
    art.outline(&guard, 1.2, Color::hex(0x8f6d3c).alpha(0.6));
    for (x, y) in [(640.0, -66.0), (720.0, -76.0), (846.0, -64.0), (700.0, 62.0), (584.0, 72.0), (846.0, 52.0)] {
        art.disc((x, y), 2.2, flat(0xa89878));
    }
}

fn head(art: &mut Art) {
    for x in [6.0, 24.0, 42.0] {
        art.disc((x, 54.0), 7.0, art.down(47.0, 61.0, Color::hex(0xf3f1ec), Color::hex(0x8f8b84)));
    }
    art.blob(
        &[(58.0, -41.0), (36.0, -44.0), (10.0, -40.0), (-30.0, -36.0), (-30.0, 52.0), (10.0, 50.0), (40.0, 46.0), (58.0, 41.0)],
        flat(0x7d4a1c),
    );
    art.blob(
        &[(58.0, -39.0), (36.0, -42.0), (10.0, -38.0), (-30.0, -34.0), (-30.0, 50.0), (10.0, 48.0), (40.0, 44.0), (58.0, 39.0)],
        art.down(-42.0, 50.0, Color::hex(0xefc27a), Color::hex(0xc48a41)),
    );
}

/// Three single coils; those that listen shine.
pub(super) fn pickups(p: &mut Painter, b: &Board, lit: [bool; 3]) {
    for (i, on) in lit.into_iter().enumerate() {
        let x = b.stage.x + PICKUPS[i];
        // The one at the bridge is set at an angle.
        let lean = if i == 2 { 9.0 } else { 0.0 };
        let at = |k: f32| Pos::new(x + lean * k, b.mid + 47.0 * k);
        p.line(Pos::new(at(-1.0).x, at(-1.0).y + 3.0), Pos::new(at(1.0).x, at(1.0).y + 3.0), 22.0, Color::BLACK.alpha(0.25));
        p.line(at(-1.0), at(1.0), 21.0, Color::hex(0x8f6d3c));
        p.line(at(-1.0), at(1.0), 18.5, if on { Color::hex(0xfffdf4) } else { Color::hex(0xe3d3ae) });
        for k in 0..6 {
            let y = b.y(k, x);
            p.circle(Pos::new(x + lean * (y - b.mid) / 47.0, y), 3.4, Color::hex(if on { 0xe06a18 } else { 0x8c8272 }));
        }
    }
}
