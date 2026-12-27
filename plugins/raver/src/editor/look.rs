//! The look: warm and dark, a colour for everything that makes or moves the sound, and small
//! drawings.

use ui_kit::{Align, Color, MouseCursor, Painter, Pos, Rect, Text, Theme, Ui};

pub static THEME: Theme = Theme {
    bg: Color::hex(0x100e0c),
    panel: Color::hex(0x1c1916),
    well: Color::hex(0x0b0a08),
    control: Color::hex(0x2e2924),
    control_hover: Color::hex(0x40392f),
    border: Color::hex(0x362f28),
    text: Color::hex(0xf6efe4),
    text_dim: Color::hex(0xb9ad9c),
    text_faint: Color::hex(0x887c6d),
    accent: Color::hex(0xffc61a),
    accent2: Color::hex(0xff5f7e),
    danger: Color::hex(0xff5468),
    radius: 5.0,
    font_small: 11.0,
    font: 12.5,
    font_large: 15.0,
};

/// Text on a lit surface.
pub const INK: Color = Color::hex(0x15110c);
pub const OSC: [Color; 3] = [Color::hex(0xffc61a), Color::hex(0xff7350), Color::hex(0x62d9a9)];
pub const SUB: Color = Color::hex(0xd8a878);
pub const UNISON: Color = Color::hex(0xf2e2c4);
pub const FILTER: Color = Color::hex(0xff9340);
pub const PATH: Color = Color::hex(0xff5f9e);
pub const LFO: Color = Color::hex(0x5cc8ff);
pub const DIST: Color = Color::hex(0xff5548);
pub const ENSEMBLE: Color = Color::hex(0x9fd4c4);
pub const CHORD: Color = Color::hex(0xffc61a);

/// Amplifier, filter, free.
pub const ENV: [Color; 3] = [UNISON, FILTER, Color::hex(0xc59bff)];

/// The colour of a source of the matrix, by index.
pub fn source_color(source: usize) -> Color {
    use raver_engine::matrix::source::*;
    match source {
        NONE => THEME.text_faint,
        AMP_ENV => ENV[0],
        FILTER_ENV => ENV[1],
        FREE_ENV => ENV[2],
        LFO1 | LFO2 => LFO,
        _ => Color::hex(0x7fe0d0),
    }
}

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

pub fn cross(p: &mut Painter, c: Pos, color: Color) {
    const R: f32 = 3.0;
    p.line(Pos::new(c.x - R, c.y - R), Pos::new(c.x + R, c.y + R), 1.4, color);
    p.line(Pos::new(c.x - R, c.y + R), Pos::new(c.x + R, c.y - R), 1.4, color);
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
