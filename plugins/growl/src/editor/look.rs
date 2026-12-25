//! The look: the theme, a colour for every family of modulation sources, small drawings and
//! text that fits.

use bass_engine::Source;
use ui_kit::{Align, Color, MouseCursor, Painter, Pos, Rect, Text, Theme, Ui};

/// Darker and hotter than the toolkit's own.
pub static THEME: Theme = Theme {
    bg: Color::hex(0x0b0c0f),
    panel: Color::hex(0x15171d),
    well: Color::hex(0x08090b),
    control: Color::hex(0x252932),
    control_hover: Color::hex(0x343a47),
    border: Color::hex(0x2b303b),
    text: Color::hex(0xeef0f5),
    text_dim: Color::hex(0xa6aebd),
    text_faint: Color::hex(0x757d8f),
    accent: Color::hex(0xff5a2b),
    accent2: Color::hex(0xb4f73c),
    danger: Color::hex(0xff5468),
    radius: 5.0,
    font_small: 11.0,
    font: 12.5,
    font_large: 15.0,
};

/// Text on a lit surface.
pub const INK: Color = Color::hex(0x101216);
/// The arc of a knob: neutral, so that the colours of what moves it stand out.
pub const VALUE: Color = Color::hex(0xcfd5e2);
/// Everything that wobbles.
pub const LIME: Color = Color::hex(0xb4f73c);

/// The colour of a source: one for each family.
pub fn source_color(source: Source) -> Color {
    use Source::*;
    Color::hex(match source {
        Env1 | Env2 | Env3 => 0xffc933,
        Lfo1 | Lfo2 | Lfo3 | Lfo4 => 0x43b5ff,
        Wobble => 0xb4f73c,
        Steps => 0xff6ec7,
        Chaos => 0xff4060,
        Macro1 | Macro2 | Macro3 | Macro4 | Macro5 | Macro6 | Macro7 | Macro8 => 0xa58bff,
        Velocity | Key | ModWheel | PitchBend | Pressure | Random | Alternate => 0x3fe0c5,
    })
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

/// A compact box showing the current choice, with an arrow. True when clicked.
pub fn select_box(ui: &mut Ui, id: u64, rect: Rect, text: &str) -> bool {
    let it = ui.interact(id, rect);
    plate(ui, rect, it.hovered || it.held);
    let style = Text::new(11.0, ui.theme.text);
    text_in(&mut ui.p, Rect::new(rect.x + 7.0, rect.y, rect.w - 21.0, rect.h), text, style);
    let color = if it.hovered { ui.theme.text } else { ui.theme.text_faint };
    chevron(&mut ui.p, Pos::new(rect.right() - 9.5, rect.y + rect.h * 0.5), color);
    if it.hovered {
        ui.set_cursor(MouseCursor::Hand);
    }
    it.clicked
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

/// Six dots: "drag me".
pub fn grip(p: &mut Painter, c: Pos, color: Color) {
    for (dx, dy) in [(-1.8, -3.6), (1.8, -3.6), (-1.8, 0.0), (1.8, 0.0), (-1.8, 3.6), (1.8, 3.6)] {
        p.circle(Pos::new(c.x + dx, c.y + dy), 0.95, color);
    }
}

/// A line through `values` (0..=1, bottom to top) spread over `rect`.
pub fn trace(rect: Rect, values: &[f32]) -> Vec<Pos> {
    let last = values.len().saturating_sub(1).max(1) as f32;
    let level = |v: f32| if v.is_finite() { v.clamp(0.0, 1.0) } else { 0.0 };
    values.iter().enumerate().map(|(i, v)| Pos::new(rect.x + rect.w * i as f32 / last, rect.bottom() - rect.h * level(*v))).collect()
}

/// Fills between `line` and the height `y`, fading from `color` at `fade.0` to nothing at
/// `fade.1`.
pub fn fill_to(p: &mut Painter, line: &[Pos], y: f32, fade: (f32, f32), color: Color) {
    let (Some(first), Some(last)) = (line.first(), line.last()) else { return };
    let mut shape = line.to_vec();
    shape.push(Pos::new(last.x, y));
    shape.push(Pos::new(first.x, y));
    p.polygon_gradient(&shape, fade, color, color.alpha(0.1));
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
    fn every_family_of_sources_has_a_colour_of_its_own() {
        let mut colors: Vec<Color> = [Source::Env1, Source::Lfo1, Source::Wobble, Source::Steps, Source::Chaos, Source::Macro1, Source::Key]
            .map(source_color)
            .to_vec();
        assert!(!colors.contains(&THEME.accent) && !colors.contains(&VALUE));
        colors.sort_by_key(|c| (c.0, c.1, c.2));
        colors.dedup();
        assert_eq!(colors.len(), 7);
        assert_eq!(source_color(Source::Lfo1), source_color(Source::Lfo4));
    }

    #[test]
    fn long_text_ends_in_an_ellipsis_and_is_cut_between_characters() {
        let mono = |s: &str| s.chars().count() as f32 * 6.0;
        assert_eq!(shorten("Yoi", 60.0, mono), "Yoi");
        assert_eq!(shorten("Ünïcödé names", 36.0, mono), "Ünïcö\u{2026}");
        assert_eq!(shorten("Yoi", 3.0, mono), "");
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
    fn a_trace_stays_inside_its_rectangle_whatever_the_values() {
        let r = Rect::new(10.0, 10.0, 100.0, 50.0);
        for p in trace(r, &[f32::NAN, -3.0, 0.5, 9.0, f32::INFINITY]) {
            assert!(p.x >= r.x && p.x <= r.right() && p.y >= r.y && p.y <= r.bottom(), "{p:?}");
        }
        assert!(trace(r, &[]).is_empty());
        assert_eq!(trace(r, &[1.0]), [Pos::new(10.0, 10.0)]);
    }
}
