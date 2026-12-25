//! A double bass under blue light, as on a record sleeve.

use super::art::flat;
use super::Art;
use crate::looks::Look;
use ui_kit::{Color, Shade};

const HEIGHT: f32 = 102.0;
const NUT: f32 = 74.0;
const BOARD_END: f32 = 836.0;
const BRIDGE: f32 = 985.0;

pub(super) fn draw(art: &mut Art, look: &Look) {
    backdrop(art, look);
    body(art);
    scroll(art);
    neck(art);
    // The bridge, seen from above, and the strings going on to the tailpiece.
    art.shadow((BRIDGE - 2.0, 4.0), (16.0, 118.0), 9.0, Color::BLACK.alpha(0.6));
    art.shape(
        &[(1040.0, -33.0), (1190.0, -21.0), (1190.0, 21.0), (1040.0, 33.0)],
        art.down(-33.0, 33.0, Color::hex(0x35291f), Color::hex(0x0b0807)),
    );
    art.line(&[(1040.0, -33.0), (1040.0, 33.0)], 3.0, Color::hex(0x5b4632));
    for i in 0..4 {
        let y = 40.0 * (1.0 - 2.0 * i as f32 / 3.0);
        art.line(&[(BRIDGE, y), (1046.0, y * 0.62)], 3.4 - 0.5 * i as f32, Color::hex(0x8d8f95));
        art.disc((1051.0, y * 0.62), 3.2, flat(0x050403));
    }
    art.block((BRIDGE - 5.0, 0.0), (11.0, 112.0), 4.0, flat(0x3d2712));
    art.block((BRIDGE - 5.0, 0.0), (7.0, 108.0), 3.0, art.down(-54.0, 54.0, Color::hex(0xf0cf95), Color::hex(0xa87a41)));
}

/// Bars of light, tall and short, like a skyline or a keyboard.
fn backdrop(art: &mut Art, look: &Look) {
    let blue = look.theme.accent2;
    art.block(
        (0.0, 0.0), (1180.0, 2.0 * HEIGHT), 0.0,
        art.down(-HEIGHT, HEIGHT, look.stage.mix(blue, 0.10), look.stage.mix(Color::BLACK, 0.45)),
    );
    let bars = [
        (96.0, 58.0, 0.30), (160.0, 36.0, 0.20), (202.0, 82.0, 0.42), (290.0, 26.0, 0.18), (322.0, 66.0, 0.33),
        (394.0, 44.0, 0.24), (444.0, 92.0, 0.46), (542.0, 30.0, 0.20), (578.0, 60.0, 0.34),
    ];
    for (i, (x, w, strength)) in bars.into_iter().enumerate() {
        let color = if i == 4 { look.theme.accent.mix(look.stage, 0.25) } else { look.stage.mix(blue, strength) };
        let clear = color.alpha(0.0);
        // Hanging and standing in turns.
        if i % 2 == 0 {
            art.block((x, -58.0), (w, 88.0), 0.0, art.down(-102.0, -14.0, color, clear));
        } else {
            art.block((x, 58.0), (w, 88.0), 0.0, art.down(14.0, 102.0, clear, color));
        }
    }
}

/// Upper bouts, the waist with its corners, and the start of the lower ones.
fn outline(grown: f32) -> Vec<(f32, f32)> {
    let top = [
        (556.0, -30.0),
        (590.0, -36.0),
        (628.0, -52.0),
        (662.0, -78.0),
        (700.0, -106.0),
        (760.0, -128.0),
        (822.0, -124.0),
        (838.0, -112.0),
        (858.0, -99.0),
        (900.0, -90.0),
        (950.0, -89.0),
        (1000.0, -94.0),
        (1030.0, -106.0),
        (1046.0, -122.0),
        (1100.0, -140.0),
        (1200.0, -150.0),
    ];
    let mut all: Vec<(f32, f32)> = top.iter().map(|&(x, y)| (x - grown, y - grown)).collect();
    all.extend(top.iter().rev().map(|&(x, y)| (x - grown, -y + grown)));
    all
}

fn body(art: &mut Art) {
    art.blob(&outline(5.0), Shade::Flat(Color::BLACK.alpha(0.35)));
    art.blob(&outline(2.0), flat(0x1c0a04));
    let varnish = art.glow(880.0, -14.0, (30.0, 360.0), Color::hex(0xa5501f), Color::hex(0x3a1407));
    art.blob(&outline(0.0), varnish);
    // The grain runs along the strings.
    for i in 0..26 {
        let y = -84.0 + 6.8 * i as f32 + ((i * 37 % 11) as f32 - 5.0) * 0.3;
        let from = if y.abs() > 62.0 { 712.0 } else if y.abs() > 40.0 { 660.0 } else { 600.0 };
        let color = if i % 3 == 0 { Color::hex(0xe08a45).alpha(0.10) } else { Color::hex(0x1a0702).alpha(0.16) };
        art.line(&[(from, y), (900.0, y + ((i * 13 % 5) as f32 - 2.0)), (1180.0, y * 1.04)], 1.2, color);
    }
    // Purfling: a fine line inside the edge.
    art.outline(&outline(-7.0), 1.3, Color::hex(0x1b0903).alpha(0.8));
    art.outline(&outline(-9.5), 0.8, Color::hex(0xd8935a).alpha(0.45));
    // Light along the upper edge.
    art.curve(&[(640.0, -52.0), (672.0, -78.0), (706.0, -100.0)], 2.2, Color::hex(0xffc48a).alpha(0.35));
    for side in [-1.0, 1.0] {
        f_hole(art, side);
    }
}

