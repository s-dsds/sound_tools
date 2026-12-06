//! Controls shared by the panels: one control for a parameter [`Spec`] (a knob, a list of
//! choices or a switch), a compact selector, text that fits, and the little drawings.

use pads_engine::{Shape, Spec};
use ui_kit::{Align, Color, KnobStyle, MouseCursor, Painter, Pos, Rect, Slide, Text, Ui};

/// What the user did to a control this frame. The value is in plain units, sanitised.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Change {
    pub value: Option<f32>,
    /// A drag began: the edits until `ended` make one undo step.
    pub began: bool,
    pub ended: bool,
}

/// How a control is drawn.
#[derive(Clone, Copy)]
pub struct Look<'a> {
    pub label: &'a str,
    /// Shown instead of the spec's own text for the value.
    pub value_text: Option<&'a str>,
    pub color: Color,
}

/// Height of a control cell: label, dial, value.
pub const CELL_H: f32 = 62.0;
const LABEL_H: f32 = 14.0;

/// Keeps where a dragged knob would be without rounding, so knobs over whole numbers follow
/// small drags too.
#[derive(Default)]
pub struct Knobs {
    drag: Option<(u64, f64)>,
}

impl Knobs {
    /// A knob at control position `value` (0..=1) that moves in `steps` steps (0: smoothly).
    /// Positions in the result are not rounded to the steps.
    pub fn knob(&mut self, ui: &mut Ui, id: u64, rect: Rect, value: f64, default: f64, steps: u32, style: KnobStyle) -> Slide {
        let dragging = self.drag.filter(|(d, _)| *d == id).map(|(_, v)| v);
        let mut slide = ui.knob(id, rect, dragging.unwrap_or(value), default, style);
        if slide.began && slide.ended {
            // The wheel: one notch is at least one step.
            if let (Some(v), true) = (slide.value, steps > 0) {
                let step = 1.0 / f64::from(steps);
                let notch = if v > value { step } else { -step };
                slide.value = Some((value + notch).clamp(0.0, 1.0));
            }
        } else if slide.began {
            self.drag = Some((id, slide.value.unwrap_or(value)));
        } else if let (Some(v), Some(_)) = (slide.value, dragging) {
            self.drag = Some((id, v));
        }
        if slide.ended && dragging.is_some() {
            self.drag = None;
        }
        slide
    }

    /// The control for a parameter: a knob, a compact list for choices, a switch for toggles,
    /// with its label above and its value below, in a cell [`CELL_H`] high.
    pub fn spec(&mut self, ui: &mut Ui, id: u64, cell: Rect, spec: &Spec, value: f32, look: Look) -> Change {
        let t = ui.theme;
        let label = fit(&ui.p, look.label, Text::new(t.font_small, t.text_dim), cell.w - 2.0);
        match spec.shape {
            Shape::Choice(labels) => {
                let (label_rect, middle) = label_and_middle(cell);
                ui.p.text_in(label_rect, &label, Text::new(t.font_small, t.text_dim).align(Align::Center));
                let current = spec.sanitize(value) as usize;
                let text = look.value_text.unwrap_or(labels.get(current).copied().unwrap_or(""));
                let rect = middle.centered((cell.w - 4.0).min(96.0), 22.0);
                if select_box(ui, id, rect, text, look.color, false) {
                    ui.open_menu(id, rect, labels.iter().map(|s| (*s).to_owned()).collect(), Some(current));
                }
                let value = ui.menu_result(id).map(|i| spec.sanitize(i as f32)).filter(|v| *v != value);
                Change { value, began: false, ended: false }
            }
            Shape::Toggle => {
                let (label_rect, middle) = label_and_middle(cell);
                ui.p.text_in(label_rect, &label, Text::new(t.font_small, t.text_dim).align(Align::Center));
                let on = value >= 0.5;
                let it = ui.interact(id, cell);
                let track = middle.centered(32.0, 18.0);
                let fill = if on { look.color } else if it.hovered { t.control_hover } else { t.control };
                ui.p.rrect(track, 9.0, fill);
                let knob_x = if on { track.right() - 9.0 } else { track.x + 9.0 };
                ui.p.circle(Pos::new(knob_x, track.y + 9.0), 6.5, if on { crate::editor::colors::INK } else { t.text_dim });
                let value_rect = Rect::new(cell.x, cell.bottom() - LABEL_H, cell.w, LABEL_H);
                let text = look.value_text.unwrap_or(if on { "On" } else { "Off" });
                ui.p.text_in(value_rect, text, Text::new(t.font_small, if it.hovered { t.text } else { t.text_dim }).align(Align::Center));
                if it.hovered {
                    ui.set_cursor(MouseCursor::Hand);
                }
                Change { value: it.clicked.then_some(if on { 0.0 } else { 1.0 }), began: false, ended: false }
            }
            Shape::Linear { .. } | Shape::Log { .. } | Shape::Percent | Shape::LogPercent | Shape::Steps | Shape::Key { .. } => {
                let text = match look.value_text {
                    Some(text) => text.to_owned(),
                    None => spec.text(value),
                };
                let bipolar = spec.min < 0.0 && spec.max > 0.0;
                let style = KnobStyle { label: &label, value_text: &text, bipolar, color: look.color };
                let steps = if spec.is_stepped() { (spec.max - spec.min) as u32 } else { 0 };
                let normalized = f64::from(spec.to_normalized(value));
                let default = f64::from(spec.to_normalized(spec.default));
                let slide = self.knob(ui, id, cell, normalized, default, steps, style);
                let value = slide.value.map(|v| spec.from_normalized(v as f32)).filter(|new| *new != value);
                Change { value, began: slide.began, ended: slide.ended }
            }
        }
    }
}

