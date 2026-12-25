//! Small controls, small drawings, and text that fits.

use ui_kit::{Align, Color, MouseCursor, Painter, Pos, Rect, Text, Ui};

/// Dark or light, whichever can be read on `color`.
pub fn ink_on(color: Color) -> Color {
    let light = 0.3 * f32::from(color.0) + 0.59 * f32::from(color.1) + 0.11 * f32::from(color.2);
    if light > 128.0 { Color::hex(0x15110c) } else { Color::hex(0xfffaf0) }
}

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

// ---- small controls ----------------------------------------------------------------------------

/// The background of a small control.
fn plate(ui: &mut Ui, rect: Rect, lit: bool) {
    let t = ui.theme;
    ui.p.rrect(rect, t.radius - 1.0, if lit { t.control_hover } else { t.control });
}

/// A compact box showing the current choice after a faint word saying what it is, with an arrow.
/// True when clicked.
pub fn select_box(ui: &mut Ui, id: u64, rect: Rect, what: &str, text: &str, live: bool) -> bool {
    let it = ui.interact(id, rect);
    plate(ui, rect, it.hovered || it.held);
    let t = ui.theme;
    let mut room = Rect::new(rect.x + 7.0, rect.y, rect.w - 21.0, rect.h);
    if !what.is_empty() {
        let style = Text::new(10.0, t.text_faint);
        let w = ui.p.text_width(what, style);
        ui.p.text_in(room.take_left(w + 5.0), what, style);
    }
    text_in(&mut ui.p, room, text, Text::new(11.0, if live { t.text } else { t.text_faint }));
    let color = if it.hovered { t.text } else { t.text_faint };
    chevron(&mut ui.p, Pos::new(rect.right() - 9.5, rect.y + rect.h * 0.5), color);
    if it.hovered {
        ui.set_cursor(MouseCursor::Hand);
    }
    it.clicked
}

/// A small button with text. `on` lights it in that colour. True when clicked.
pub fn small_button(ui: &mut Ui, id: u64, rect: Rect, text: &str, on: Option<Color>) -> bool {
    let it = ui.interact(id, rect);
    match on {
        Some(color) => ui.p.rrect(rect, ui.theme.radius - 1.0, if it.hovered { color.mix(Color::WHITE, 0.2) } else { color }),
        None => plate(ui, rect, it.hovered || it.held),
    }
    let mut style = Text::new(11.0, on.map_or(ui.theme.text, ink_on)).align(Align::Center);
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
    p.polyline(
        &[Pos::new(c.x - 2.0 * way, c.y - 4.0), Pos::new(c.x + 2.0 * way, c.y), Pos::new(c.x - 2.0 * way, c.y + 4.0)], 1.6, color,
    );
}

pub fn cross(p: &mut Painter, c: Pos, r: f32, color: Color) {
    p.line(Pos::new(c.x - r, c.y - r), Pos::new(c.x + r, c.y + r), 1.4, color);
    p.line(Pos::new(c.x - r, c.y + r), Pos::new(c.x + r, c.y - r), 1.4, color);
}

/// An arrow for a stroke of the hand, down or up.
pub fn stroke_arrow(p: &mut Painter, c: Pos, h: f32, down: bool, color: Color) {
    let way = if down { 1.0 } else { -1.0 };
    let tip = Pos::new(c.x, c.y + 0.5 * h * way);
    p.line(Pos::new(c.x, c.y - 0.5 * h * way), tip, 1.3, color);
    p.polyline(&[Pos::new(c.x - 2.4, tip.y - 2.8 * way), tip, Pos::new(c.x + 2.4, tip.y - 2.8 * way)], 1.3, color);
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

/// A power sign.
pub fn power_icon(p: &mut Painter, c: Pos, glow: Option<Color>, color: Color) {
    use std::f32::consts::PI;
    if let Some(glow) = glow {
        p.circle(c, 9.0, glow);
    }
    p.arc(c, 5.2, -0.3 * PI, 1.3 * PI, 1.8, color);
    p.line(Pos::new(c.x, c.y - 6.4), Pos::new(c.x, c.y - 1.6), 1.8, color);
}

/// Two colours in turns, `n` to a row.
pub fn checkers(p: &mut Painter, area: Rect, rows: usize, dark: Color, light: Color) {
    let side = area.h / rows as f32;
    p.rect(area, light);
    let columns = (area.w / side).ceil() as usize;
    for row in 0..rows {
        for column in (row % 2..columns).step_by(2) {
            let x = area.x + column as f32 * side;
            p.rect(Rect::new(x, area.y + row as f32 * side, side.min(area.right() - x), side), dark);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_text_ends_in_an_ellipsis_and_is_cut_between_characters() {
        let mono = |s: &str| s.chars().count() as f32 * 6.0;
        assert_eq!(shorten("Dub", 60.0, mono), "Dub");
        assert_eq!(shorten("Ünïcödé names", 36.0, mono), "Ünïcö\u{2026}");
        assert_eq!(shorten("Dub", 3.0, mono), "");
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

    #[test]
    fn ink_is_dark_on_light_and_light_on_dark() {
        assert!(ink_on(Color::WHITE).0 < 60 && ink_on(Color::BLACK).0 > 200);
    }
}
