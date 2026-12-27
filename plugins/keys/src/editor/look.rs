//! The look: the theme, a colour for each instrument, small drawings and text that fits.

use ui_kit::{Align, Color, MouseCursor, Painter, Pos, Rect, Text, Theme, Ui};

/// Dark walnut and warm brass.
pub static THEME: Theme = Theme {
    bg: Color::hex(0x100e0d),
    panel: Color::hex(0x1b1816),
    well: Color::hex(0x0b0a09),
    control: Color::hex(0x2e2926),
    control_hover: Color::hex(0x403935),
    border: Color::hex(0x3a332e),
    text: Color::hex(0xf5f0ea),
    text_dim: Color::hex(0xbdb2a6),
    text_faint: Color::hex(0x8a7f74),
    accent: Color::hex(0xf2a541),
    accent2: Color::hex(0x7fd6c2),
    danger: Color::hex(0xff5468),
    radius: 5.0,
    font_small: 11.0,
    font: 12.5,
    font_large: 15.0,
};

/// Text on a lit surface.
pub const INK: Color = Color::hex(0x101216);
/// Steel: tines, reeds and strings.
pub const STEEL: Color = Color::hex(0xd8dce4);
/// Copper wire of the pickups.
pub const COPPER: Color = Color::hex(0xd9824a);
/// Neoprene, rubber and felt.
pub const RUBBER: Color = Color::hex(0x4a4f5c);
/// What the pickup makes of it.
pub const VOLT: Color = Color::hex(0x7fd6c2);

// ---- text --------------------------------------------------------------------------------------

/// `text` cut short with an ellipsis so that it measures at most `width`.
pub fn fit(p: &Painter, text: &str, style: Text, width: f32) -> String {
    shorten(text, width, |s| p.text_width(s, style))
}

/// `text` cut short with an ellipsis so that `measure` gives at most `width`; empty if not even
/// the ellipsis fits.
pub fn shorten(text: &str, width: f32, measure: impl Fn(&str) -> f32) -> String {
    if measure(text) <= width {
        return text.to_owned();
    }
    let ends: Vec<usize> = text.char_indices().map(|(i, _)| i).collect();
    let cut = |end: usize| format!("{}\u{2026}", text[..end].trim_end());
    // How many of the places to cut at are near enough.
    let fitting = ends.partition_point(|end| measure(&cut(*end)) <= width);
    fitting.checked_sub(1).map_or(String::new(), |last| cut(ends[last]))
}

/// Text cut to fit `rect`.
pub fn text_in(p: &mut Painter, rect: Rect, text: &str, style: Text) {
    let shown = fit(p, text, style, rect.w);
    p.text_in(rect, &shown, style);
}

/// A small heading.
pub fn heading(ui: &mut Ui, rect: Rect, text: &str) {
    let style = Text::new(10.0, ui.theme.text_faint).bold();
    ui.p.text_in(rect, text, style);
}

// ---- small controls ----------------------------------------------------------------------------

/// The background of a small control.
fn plate(ui: &mut Ui, rect: Rect, lit: bool) {
    let t = ui.theme;
    ui.p.rrect(rect, t.radius - 1.0, if lit { t.control_hover } else { t.control });
}

/// A small button with text. `on` lights it in `color`. True when clicked.
pub fn small_button(ui: &mut Ui, id: u64, rect: Rect, text: &str, on: Option<Color>) -> bool {
    let it = ui.interact(id, rect);
    match on {
        Some(color) => ui.p.rrect(rect, ui.theme.radius - 1.0, if it.hovered { color.mix(Color::WHITE, 0.2) } else { color }),
        None => plate(ui, rect, it.hovered || it.held),
    }
    let mut style = Text::new(11.0, if on.is_some() { INK } else { ui.theme.text }).align(Align::Center);
    style.bold = on.is_some();
    ui.p.text_in(rect, text, style);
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
    let color = if !live { ui.theme.text_faint.alpha(0.5) } else if lit { ui.theme.text } else { ui.theme.text_dim };
    icon(&mut ui.p, rect.center(), color);
    if lit {
        ui.set_cursor(MouseCursor::Hand);
    }
    live && it.clicked
}

// ---- drawings ----------------------------------------------------------------------------------

/// A small downward arrow centred on `c`.
pub fn chevron(p: &mut Painter, c: Pos, color: Color) {
    p.polyline(&[Pos::new(c.x - 3.0, c.y - 1.5), Pos::new(c.x, c.y + 1.5), Pos::new(c.x + 3.0, c.y - 1.5)], 1.4, color);
}

/// A sideways arrow: -1 left, 1 right.
pub fn arrow(p: &mut Painter, c: Pos, way: f32, color: Color) {
    p.polyline(&[Pos::new(c.x - 2.0 * way, c.y - 4.0), Pos::new(c.x + 2.0 * way, c.y), Pos::new(c.x - 2.0 * way, c.y + 4.0)], 1.6, color);
}