/// The label strip at the top of a control cell and the room for the control under it (above
/// the value strip).
fn label_and_middle(cell: Rect) -> (Rect, Rect) {
    let label = Rect::new(cell.x, cell.y, cell.w, LABEL_H);
    let middle = Rect::new(cell.x, cell.y + LABEL_H, cell.w, cell.h - 2.0 * LABEL_H);
    (label, middle)
}

/// A compact box showing `text`, with a small arrow unless `bare`. Returns true when clicked;
/// the caller opens what it offers.
pub fn select_box(ui: &mut Ui, id: u64, rect: Rect, text: &str, accent: Color, bare: bool) -> bool {
    let it = ui.interact(id, rect);
    let t = ui.theme;
    let fill = if it.hovered || it.held { t.control_hover } else { t.control };
    ui.p.rrect(rect, t.radius - 1.0, fill);
    let style = Text::new(t.font_small, t.text);
    if bare {
        let shown = fit(&ui.p, text, style, rect.w - 6.0);
        ui.p.text_in(rect, &shown, style.align(Align::Center));
    } else {
        let room = Rect::new(rect.x + 8.0, rect.y, rect.w - 24.0, rect.h);
        let shown = fit(&ui.p, text, style, room.w);
        ui.p.text_in(room, &shown, style);
        chevron(&mut ui.p, Pos::new(rect.right() - 11.0, rect.y + rect.h * 0.5), if it.hovered { t.text } else { accent.mix(t.text_dim, 0.5) });
    }
    if it.hovered {
        ui.set_cursor(MouseCursor::Hand);
    }
    it.clicked
}

/// A small downward arrow centred on `c`.
pub fn chevron(p: &mut Painter, c: Pos, color: Color) {
    p.polyline(&[Pos::new(c.x - 3.5, c.y - 1.5), Pos::new(c.x, c.y + 2.0), Pos::new(c.x + 3.5, c.y - 1.5)], 1.5, color);
}

/// A section caption with a faint rule running to the right of it.
pub fn caption(ui: &mut Ui, rect: Rect, text: &str) {
    let t = ui.theme;
    let style = Text::new(t.font_small - 1.0, t.text_faint).bold();
    let w = ui.p.text_width(text, style);
    ui.p.text_in(rect, text, style);
    let y = rect.y + rect.h * 0.5;
    if rect.w > w + 12.0 {
        ui.p.hline(rect.x + w + 8.0, rect.right(), y, t.border.alpha(0.7));
    }
}

/// What a layer plays, as a tiny picture centred on `c`: a drum head for a synthesized drum, a
/// few bars of waveform for a sample.
pub fn kind_glyph(p: &mut Painter, c: Pos, size: f32, synth: bool, color: Color) {
    if synth {
        p.circle_stroke(c, size * 0.42, 1.4, color);
        p.circle(c, size * 0.16, color);
    } else {
        let w = (size / 6.0).max(1.4);
        for (k, h) in [0.45f32, 1.0, 0.7, 0.35].iter().enumerate() {
            let x = c.x - size * 0.42 + k as f32 * size * 0.28;
            let bar = h * size * 0.9;
            p.rrect(Rect::new(x - w * 0.5, c.y - bar * 0.5, w, bar), w * 0.5, color);
        }
    }
}

/// A spinning arc centred on `c`, for things being loaded.
pub fn spinner(p: &mut Painter, c: Pos, radius: f32, time: f64, color: Color) {
    let a0 = (time * 6.0 % std::f64::consts::TAU) as f32;
    p.arc(c, radius, a0, a0 + 4.2, 1.5, color);
}

