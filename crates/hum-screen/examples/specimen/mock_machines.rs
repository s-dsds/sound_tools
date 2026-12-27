//! The machine view of the mock: boxes with names, straight cables, an arrow and a level on each.

use crate::data::{Kind, CABLES, MACHINES};
use crate::mock::title;
use hum_screen::{Cells, Color, Rect, Screen, Theme};

const BOX: (i32, i32) = (96, 48);
const SELECTED: usize = 4;

pub fn draw(s: &mut Screen, t: &Theme, area: Cells) {
    let below = title(s, t, area, "Machines", "11 machines  13 cables", false);
    let ground = s.rect_of(below);
    s.fill_rect(ground, t.background);
    s.clipped(ground, |s| {
        let (step_x, step_y) = ((ground.w - 2 * 64) / 6, (ground.h - 2 * 56) / 6);
        let place = |i: usize| (ground.x + 64 + MACHINES[i].2 * step_x, ground.y + 48 + MACHINES[i].3 * step_y);
        for (from, to, kind, level) in CABLES {
            cable(s, t, place(from), place(to), kind, level);
        }
        for i in 0..MACHINES.len() {
            machine(s, t, place(i), i);
        }
        legend(s, t, below);
    });
}

fn machine(s: &mut Screen, t: &Theme, (x, y): (i32, i32), index: usize) {
    let (name, what, ..) = MACHINES[index];
    let selected = index == SELECTED;
    let area = Rect::new(x - BOX.0 / 2, y - BOX.1 / 2, BOX.0, BOX.1);
    s.fill_rect(area, t.panel);
    s.rect(area, if selected { t.accent } else { t.dim });
    s.print_px(area.x + 8, area.y + 5, name, if selected { t.accent } else { t.text }, Color::NONE);
    s.print_px(area.x + 8, area.y + 21, what, t.dim, Color::NONE);
    let out = CABLES.iter().filter(|cable| cable.0 == index && cable.2 == Kind::Audio).map(|cable| cable.3).fold(0.0, f32::max);
    let level = if name == "Master" { 0.82 } else { out };
    let bar = Rect::new(area.x + 8, area.bottom() - 7, area.w - 16, 3);
    s.fill_rect(bar, t.raised);
    s.fill_rect(Rect { w: (bar.w as f32 * level) as i32, ..bar }, t.audio);
}

fn color(t: &Theme, kind: Kind) -> Color {
    match kind {
        Kind::Audio => t.audio,
        Kind::Notes => t.note,
        Kind::Control => t.control,
    }
}

/// A line from middle to middle, half way an arrow head, and beside it a bar for the level.
fn cable(s: &mut Screen, t: &Theme, from: (i32, i32), to: (i32, i32), kind: Kind, level: f32) {
    let color = color(t, kind);
    s.line(from.0, from.1, to.0, to.1, color);
    let (dx, dy) = (f64::from(to.0 - from.0), f64::from(to.1 - from.1));
    let length = dx.hypot(dy);
    let (ux, uy) = (dx / length, dy / length);
    let (mx, my) = (f64::from(from.0 + to.0) / 2.0, f64::from(from.1 + to.1) / 2.0);
    let point = |along: f64, across: f64| {
        ((mx + ux * along - uy * across).round() as i32, (my + uy * along + ux * across).round() as i32)
    };
    // Clearly longer than wide: it has to show where to in any direction.
    s.polygon(&[point(10.0, 0.0), point(-8.0, 5.0), point(-8.0, -5.0)], color);
    // Beside the arrow, or below it where the cable itself runs beside.
    let level_at = if ux.abs() > 0.9 { (-12, 10) } else { (12, -2) };
    let bar = Rect::new(mx as i32 + level_at.0, my as i32 + level_at.1, 24, 5);
    s.fill_rect(bar.inset(-1), t.background);
    s.fill_rect(bar, t.raised);
    s.fill_rect(Rect { w: (bar.w as f32 * level) as i32, ..bar }, color);
}

fn legend(s: &mut Screen, t: &Theme, area: Cells) {
    let mut col = area.col + 1;
    for (name, kind) in [("audio", Kind::Audio), ("notes", Kind::Notes), ("control", Kind::Control)] {
        s.print(col, area.bottom() - 1, "■", color(t, kind), t.background);
        col = s.print(col + 2, area.bottom() - 1, name, t.dim, t.background) + 2;
    }
}
