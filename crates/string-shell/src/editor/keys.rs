//! The strip at the bottom: wheels, what keys mean, and a keyboard in three zones: styles, the
//! instrument, the right hand.

use super::widgets::ink_on;
use super::Editor;
use crate::names;
use crate::params::BEND;
use dsp_kit::spec::note_name;
use string_engine::kind::STYLES;
use string_engine::params::{bass, chord, play, BASS, CHORD, PLAY};
use string_engine::Kind;
use ui_kit::{Align, Color, MouseCursor, Pos, Rect, Text, Ui};

/// B6, the last of the right hand keys.
const LAST: u8 = 95;

/// The wheels as last left with the mouse.
#[derive(Default)]
pub(super) struct Wheels {
    pub bend: f32,
    wheel: f32,
}

fn is_black(key: u8) -> bool {
    matches!(key % 12, 1 | 3 | 6 | 8 | 10)
}

/// The keys in `area`, from a C to a B.
pub(super) struct Board {
    area: Rect,
    first: u8,
}

impl Board {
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
            Rect::new(x - 0.31 * w, area.y, 0.62 * w, area.h * 0.6)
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

/// Splits the strip: the controls, and the keyboard with the line of its zones over it.
pub(super) fn split(area: Rect) -> (Rect, Rect) {
    let mut row = area;
    let controls = row.take_left(456.0);
    row.take_left(8.0);
    (controls, row)
}

/// Where the keys themselves are in the keyboard's part of the strip.
pub(super) fn keys_in(area: Rect) -> Rect {
    let mut keys = area.inset_xy(3.0, 3.0);
    keys.take_top(11.0);
    keys
}

impl Editor {
    pub(super) fn keys_strip(&mut self, ui: &mut Ui, area: Rect) {
        let (mut controls, keyboard) = split(area);
        self.keyboard(ui, keyboard);
        ui.panel(controls);
        controls = controls.inset_xy(8.0, 6.0);
        self.wheels(ui, controls.take_left(40.0));
        controls.take_left(8.0);
        let bend = controls.take_right(44.0);
        controls.take_right(6.0);
        let mut columns = vec![[(PLAY.at(play::WHEEL), "Wheel"), (PLAY.at(play::PRESS), "Press")]];
        if self.kind.is_guitar() {
            columns.push([(CHORD.at(chord::KEYS), "Keys"), (CHORD.at(chord::QUALITY), "Chord")]);
            columns.push([(CHORD.at(chord::KEY), "Key"), (CHORD.at(chord::SCALE), "")]);
        } else {
            columns.push([(BASS.at(bass::VOICES), "Notes"), (BASS.at(bass::CHORD), "Groove over")]);
        }
        let n = columns.len();
        for (c, column) in columns.into_iter().enumerate() {
            for (r, (index, what)) in column.into_iter().enumerate() {
                let live = self.counts(index);
                self.choice(ui, index, controls.column(c, n, 5.0).row(r, 2, 4.0), what, live);
            }
        }
        self.knob(ui, BEND, Rect::new(bend.x, bend.y - 4.0, bend.w, bend.h + 7.0), "Bend", true);
    }

    fn wheels(&mut self, ui: &mut Ui, area: Rect) {
        let t = ui.theme;
        for i in 0..2 {
            let rect = area.column(i, 2, 5.0);
            let bend = i == 0;
            let it = ui.interact(Ui::id_n(Ui::id("wheel"), i), rect);
            if it.held {
                let up = ((rect.bottom() - 5.0 - ui.input.mouse.y) / (rect.h - 10.0)).clamp(0.0, 1.0);
                if bend {
                    // From where it was taken, or it would jump away from the middle.
                    self.wheels.bend = (-2.0 * it.from_press.y / (rect.h - 10.0)).clamp(-1.0, 1.0);
                    self.core.pitch_bend(self.wheels.bend);
                } else {
                    self.wheels.wheel = up;
                    self.core.mod_wheel(up);
                }
            }
            if it.released && bend {
                self.release_bend();
            }
            if it.hovered || it.held {
                ui.set_cursor(MouseCursor::NsResize);
            }
            let place = if bend { 0.5 + 0.5 * self.wheels.bend } else { self.wheels.wheel };
            ui.p.rrect(rect, 4.0, t.well);
            for k in 1..6 {
                ui.p.hline(rect.x + 4.0, rect.right() - 4.0, rect.y + rect.h * k as f32 / 6.0, t.border);
            }
            let y = rect.bottom() - 5.0 - place * (rect.h - 10.0);
            ui.p.rrect(
                Rect::new(rect.x + 2.0, y - 3.0, rect.w - 4.0, 6.0), 2.5,
                if it.hovered || it.held { self.look.bright } else { t.accent },
            );
            let does = self.value_text(PLAY.at(play::WHEEL));
            self.hover(
                ui, rect,
                &if bend { "The pitch wheel. It springs back.".to_owned() } else { format!("The modulation wheel. It does: {does}. Choose beside it.") },
            );
        }
    }

    /// The pitch wheel springs back, if it was held.
    pub(super) fn release_bend(&mut self) {
        if self.wheels.bend != 0.0 {
            self.wheels.bend = 0.0;
            self.core.pitch_bend(0.0);
        }
    }

