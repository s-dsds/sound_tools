//! The strip at the bottom: wheels, how notes are played, and a keyboard whose upper keys show
//! what they do to the wobble.

use super::look::{self, INK, LIME};
use super::Editor;
use crate::core::{RATE_KEY, RATE_KEY_NAMES};
use bass_engine::params::{voice, VOICE};
use bass_engine::Source;
use dsp_kit::spec::note_name;
use ui_kit::{Align, Color, MouseCursor, Pos, Rect, Text, Ui};

/// C0 to B6.
const FIRST: u8 = 12;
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

/// White keys below `key`, counted from [`FIRST`].
fn whites_before(key: u8) -> usize {
    (FIRST..key).filter(|k| !is_black(*k)).count()
}

/// Where a key is on a keyboard in `area`.
fn key_rect(area: Rect, key: u8) -> Rect {
    let w = area.w / whites_before(LAST + 1) as f32;
    let x = area.x + whites_before(key) as f32 * w;
    if is_black(key) {
        Rect::new(x - 0.31 * w, area.y, 0.62 * w, area.h * 0.6)
    } else {
        Rect::new(x, area.y, w, area.h)
    }
}

/// The key at `at`: black ones lie on top.
fn key_at(area: Rect, at: Pos) -> Option<u8> {
    let hit = |black: bool| (FIRST..=LAST).find(|k| is_black(*k) == black && key_rect(area, *k).contains(at));
    hit(true).or_else(|| hit(false))
}

impl Editor {
    pub(super) fn keys_strip(&mut self, ui: &mut Ui, area: Rect) {
        let mut row = area;
        let mut playing = row.take_left(372.0);
        row.take_left(8.0);
        self.keyboard(ui, row);

        ui.panel(playing);
        playing = playing.inset_xy(8.0, 3.0);
        let wheels = playing.take_left(44.0).inset_xy(0.0, 4.0);
        self.wheels(ui, wheels);
        playing.take_left(10.0);
        let lists = playing.take_left(78.0).inset_xy(0.0, 2.0);
        let first = VOICE.at(0, 0);
        self.choice(ui, first + voice::MODE, lists.row(0, 2, 4.0));
        self.choice(ui, first + voice::GLIDE_MODE, lists.row(1, 2, 4.0));
        playing.take_left(4.0);
        self.knob_row(ui, first, playing, &[(voice::GLIDE, "Glide"), (voice::TUNE, "Tune"), (voice::BEND, "Bend"), (voice::VELOCITY, "Velo"), (voice::DRIFT, "Drift")]);
    }