/// A curved arrow for undo (`back`) or redo.
pub fn undo_icon(p: &mut Painter, c: Pos, back: bool, color: Color) {
    use std::f32::consts::PI;
    let (r, s) = (5.5, if back { 1.0 } else { -1.0 });
    let centre = Pos::new(c.x + 0.5 * s, c.y + 1.5);
    let (a0, a1) = if back { (PI, 2.3 * PI) } else { (0.7 * PI, 2.0 * PI) };
    p.arc(centre, r, a0, a1, 1.6, color);
    let tip = Pos::new(centre.x - r * s, centre.y + 0.5);
    p.polyline(&[Pos::new(tip.x - 3.0 * s, tip.y - 3.5), tip, Pos::new(tip.x + 3.5 * s, tip.y - 2.5)], 1.6, color);
}

/// `text` cut short with an ellipsis so that it measures at most `width`.
pub fn fit(p: &Painter, text: &str, style: Text, width: f32) -> String {
    ellipsize_with(text, width, |s| p.text_width(s, style))
}

/// `text` cut short with an ellipsis so that `measure` gives at most `width`; empty if not even
/// the ellipsis fits.
pub fn ellipsize_with(text: &str, width: f32, measure: impl Fn(&str) -> f32) -> String {
    if measure(text) <= width {
        return text.to_owned();
    }
    let ends: Vec<usize> = text.char_indices().map(|(i, _)| i).collect();
    let cut = |k: usize| format!("{}\u{2026}", text[..ends[k]].trim_end());
    // The longest prefix that fits with its ellipsis: prefixes only grow wider.
    let (mut lo, mut hi) = (0, ends.len());
    while lo + 1 < hi {
        let mid = (lo + hi) / 2;
        if measure(&cut(mid)) <= width {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    let best = cut(lo);
    if measure(&best) <= width {
        best
    } else {
        String::new()
    }
}

/// `text` in at most `max` lines no wider than `width` (as `measure` says): broken at spaces,
/// a word too long for a line broken where it must, and the last line cut short with an ellipsis
/// if the text does not fit.
pub fn wrap_with(text: &str, width: f32, max: usize, measure: impl Fn(&str) -> f32) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    let mut current = String::new();
    for word in text.split_whitespace() {
        let candidate = if current.is_empty() { word.to_owned() } else { format!("{current} {word}") };
        if measure(&candidate) <= width {
            current = candidate;
            continue;
        }
        if !current.is_empty() {
            lines.push(std::mem::take(&mut current));
        }
        let mut rest = word;
        while measure(rest) > width {
            let mut split = rest.char_indices().skip(1).map(|(i, _)| i).take_while(|&i| measure(&rest[..i]) <= width).last();
            if split.is_none() {
                split = rest.char_indices().nth(1).map(|(i, _)| i);
            }
            let Some(at) = split else { break };
            lines.push(rest[..at].to_owned());
            rest = &rest[at..];
        }
        current = rest.to_owned();
    }
    if !current.is_empty() {
        lines.push(current);
    }
    if lines.len() > max && max > 0 {
        let tail = lines.split_off(max - 1).join(" ");
        lines.push(tail);
    }
    if let Some(last) = lines.last_mut() {
        if measure(last) > width {
            *last = ellipsize_with(last, width, &measure);
        }
    }
    lines.truncate(max);
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every character 6 px wide.
    fn mono(s: &str) -> f32 {
        s.chars().count() as f32 * 6.0
    }

    #[test]
    fn text_that_fits_is_left_alone_and_longer_text_ends_in_an_ellipsis() {
        assert_eq!(ellipsize_with("Kick", 60.0, mono), "Kick");
        assert_eq!(ellipsize_with("Long sub kick", 60.0, mono), "Long sub\u{2026}");
        assert!(mono(&ellipsize_with("Long sub kick", 60.0, mono)) <= 60.0);
        assert_eq!(ellipsize_with("Snare drum", 30.0, mono), "Snar\u{2026}");
        assert_eq!(ellipsize_with("Snare", 6.0, mono), "\u{2026}");
        assert_eq!(ellipsize_with("Snare", 3.0, mono), "");
        assert_eq!(ellipsize_with("Ünïcödé names", 36.0, mono), "Ünïcö\u{2026}", "cut between characters");
    }

    #[test]
    fn names_wrap_at_spaces_and_long_words_break_and_the_rest_is_cut() {
        assert_eq!(wrap_with("Open hat", 60.0, 2, mono), ["Open hat"]);
        assert_eq!(wrap_with("Floor tom two", 60.0, 2, mono), ["Floor tom", "two"]);
        assert_eq!(wrap_with("drums_in_loop_120", 60.0, 2, mono), ["drums_in_l", "oop_120"]);
        let lines = wrap_with("a very long name that never ends", 60.0, 2, mono);
        assert_eq!(lines.len(), 2);
        assert!(lines[1].ends_with('\u{2026}') && lines.iter().all(|l| mono(l) <= 60.0), "{lines:?}");
        assert!(wrap_with("   ", 60.0, 2, mono).is_empty());
    }
}
