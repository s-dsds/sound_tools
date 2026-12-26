//! The keyboard in three zones: an octave of styles, the instrument, the right hand. Every key that is
//! no note of the instrument has its job written on it.

use super::{widgets, Editor};
use crate::names;
use dsp_kit::spec::note_name;
use string_engine::kind::{RIGHT_KEY, STYLES};
use string_engine::telemetry::StringView;
use string_engine::Kind;
use ui_kit::{Align, MouseCursor, Pos, Rect, Text, Ui};

/// B6, the last of the right hand keys.
const LAST: u8 = 95;
/// The line of the zones over the keys.
const LINE: f32 = 12.0;

fn is_black(key: u8) -> bool {
    matches!(key % 12, 1 | 3 | 6 | 8 | 10)
}

/// The keys in `area`, from a C to a B.
pub(super) struct Keys {
    area: Rect,
    first: u8,
}

impl Keys {
    pub fn new(area: Rect, kind: Kind) -> Self {
        Self { area, first: kind.style_key() }
    }

    /// White keys below `key`.
    fn whites_before(&self, key: u8) -> usize {
        (self.first..key).filter(|k| !is_black(*k)).count()
    }

    pub fn key(&self, key: u8) -> Rect {
        let area = self.area;
        let w = area.w / self.whites_before(LAST + 1) as f32;
        let x = area.x + self.whites_before(key) as f32 * w;
        if is_black(key) {
            Rect::new(x - 0.31 * w, area.y, 0.62 * w, area.h * 0.61)
        } else {
            Rect::new(x, area.y, w, area.h)
        }
    }

    /// The key at `at`: black ones lie on top.
    pub fn at(&self, at: Pos) -> Option<u8> {
        let hit = |black: bool| (self.first..=LAST).find(|k| is_black(*k) == black && self.key(*k).contains(at));
        hit(true).or_else(|| hit(false))
    }
}

/// Where the keys themselves are, in the room for them and their zones.
pub(super) fn keys_in(area: Rect) -> Rect {
    let mut keys = area;
    keys.take_top(LINE);
    keys
}

impl Editor {
    pub(super) fn keyboard(&mut self, ui: &mut Ui, area: Rect) {
        let (t, ctx) = (ui.theme, &mut self.ctx);
        let (kind, set) = (ctx.kind, ctx.core.right_keys());
        let keys = keys_in(area);
        let board = Keys::new(keys, kind);
        let it = ui.interact(Ui::id("keyboard"), keys);
        let under = board.at(ui.input.mouse);
        if let (true, Some(key)) = (it.held, under) {
            // Harder toward the front of the key.
            let depth = (ui.input.mouse.y - keys.y) / board.key(key).h;
            ctx.core.press_pointer(key, 0.35 + 0.65 * depth.clamp(0.0, 1.0));
        }
        zones(ui, Rect { h: LINE, ..area }, &board, kind, set);
        let (low, high) = kind.range();
        let fingered = fingered(ctx);
        for black in [false, true] {
            for key in (kind.style_key()..=LAST).filter(|k| is_black(*k) == black) {
                let rect = board.key(key);
                let rect = if black { rect } else { Rect::new(rect.x + 0.5, rect.y, rect.w - 1.0, rect.h) };
                let job = names::right_key_at(set, key).and_then(|n| names::right_key(kind, set, n));
                let style = names::style_key(kind, key);
                let zone = if style.is_some() { Some(t.accent2) } else { job.map(|_| t.danger) };
                let plain = if black { t.bg } else { t.text.mix(t.panel, 0.1) };
                let rest = match zone {
                    Some(color) => if black { plain.mix(color, 0.3) } else { color.mix(t.panel, 0.25) },
                    None if (low..=high).contains(&key) => plain,
                    // Nothing to play here.
                    None => plain.mix(t.panel, 0.62),
                };
                let chosen = ctx.playing && style == Some(usize::from(ctx.tel.style));
                let down = ctx.core.pointer_key() == Some(key) || chosen || fingered & 1 << key != 0;
                let hovered = it.hovered && under == Some(key) && !it.held;
                let color = if down { t.accent } else if hovered { rest.mix(t.accent, 0.35) } else { rest };
                if black {
                    // An edge, or it would sink into a dark key beside it.
                    ui.p.rrect(Rect::new(rect.x - 1.0, rect.y, rect.w + 2.0, rect.h + 1.0), 2.5, t.panel);
                }
                ui.p.rrect(rect, 2.5, color);
                let ink = widgets::ink_on(color);
                let foot = Pos::new(rect.center().x, rect.bottom() - if black { 6.0 } else { 7.5 });
                let word = Text::new(if black { 7.5 } else { 8.5 }, ink).bold().align(Align::Center);
                let name = style.and_then(|n| kind.styles().get(n)).map(|style| style.name).or(job.map(|job| job.short));
                if let Some(name) = name {
                    let shown = widgets::letters(&ui.p, name, word, rect.w - 3.0);
                    ui.p.text(foot, shown, word);
                } else if key % 12 == 0 {
                    ui.p.text(foot, &note_name(key), Text { bold: false, ..word });
                }
            }
        }
        if let (true, Some(key)) = (it.hovered, under) {
            ui.set_cursor(MouseCursor::Hand);
            ctx.hover(ui, keys, &key_words(kind, set, key));
        }
    }
}