    fn keyboard(&mut self, ui: &mut Ui, area: Rect) {
        let t = ui.theme;
        ui.p.rrect(area, t.radius, t.well);
        let keys = keys_in(area);
        let board = Board::new(keys, self.kind);
        self.zones(ui, Rect::new(keys.x, area.y + 2.0, keys.w, 11.0), &board);
        let it = ui.interact(Ui::id("keyboard"), keys);
        let under = board.at(ui.input.mouse);
        if it.held {
            if let Some(key) = under {
                // Harder toward the front of the key.
                let depth = (ui.input.mouse.y - keys.y) / board.key(key).h;
                self.core.press_pointer(key, 0.35 + 0.65 * depth.clamp(0.0, 1.0));
            }
        }
        let set = self.core.right_keys();
        let (low, high) = self.kind.range();
        let (styles, right) = self.look.zones;
        let fingered = self.fingered();
        for black in [false, true] {
            for key in (self.kind.style_key()..=LAST).filter(|k| is_black(*k) == black) {
                let mut rect = board.key(key);
                let job = names::right_key_at(set, key).and_then(|n| names::right_key(self.kind, set, n));
                let style = names::style_key(self.kind, key);
                let down = self.core.pointer_key() == Some(key) || (self.playing && style == Some(usize::from(self.tel.style)));
                let hovered = it.hovered && under == Some(key) && !it.held;
                let plain = if black { self.look.keys.1 } else { self.look.keys.0 };
                let rest = if style.is_some() {
                    plain.mix(styles, if black { 0.45 } else { 0.62 })
                } else if job.is_some() {
                    plain.mix(right, if black { 0.45 } else { 0.62 })
                } else if (low..=high).contains(&key) {
                    plain
                } else {
                    // Nothing to play here.
                    plain.mix(t.well, 0.62)
                };
                let color = match (down, hovered) {
                    (true, _) => t.accent,
                    _ if fingered & 1 << key != 0 => rest.mix(t.accent, 0.62),
                    (_, true) => rest.mix(if black { Color::WHITE } else { t.accent }, 0.28),
                    _ => rest,
                };
                if !black {
                    rect = Rect::new(rect.x + 0.5, rect.y, rect.w - 1.0, rect.h);
                } else {
                    ui.p.rrect(Rect::new(rect.x - 0.6, rect.y, rect.w + 1.2, rect.h + 0.8), 2.0, t.well.mix(plain, 0.5));
                }
                ui.p.rrect(rect, 2.2, color);
                // Squares off the top, where keys go under the case.
                ui.p.rect(Rect::new(rect.x, rect.y, rect.w, 3.0), color);
                let ink = ink_on(color);
                let foot = Pos::new(rect.center().x, rect.bottom() - 6.5);
                if let Some(job) = job.filter(|j| !black && j.short.chars().count() <= 3) {
                    ui.p.text(foot, job.short, Text::new(8.5, ink).bold().align(Align::Center));
                } else if key % 12 == 0 && job.is_none() {
                    ui.p.text(foot, &note_name(key), Text::new(8.0, ink.alpha(0.75)).align(Align::Center));
                }
            }
        }
        if let (true, Some(key)) = (it.hovered, under) {
            ui.set_cursor(MouseCursor::Hand);
            let text = self.key_words(key);
            self.hover(ui, keys, &text);
        }
    }

    /// The keys of the notes under the fingers of the left hand, a bit each.
    fn fingered(&self) -> u128 {
        let strings = self.tel.strings.iter().zip(self.kind.tuning()).filter(|(s, _)| self.playing && s.held && s.fret.is_finite());
        strings.fold(0, |all, (s, open)| all | 1 << (open + s.fret.clamp(0.0, 40.0).round() as u8).min(LAST))
    }

    /// What pressing `key` does.
    fn key_words(&self, key: u8) -> String {
        let set = self.core.right_keys();
        let name = note_name(key);
        if let Some(style) = names::style_key(self.kind, key).and_then(|n| self.kind.styles().get(n)) {
            return format!("{name}: {}  \u{b7}  {}", style.name, style.hint);
        }
        if let Some(job) = names::right_key_at(set, key).and_then(|n| names::right_key(self.kind, set, n)) {
            return format!("{name}: {}  \u{b7}  {} It uses what your left hand holds.", job.name, job.hint);
        }
        let (low, high) = self.kind.range();
        if (low..=high).contains(&key) {
            format!("{name}  \u{b7}  Harder toward the front of the key; slide along for legato.")
        } else {
            format!("{name}  \u{b7}  Out of the instrument's reach.")
        }
    }

    /// The names of the three zones, over their keys.
    fn zones(&mut self, ui: &mut Ui, line: Rect, board: &Board) {
        let t = ui.theme;
        let first = self.kind.style_key();
        let (low, high) = self.kind.range();
        let top = string_engine::kind::RIGHT_KEY;
        let (styles, right) = self.look.zones;
        let strokes = match self.core.right_keys() {
            names::RightKeys::Off => "",
            names::RightKeys::Strokes => "RIGHT HAND",
            names::RightKeys::Patterns => "PATTERNS",
        };
        for (from, to, text, color) in [
            (first, first + STYLES as u8 - 1, "STYLES", styles), (low, high, "PLAY", t.text_dim), (top, LAST, strokes, right),
        ] {
            if text.is_empty() {
                continue;
            }
            let (a, b) = (board.key(from).x + 2.0, board.key(to).right() - 2.0);
            let style = Text::new(8.5, color).bold().align(Align::Center);
            let w = ui.p.text_width(text, style) + 10.0;
            let c = Pos::new(0.5 * (a + b), line.center().y);
            ui.p.text(c, text, style);
            for (x0, x1) in [(a, c.x - 0.5 * w), (c.x + 0.5 * w, b)] {
                ui.p.rect(Rect::new(x0, c.y - 0.75, x1 - x0, 1.5), color.alpha(0.7));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_key_can_be_hit_where_it_is_drawn() {
        for kind in Kind::ALL {
            let area = Rect::new(10.0, 0.0, 690.0, 40.0);
            let board = Board::new(area, kind);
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
        assert_eq!(usize::from(LAST + 1 - string_engine::kind::RIGHT_KEY), string_engine::kind::RIGHT_KEYS);
    }
}
