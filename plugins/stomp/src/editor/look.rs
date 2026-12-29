//! The look: dark and cool, a warm colour for everything that is driven, and small drawings.

use ui_kit::{Align, Color, MouseCursor, Painter, Pos, Rect, Text, Theme, Ui};

pub static THEME: Theme = Theme {
    bg: Color::hex(0x0d0f13),
    panel: Color::hex(0x171a21),
    well: Color::hex(0x090a0e),
    control: Color::hex(0x272c36),
    control_hover: Color::hex(0x363d4a),
    border: Color::hex(0x2c323d),
    text: Color::hex(0xf1f4f8),
    text_dim: Color::hex(0xaab3c0),
    text_faint: Color::hex(0x77818f),
    accent: Color::hex(0xff8a3c),
    accent2: Color::hex(0x4aa3ff),
    danger: Color::hex(0xff4a5e),
    radius: 5.0,
    font_small: 11.0,
    font: 12.5,
    font_large: 15.0,
};

/// Text on a lit surface.
pub const INK: Color = Color::hex(0x101216);
pub const PUNCH: Color = Color::hex(0xff5a4d);
pub const CLICK: Color = Color::hex(0xf4f0e6);
pub const STAGES: [Color; 3] = [Color::hex(0xff8a3c), Color::hex(0xffb52e), Color::hex(0xffe14d)];
pub const TAIL: Color = Color::hex(0xffb52e);
pub const SCREAM: Color = Color::hex(0xff4fa0);
pub const SUB: Color = Color::hex(0x4aa3ff);
pub const PITCH: Color = Color::hex(0x9d8cff);
pub const CHOP: Color = Color::hex(0x5fd8a8);
pub const OUT: Color = Color::hex(0xd5dbe6);
/// Low, middle and high in the picture of the kick.
pub const BANDS: [Color; 3] = [Color::hex(0x2f7fe0), Color::hex(0xff8a3c), Color::hex(0xfff0c2)];

/// `text` cut short with an ellipsis so that it measures at most `width`; empty if not even that
/// fits.
pub fn fit(p: &Painter, text: &str, style: Text, width: f32) -> String {
    if p.text_width(text, style) <= width {
        return text.to_owned();
    }
    let ends: Vec<usize> = text.char_indices().map(|(i, _)| i).collect();
    let cut = |end: usize| format!("{}\u{2026}", text[..end].trim_end());
    let fitting = ends.partition_point(|end| p.text_width(&cut(*end), style) <= width);
    fitting.checked_sub(1).map_or(String::new(), |last| cut(ends[last]))
}

/// Text cut to fit `rect`.
pub fn text_in(p: &mut Painter, rect: Rect, text: &str, style: Text) {
    let shown = fit(p, text, style, rect.w);
    p.text_in(rect, &shown, style);
}

/// The background of a small control.
pub fn plate(ui: &mut Ui, rect: Rect, lit: bool) {
    let t = ui.theme;
    ui.p.rrect(rect, t.radius - 1.0, if lit { t.control_hover } else { t.control });
}

/// A small button with text. `on` lights it in that colour. True when clicked.
pub fn button(ui: &mut Ui, id: u64, rect: Rect, text: &str, on: Option<Color>) -> bool {
    let it = ui.interact(id, rect);
    match on {
        Some(color) => ui.p.rrect(rect, ui.theme.radius - 1.0, if it.hovered { color.mix(Color::WHITE, 0.2) } else { color }),
        None => plate(ui, rect, it.hovered || it.held),
    }
    let mut style = Text::new(11.0, if on.is_some() { INK } else { ui.theme.text }).align(Align::Center);
    style.bold = on.is_some();
    text_in(&mut ui.p, rect.inset_xy(3.0, 0.0), text, style);
    if it.hovered {
        ui.set_cursor(MouseCursor::Hand);
    }
    it.clicked
}

/// A small button with a drawing, given its centre and colour. Dim and dead when not `live`.
pub fn icon_button(ui: &mut Ui, id: u64, rect: Rect, live: bool, icon: impl FnOnce(&mut Painter, Pos, Color)) -> bool {
    let it = ui.interact(id, rect);
    let lit = live && (it.hovered || it.held);
    plate(ui, rect, lit);
    let color = if !live { ui.theme.text_faint.alpha(0.45) } else if lit { ui.theme.text } else { ui.theme.text_dim };
    icon(&mut ui.p, rect.center(), color);
    if lit {
        ui.set_cursor(MouseCursor::Hand);
    }
    live && it.clicked
}

/// A small downward arrow centred on `c`.
pub fn chevron(p: &mut Painter, c: Pos, color: Color) {
    p.polyline(&[Pos::new(c.x - 3.0, c.y - 1.5), Pos::new(c.x, c.y + 1.5), Pos::new(c.x + 3.0, c.y - 1.5)], 1.4, color);
}

/// A sideways arrow: -1 left, 1 right.
pub fn arrow(p: &mut Painter, c: Pos, way: f32, color: Color) {
    p.polyline(&[Pos::new(c.x - 2.0 * way, c.y - 4.0), Pos::new(c.x + 2.0 * way, c.y), Pos::new(c.x - 2.0 * way, c.y + 4.0)], 1.6, color);
}

/// A curved arrow for undo (`back`) or redo.
pub fn undo_icon(p: &mut Painter, c: Pos, back: bool, color: Color) {
    let way = if back { -1.0 } else { 1.0 };
    let half: Vec<Pos> = (0..=12)
        .map(|i| {
            let a = std::f32::consts::PI * i as f32 / 12.0;
            Pos::new(c.x + way * 4.5 * a.cos(), c.y + 2.0 - 5.0 * a.sin())
        })
        .collect();
    p.polyline(&half, 1.5, color);
    let tip = half[0];
    p.polyline(&[Pos::new(tip.x - 3.0, tip.y - 2.5), Pos::new(tip.x, tip.y + 1.0), Pos::new(tip.x + 3.0, tip.y - 2.5)], 1.5, color);
}

/// The area between a line and the height `y`, fading away toward it.
pub fn fill_to(p: &mut Painter, line: &[Pos], y: f32, color: Color) {
    let (Some(first), Some(last)) = (line.first(), line.last()) else { return };
    let mut shape = line.to_vec();
    shape.push(Pos::new(last.x, y));
    shape.push(Pos::new(first.x, y));
    let top = line.iter().fold(y, |m, p| m.min(p.y));
    p.polygon_gradient(&shape, (top, y.max(top + 1.0)), color, color.alpha(0.05));
}

/// A line that glows a little.
pub fn glow(p: &mut Painter, line: &[Pos], width: f32, color: Color) {
    p.polyline(line, width * 3.2, color.alpha(0.14));
    p.polyline(line, width, color);
}

/// A handle to take hold of.
pub fn handle(p: &mut Painter, at: Pos, color: Color, lit: bool) {
    p.circle(at, if lit { 7.2 } else { 5.8 }, THEME.well);
    p.circle(at, if lit { 5.4 } else { 4.2 }, if lit { Color::WHITE } else { color });
}