    fn wheels(&mut self, ui: &mut Ui, area: Rect) {
        let t = ui.theme;
        for i in 0..2 {
            let rect = area.column(i, 2, 6.0);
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
            let source = if bend { Source::PitchBend } else { Source::ModWheel };
            let mine = if bend { self.wheels.bend } else { self.wheels.wheel };
            let value = if it.held { mine } else { self.source_now(source).unwrap_or(mine) };
            let place = if bend { 0.5 + 0.5 * value.clamp(-1.0, 1.0) } else { value.clamp(0.0, 1.0) };
            ui.p.rrect(rect, 4.0, t.well);
            for k in 1..6 {
                ui.p.hline(rect.x + 4.0, rect.right() - 4.0, rect.y + rect.h * k as f32 / 6.0, t.border);
            }
            let y = rect.bottom() - 5.0 - place * (rect.h - 10.0);
            let color = look::source_color(source);
            ui.p.rrect(Rect::new(rect.x + 2.0, y - 3.0, rect.w - 4.0, 6.0), 2.5, if it.hovered || it.held { Color::WHITE } else { color });
            self.hover(ui, rect, if bend { "The pitch wheel. It springs back." } else { "The modulation wheel. Drag \"Wheel\" in the dock onto what it should move." });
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
        let keys = area.inset_xy(3.0, 3.0);
        let it = ui.interact(Ui::id("keyboard"), area);
        let under = key_at(keys, ui.input.mouse);
        if it.held {
            if let Some(key) = under {
                // Harder toward the front of the key.
                let depth = (ui.input.mouse.y - keys.y) / key_rect(keys, key).h;
                self.core.press_pointer(key, 0.35 + 0.65 * depth.clamp(0.0, 1.0));
            }
        } else if self.core.pointer_key().is_some() {
            self.core.release_pointer();
        }
        let rates = self.core.rate_keys();
        let held_rate = self.tel.wobble_key.filter(|_| self.playing).map(|k| RATE_KEY + k);
        for black in [false, true] {
            for key in (FIRST..=LAST).filter(|k| is_black(*k) == black) {
                let mut rect = key_rect(keys, key);
                let rate = rates && key >= RATE_KEY;
                let down = self.core.pointer_key() == Some(key) || held_rate == Some(key);
                let hovered = it.hovered && under == Some(key) && !it.held;
                let rest = match (black, rate) {
                    (false, false) => Color::hex(0xc9ced9),
                    (true, false) => Color::hex(0x1b1e25),
                    (false, true) => LIME.mix(Color::hex(0xd6dbe4), 0.3),
                    (true, true) => LIME.mix(INK, 0.55),
                };
                let color = if down { if rate { Color::WHITE } else { t.accent } } else if hovered { rest.mix(if black { Color::WHITE } else { t.accent }, 0.22) } else { rest };
                if !black {
                    rect = Rect::new(rect.x + 0.5, rect.y, rect.w - 1.0, rect.h);
                }
                ui.p.rrect(rect, 2.5, color);
                // Squares off the top, where keys go under the case.
                ui.p.rect(Rect::new(rect.x, rect.y, rect.w, 3.0), color);
                if rate {
                    // Without the "1/", which would not fit.
                    let name = RATE_KEY_NAMES[usize::from(key - RATE_KEY)];
                    let name = name.strip_prefix("1/").filter(|short| *short != "1").unwrap_or(name);
                    ui.p.text(Pos::new(rect.center().x, rect.bottom() - 7.0), name, Text::new(8.0, if black && !down { Color::WHITE } else { INK }).bold().align(Align::Center));
                } else if key % 12 == 0 {
                    ui.p.text(Pos::new(rect.center().x, rect.bottom() - 7.0), &note_name(key), Text::new(8.5, INK.alpha(0.7)).align(Align::Center));
                }
            }
        }
        if let (true, Some(key)) = (it.hovered, under) {
            ui.set_cursor(MouseCursor::Hand);
            let rate = key.checked_sub(RATE_KEY).filter(|_| rates).and_then(|k| RATE_KEY_NAMES.get(usize::from(k)));
            let text = match rate {
                Some(rate) => format!("{}: while it is held the wobble runs at {rate}. Rate keys can be switched off in the Wobble tab.", note_name(key)),
                None => format!("{}  \u{b7}  Harder toward the front of the key; slide along for legato.", note_name(key)),
            };
            self.hover(ui, area, &text);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const AREA: Rect = Rect::new(0.0, 0.0, 880.0, 50.0);

    #[test]
    fn every_key_can_be_hit_where_it_is_drawn() {
        for key in FIRST..=LAST {
            let r = key_rect(AREA, key);
            assert!(r.x >= -0.01 && r.right() <= AREA.right() + 0.01, "{key}");
            assert_eq!(key_at(AREA, Pos::new(r.center().x, r.bottom() - 2.0)), Some(key));
        }
        assert_eq!(key_at(AREA, Pos::new(-5.0, 5.0)), None);
    }

    #[test]
    fn the_rate_keys_are_the_top_octave() {
        assert_eq!((RATE_KEY, usize::from(LAST - RATE_KEY) + 1), (84, RATE_KEY_NAMES.len()));
    }
}
