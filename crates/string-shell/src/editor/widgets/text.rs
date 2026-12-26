//! Text that fits.

use ui_kit::{Painter, Rect, Text};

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

/// As many letters of `text` as fit, for places where dots would take the room of two of them.
pub fn letters<'a>(p: &Painter, text: &'a str, style: Text, width: f32) -> &'a str {
    let mut ends = text.char_indices().rev().map(|(i, _)| i);
    let mut end = text.len();
    while end > 0 && p.text_width(&text[..end], style) > width {
        end = ends.next().unwrap_or(0);
    }
    &text[..end]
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
}
