//! Shapes the drawings of all pages are made of.

use ui_kit::{Align, Color, Painter, Pos, Rect, Shade, Text, Ui};

/// Radius of a dot that can be dragged, and how far around its centre it is taken hold of.
pub const HANDLE: f32 = 7.0;
pub const GRIP: f32 = 14.0;

/// The room in a [`card`].
pub fn card_room(rect: Rect) -> Rect {
    let mut inner = rect.inset_xy(14.0, 10.0);
    inner.take_top(26.0);
    inner
}

/// A panel with a title, and something dim to the right of it. What is returned is the room inside.
pub fn card(ui: &mut Ui, rect: Rect, title: &str, aside: &str) -> Rect {
    let t = ui.theme;
    ui.p.rrect(rect, 10.0, t.panel);
    let mut head = rect.inset_xy(14.0, 10.0).take_top(16.0);
    if !aside.is_empty() {
        let style = Text::new(11.0, t.text_dim).align(Align::Right);
        let w = (ui.p.text_width(aside, style) + 2.0).min(head.w * 0.6);
        super::text_in(&mut ui.p, head.take_right(w), aside, style);
        head.take_right(8.0);
    }
    super::text_in(&mut ui.p, head, title, Text::new(12.0, t.text).bold());
    card_room(rect)
}

/// The dot that can be dragged; `hot` under the pointer or in the hand.
pub fn handle(ui: &mut Ui, at: Pos, radius: f32, hot: bool) {
    let t = ui.theme;
    if hot {
        ui.p.circle(at, radius + 5.0, t.accent.alpha(0.25));
    }
    ui.p.circle(at, radius, t.bg);
    ui.p.circle_stroke(at, radius, 2.5, t.accent);
}

/// Light around a point.
pub fn glow(p: &mut Painter, at: Pos, radius: f32, color: Color) {
    p.circle_shaded(at, radius, Shade::Around(at, (0.0, radius), color.alpha(0.55), color.alpha(0.0)));
}

/// A curve over `floor`: a line with light around it, and under it a fill that fades towards the
/// floor. The points go from left to right.
pub fn curve(p: &mut Painter, points: &[Pos], floor: f32, color: Color) {
    let (Some(first), Some(last)) = (points.first(), points.last()) else { return };
    let top = points.iter().map(|at| at.y).fold(floor, f32::min);
    let mut area = Vec::with_capacity(points.len() + 2);
    area.extend_from_slice(points);
    area.extend([Pos::new(last.x, floor), Pos::new(first.x, floor)]);
    p.polygon_gradient(&area, (top, floor), color.alpha(0.42), color.alpha(0.03));
    p.polyline(points, 7.0, color.alpha(0.12));
    p.polyline(points, 2.2, color);
}

/// Thin lines that divide a well into `columns` and `rows`.
pub fn grid(p: &mut Painter, rect: Rect, columns: usize, rows: usize, color: Color) {
    for i in 1..columns {
        p.vline(rect.x + rect.w * i as f32 / columns as f32, rect.y, rect.bottom(), color);
    }
    for i in 1..rows {
        p.hline(rect.x, rect.right(), rect.y + rect.h * i as f32 / rows as f32, color);
    }
}

/// The bar of a slider, filled between two positions 0..=1.
pub fn bar(ui: &mut Ui, rect: Rect, from: f32, to: f32, color: Color) {
    let t = ui.theme;
    ui.p.rrect(rect, 0.5 * rect.h, t.control);
    let (a, b) = (rect.x + from.min(to).clamp(0.0, 1.0) * rect.w, rect.x + from.max(to).clamp(0.0, 1.0) * rect.w);
    if b - a >= 0.5 {
        ui.p.rrect(Rect::new(a, rect.y, b - a, rect.h), 0.5 * rect.h, color);
    }
}

/// Black or white, whichever reads better on `ground`.
pub fn ink_on(ground: Color) -> Color {
    let light = 0.3 * f32::from(ground.0) + 0.59 * f32::from(ground.1) + 0.11 * f32::from(ground.2);
    if light > 120.0 { Color::hex(0x100c0a) } else { Color::hex(0xf6f1e8) }
}