pub fn cross(p: &mut Painter, c: Pos, color: Color) {
    const R: f32 = 3.2;
    p.line(Pos::new(c.x - R, c.y - R), Pos::new(c.x + R, c.y + R), 1.4, color);
    p.line(Pos::new(c.x - R, c.y + R), Pos::new(c.x + R, c.y - R), 1.4, color);
}

/// A curved arrow for undo (`back`) or redo.
pub fn undo_icon(p: &mut Painter, c: Pos, back: bool, color: Color) {
    use std::f32::consts::PI;
    let (r, s) = (5.0, if back { 1.0 } else { -1.0 });
    let centre = Pos::new(c.x + 0.5 * s, c.y + 1.5);
    let (a0, a1) = if back { (PI, 2.3 * PI) } else { (0.7 * PI, 2.0 * PI) };
    p.arc(centre, r, a0, a1, 1.5, color);
    let tip = Pos::new(centre.x - r * s, centre.y + 0.5);
    p.polyline(&[Pos::new(tip.x - 2.8 * s, tip.y - 3.2), tip, Pos::new(tip.x + 3.2 * s, tip.y - 2.3)], 1.5, color);
}

/// A hammer from below, its tip at `top`: a stick with a cube that is the harder the darker it is.
pub fn hammer(p: &mut Painter, top: Pos, hard: f32, bottom: f32, lit: bool) {
    let wood = Color::hex(0xb98a55).mix(Color::WHITE, if lit { 0.2 } else { 0.0 });
    p.rrect_gradient(Rect::new(top.x - 7.0, top.y + 22.0, 14.0, (bottom - top.y - 14.0).max(8.0)), 2.0, wood, wood.mix(INK, 0.4));
    p.rrect_gradient(Rect::new(top.x - 17.0, top.y + 14.0, 34.0, 14.0), 3.0, wood.mix(Color::WHITE, 0.12), wood.mix(INK, 0.2));
    p.polygon(&tip(Pos::new(top.x, top.y + 15.0), Pos::new(top.x, top.y), hard), tip_color(hard, lit));
}

/// The same from above, pressing down with its tip at `end`.
pub fn plunger(p: &mut Painter, end: Pos, hard: f32, top: f32, lit: bool) {
    let shaft = STEEL.mix(INK, if lit { 0.3 } else { 0.5 });
    p.rrect_gradient(Rect::new(end.x - 8.0, top - 4.0, 16.0, (end.y - 14.0 - top + 4.0).max(6.0)), 2.0, shaft, shaft.mix(INK, 0.4));
    p.polygon(&tip(Pos::new(end.x, end.y - 16.0), end, hard), tip_color(hard, lit));
}

fn tip_color(hard: f32, lit: bool) -> Color {
    Color::hex(0xd9c7a4).mix(Color::hex(0x4b3a33), hard.clamp(0.0, 1.0)).mix(Color::WHITE, if lit { 0.2 } else { 0.0 })
}

/// A tip from its foot to its end: round and wide when it is soft, narrow and square when it is hard.
fn tip(foot: Pos, end: Pos, hard: f32) -> Vec<Pos> {
    let (wide, flat) = (15.0 - 5.0 * hard, 0.25 + 0.6 * hard);
    let mut points = vec![Pos::new(foot.x - wide, foot.y)];
    for k in 0..=12 {
        let u = k as f32 / 6.0 - 1.0;
        // A curve that is a semicircle for a soft tip and nearly a box for a hard one.
        let up = (1.0 - u.abs().powf(2.0 / (1.0 - flat))).max(0.0).sqrt();
        points.push(Pos::new(foot.x + wide * u, foot.y + (end.y - foot.y) * up));
    }
    points.push(Pos::new(foot.x + wide, foot.y));
    points
}

/// A line that glows.
pub fn glow_line(p: &mut Painter, line: &[Pos], width: f32, color: Color) {
    p.polyline(line, width + 4.0, color.alpha(0.16));
    p.polyline(line, width, color);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_text_ends_in_an_ellipsis_and_is_cut_between_characters() {
        let mono = |s: &str| s.chars().count() as f32 * 6.0;
        assert_eq!(shorten("Reg", 60.0, mono), "Reg");
        assert_eq!(shorten("Ünïcödé names", 36.0, mono), "Ünïcö\u{2026}");
        assert_eq!(shorten("Reg", 3.0, mono), "");
    }

    #[test]
    fn very_long_text_is_cut_without_measuring_every_length() {
        let count = std::cell::Cell::new(0);
        let mono = |s: &str| {
            count.set(count.get() + 1);
            s.chars().count() as f32
        };
        assert_eq!(shorten(&"a".repeat(100_000), 11.0, mono), format!("{}\u{2026}", "a".repeat(10)));
        assert!(count.get() < 25, "{}", count.get());
    }
}