fn f_hole(art: &mut Art, side: f32) {
    let at = |points: &[(f32, f32)]| -> Vec<(f32, f32)> { points.iter().map(|&(x, y)| (x, y * side)).collect() };
    let curve = at(&[
        (908.0, 74.0), (897.0, 68.0), (902.0, 57.0), (922.0, 55.0), (948.0, 62.0), (974.0, 70.0), (994.0, 68.0), (1000.0, 57.0),
        (989.0, 51.0),
    ]);
    art.curve(&curve, 7.6, Color::hex(0xd58548).alpha(0.4));
    art.curve(&curve, 5.6, Color::hex(0x080302));
    for (x, y) in at(&[(909.0, 72.5), (988.0, 52.5)]) {
        art.disc((x, y), 5.6, flat(0x080302));
    }
    for (x, y) in at(&[(945.0, 53.5), (951.0, 70.0)]) {
        art.line(&[(x, y), (x, y + side * 4.0)], 2.0, Color::hex(0x080302));
    }
}

/// The peg box and the first turn of the scroll.
fn scroll(art: &mut Art) {
    let (dark, wood, light) = (Color::hex(0x1c0a04), Color::hex(0x7a3816), Color::hex(0xc77a3e));
    for (x, y) in [(28.0, 1.0), (52.0, 1.0), (34.0, -1.0), (58.0, -1.0)] {
        // The pegs, with their big ears.
        art.line(&[(x, y * 24.0), (x - 3.0, y * 50.0)], 5.0, Color::hex(0x6b6f76));
        art.block(
            (x - 16.0, y * 56.0), (26.0, 13.0), 6.0,
            art.down(y * 56.0 - 7.0, y * 56.0 + 7.0, Color::hex(0xe9d6a4), Color::hex(0x8a6a33)),
        );
    }
    art.blob(
        &[(80.0, -31.0), (40.0, -36.0), (0.0, -46.0), (-30.0, -40.0), (-30.0, 40.0), (0.0, 46.0), (40.0, 36.0), (80.0, 31.0)],
        Shade::Flat(dark),
    );
    let face = art.glow(30.0, -12.0, (4.0, 70.0), light, wood);
    art.blob(
        &[(78.0, -28.0), (40.0, -33.0), (0.0, -43.0), (-30.0, -36.0), (-30.0, 36.0), (0.0, 43.0), (40.0, 33.0), (78.0, 28.0)],
        face,
    );
    art.block((14.0, 0.0), (52.0, 33.0), 6.0, flat(0x120603));
    // The scroll turns in on itself.
    let turn: Vec<(f32, f32)> = (0..26)
        .map(|k| {
            let a = 0.5 + k as f32 * 0.42;
            let r = 30.0 - k as f32 * 1.1;
            (-9.0 + r * a.cos() * 0.55, r * a.sin())
        })
        .collect();
    art.curve(&turn, 4.4, dark.alpha(0.85));
    art.curve(&turn, 1.6, light.alpha(0.8));
}

fn neck(art: &mut Art) {
    // The neck itself, a little wider than the board that lies on it.
    art.shape(
        &[(NUT, -33.0), (600.0, -42.0), (600.0, 42.0), (NUT, 33.0)],
        art.down(-42.0, 42.0, Color::hex(0xb0632d), Color::hex(0x4b200c)),
    );
    art.shadow((600.0, 6.0), (BOARD_END - 598.0, 104.0), 10.0, Color::BLACK.alpha(0.55));
    let half = |x: f32| 31.0 + (x - NUT) / (BRIDGE - NUT) * 19.0;
    let (a, b) = (half(NUT), half(BOARD_END));
    // Ebony: rounded across, so light lies along the middle.
    let (dark, light) = (Color::hex(0x100c0b), Color::hex(0x3b322e));
    art.shape(&[(NUT, -a), (BOARD_END, -b), (BOARD_END, 2.0), (NUT, 2.0)], art.down(-b, 0.0, dark, light));
    art.shape(&[(NUT, 0.0), (BOARD_END, 0.0), (BOARD_END, b), (NUT, a)], art.down(0.0, b, light, dark));
    art.line(&[(NUT, -a), (BOARD_END, -b)], 1.0, Color::hex(0x8a7565).alpha(0.6));
    art.line(&[(BOARD_END, -b), (BOARD_END, b)], 1.6, Color::hex(0x6a5a50));
    // No frets, but the hand has to know where it is.
    let x = |fret: f32| NUT + (BRIDGE - NUT) * (1.0 - (-fret / 12.0).exp2());
    for fret in 1..=24 {
        let at = x(fret as f32);
        let h = half(at);
        art.line(&[(at, -h + 1.0), (at, h - 1.0)], 1.0, Color::WHITE.alpha(if fret % 12 == 0 { 0.22 } else { 0.075 }));
    }
    for fret in [3, 5, 7, 9, 12, 15, 17, 19, 24] {
        let at = x(fret as f32);
        art.disc((at, half(at) - 3.5), if fret == 12 { 3.0 } else { 2.3 }, flat(0xe9dcc0));
    }
    art.block((NUT - 6.0, 0.0), (7.0, 64.0), 2.0, flat(0xe8d9b8));
}

