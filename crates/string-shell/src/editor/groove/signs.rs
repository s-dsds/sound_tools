//! A small sign for each style and tool, where there is no room for a word, or beside one.

use std::f32::consts::PI;
use string_engine::Kind;
use ui_kit::{Color, Painter, Pos, Rect};

/// The sign of a style, in a square of twice `r` around `c`.
pub fn style(p: &mut Painter, kind: Kind, style: u8, c: Pos, r: f32, color: Color) {
    let key = kind.styles().get(usize::from(style)).map_or("", |s| s.key);
    let at = |x: f32, y: f32| Pos::new(c.x + x * r, c.y + y * r);
    let bar = |x: f32, y: f32, w: f32, h: f32| Rect::new(c.x + x * r, c.y + y * r, w * r, h * r);
    let line = 0.26 * r;
    match key {
        // Left ringing: long.
        "strum" => p.rrect(bar(-1.0, -0.35, 2.0, 0.7), 0.3 * r, color),
        "finger" | "thumb" => {
            p.circle(at(-0.45, 0.0), if key == "thumb" { 0.6 * r } else { 0.45 * r }, color);
            p.line(at(-0.2, 0.0), at(1.0, 0.0), line, color);
        }
        "pick" => p.polygon(&[at(-0.8, -0.7), at(0.8, -0.7), at(0.1, 0.9), at(-0.1, 0.9)], color),
        // Short: a block.
        "chop" | "stab" => p.rrect(bar(-0.6, -0.6, 1.2, 1.2), 0.25 * r, color),
        "stop" => p.rrect_stroke(bar(-0.65, -0.65, 1.3, 1.3), 0.2 * r, line, color),
        "mute" | "choke" => {
            p.rrect(bar(-0.7, 0.0, 1.4, 0.7), 0.15 * r, color);
            p.line(at(-1.0, -0.4), at(1.0, -0.4), line, color);
        }
        "dig" => p.polygon(&[at(-0.8, -0.6), at(0.8, -0.6), at(0.0, 0.85)], color),
        "slap" => {
            p.line(at(-0.9, 0.65), at(0.9, 0.65), line, color);
            p.line(at(0.0, -0.9), at(0.0, 0.25), line, color);
            p.polyline(&[at(-0.4, -0.15), at(0.0, 0.3), at(0.4, -0.15)], line, color);
        }
        "ghost" | "scratch" => cross(p, c, 0.55 * r, line, color),
        "chuck" => cross(p, c, 0.85 * r, 1.7 * line, color),
        "knock" => {
            p.circle_stroke(c, 0.8 * r, line, color);
            p.circle(c, 0.3 * r, color);
        }
        "double" => {
            cross(p, at(-0.6, 0.0), 0.35 * r, line, color);
            p.rrect(bar(0.0, -0.5, 1.0, 1.0), 0.2 * r, color);
        }
        "line" => [(-0.75, 0.45), (0.0, -0.1), (0.75, -0.6)].iter().for_each(|(x, y)| p.circle(at(*x, *y), 0.27 * r, color)),
        "pluck" | "octave" => {
            let ys: &[f32] = if key == "octave" { &[-0.65, 0.65] } else { &[-0.8, 0.0, 0.8] };
            ys.iter().for_each(|y| p.circle(at(0.0, *y), 0.27 * r, color));
        }
        "slide" => p.line(at(-0.9, 0.7), at(0.9, -0.7), 1.4 * line, color),
        "fall" => p.polyline(&[at(-0.95, -0.6), at(-0.2, -0.5), at(0.9, 0.8)], 1.2 * line, color),
        "drop" => {
            p.line(at(0.0, -0.9), at(0.0, 0.6), line, color);
            p.polyline(&[at(-0.55, 0.15), at(0.0, 0.8), at(0.55, 0.15)], line, color);
        }
        "hammer" => p.polyline(&[at(-0.95, 0.55), at(-0.05, 0.55), at(-0.05, -0.55), at(0.95, -0.55)], 1.2 * line, color),
        "bend" => {
            let curve: Vec<Pos> = (0..=8).map(|i| i as f32 / 8.0).map(|u| at(-0.9 + 1.8 * u, 0.7 - 1.4 * u * u)).collect();
            p.polyline(&curve, 1.2 * line, color);
        }
        "rake" => [-0.65, 0.0, 0.65].iter().for_each(|x| p.line(at(x - 0.25, 0.7), at(x + 0.25, -0.7), line, color)),
        "shake" | "tremolo" => {
            let high = if key == "shake" { 0.6 } else { 0.35 };
            let zigzag: Vec<Pos> = (0..=6).map(|i| at(-0.95 + i as f32 * 0.316, if i % 2 == 0 { high } else { -high })).collect();
            p.polyline(&zigzag, line, color);
        }
        "harmonic" => p.polygon(&[at(0.0, -0.9), at(0.7, 0.0), at(0.0, 0.9), at(-0.7, 0.0)], color),
        "bow" => {
            p.line(at(-1.0, 0.45), at(1.0, 0.45), line, color);
            p.polyline(&[at(-1.0, 0.45), at(-0.7, -0.2), at(0.7, -0.35), at(1.0, 0.45)], line, color);
        }
        "splash" => [0.35, 0.7].iter().for_each(|d| p.arc(at(0.0, 0.5), d * 1.3 * r, 1.12 * PI, 1.88 * PI, line, color)),
        "quack" => {
            let hump: Vec<Pos> = (0..=8).map(|i| i as f32 / 8.0).map(|u| at(-0.95 + 1.9 * u, 0.6 - 1.2 * (PI * u).sin())).collect();
            p.polyline(&hump, 1.2 * line, color);
        }
        _ => p.circle(c, 0.4 * r, color),
    }
}

fn cross(p: &mut Painter, c: Pos, r: f32, width: f32, color: Color) {
    p.line(Pos::new(c.x - r, c.y - r), Pos::new(c.x + r, c.y + r), width, color);
    p.line(Pos::new(c.x - r, c.y + r), Pos::new(c.x + r, c.y - r), width, color);
}

/// Taking notes out.
pub fn eraser(p: &mut Painter, c: Pos, r: f32, color: Color) {
    let at = |x: f32, y: f32| Pos::new(c.x + x * r, c.y + y * r);
    p.polygon(&[at(-0.95, 0.25), at(0.25, -0.85), at(0.95, -0.15), at(-0.25, 0.9)], color);
    p.line(at(-0.1, 0.95), at(1.0, 0.95), 0.2 * r, color);
}

/// Another take: a circle with an arrow.
pub fn again(p: &mut Painter, c: Pos, r: f32, color: Color) {
    // Open at the top right, where the arrow is.
    p.arc(c, r, 0.0, 1.6 * PI, 1.4, color);
    let end = Pos::new(c.x + r * (1.6 * PI).cos(), c.y + r * (1.6 * PI).sin());
    p.polygon(&[Pos::new(end.x - 0.5, end.y - 3.2), Pos::new(end.x + 4.0, end.y + 0.9), Pos::new(end.x - 1.2, end.y + 3.0)], color);
}

/// A magnifying glass.
pub fn glass(p: &mut Painter, c: Pos, color: Color) {
    p.circle_stroke(Pos::new(c.x - 1.0, c.y - 1.0), 3.8, 1.3, color);
    p.line(Pos::new(c.x + 1.9, c.y + 1.9), Pos::new(c.x + 4.6, c.y + 4.6), 1.5, color);
}