/// The keys of the notes under the fingers of the left hand, a bit each: what sounds, so with a bend.
fn fingered(ctx: &super::Ctx) -> u128 {
    let strings = ctx.tel.strings.iter().zip(ctx.kind.tuning()).filter(|(s, _)| ctx.playing && s.held && s.fret.is_finite());
    let key = |s: &StringView, open: &u8| {
        let bend = if s.bend.is_finite() { s.bend } else { 0.0 };
        (f32::from(*open) + s.fret + bend).round().clamp(0.0, f32::from(LAST)) as u8
    };
    strings.fold(0, |all, (s, open)| all | 1 << key(s, open))
}

/// What pressing `key` does.
fn key_words(kind: Kind, set: names::RightKeys, key: u8) -> String {
    let name = note_name(key);
    if let Some(style) = names::style_key(kind, key).and_then(|n| kind.styles().get(n)) {
        return format!("{name}: {}  \u{b7}  {}", style.name, style.hint);
    }
    if let Some(job) = names::right_key_at(set, key).and_then(|n| names::right_key(kind, set, n)) {
        return format!("{name}: {}  \u{b7}  {} It uses what your left hand holds.", job.name, job.hint);
    }
    let (low, high) = kind.range();
    if (low..=high).contains(&key) {
        format!("{name}  \u{b7}  Harder toward the front of the key; slide along for legato.")
    } else {
        format!("{name}  \u{b7}  Out of the instrument's reach.")
    }
}

/// The names of the three zones, over their keys.
fn zones(ui: &mut Ui, line: Rect, board: &Keys, kind: Kind, set: names::RightKeys) {
    let t = ui.theme;
    let (first, (low, high)) = (kind.style_key(), kind.range());
    let strokes = match set {
        names::RightKeys::Off => "",
        names::RightKeys::Strokes => "Right hand",
        names::RightKeys::Patterns => "Patterns",
    };
    for (from, to, text, color) in [
        (first, first + STYLES as u8 - 1, "Styles", t.accent2), (low, high, "Play", t.text_dim),
        (RIGHT_KEY, LAST, strokes, t.danger),
    ] {
        if text.is_empty() {
            continue;
        }
        let (a, b) = (board.key(from).x + 2.0, board.key(to).right() - 2.0);
        let style = Text::new(9.5, color).align(Align::Center);
        let w = ui.p.text_width(text, style) + 12.0;
        let c = Pos::new((0.5 * (a + b)).round(), line.y + 5.0);
        ui.p.text(c, text, style);
        for (x0, x1) in [(a, c.x - 0.5 * w), (c.x + 0.5 * w, b)] {
            ui.p.rect(Rect::new(x0, c.y - 0.5, x1 - x0, 1.0), color.alpha(0.5));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_key_can_be_hit_where_it_is_drawn() {
        for kind in Kind::INSTRUMENTS {
            let area = Rect::new(10.0, 0.0, 690.0, 40.0);
            let board = Keys::new(area, kind);
            for key in kind.style_key()..=LAST {
                let r = board.key(key);
                assert!(r.x >= area.x - 0.01 && r.right() <= area.right() + 0.01, "{key}");
                assert_eq!(board.at(Pos::new(r.center().x, r.bottom() - 2.0)), Some(key));
            }
            assert_eq!(board.at(Pos::new(5.0, 5.0)), None);
        }
    }

    #[test]
    fn the_right_hand_is_the_top_octave() {
        assert_eq!(usize::from(LAST + 1 - RIGHT_KEY), string_engine::kind::RIGHT_KEYS);
    }

    #[test]
    fn every_key_says_what_it_does() {
        for kind in Kind::INSTRUMENTS {
            for set in [names::RightKeys::Off, names::RightKeys::Strokes, names::RightKeys::Patterns] {
                assert!((kind.style_key()..=LAST).all(|key| key_words(kind, set, key).starts_with(&note_name(key))));
            }
        }
    }
}
