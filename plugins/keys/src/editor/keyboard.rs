//! The keyboard and its pitch wheel.

use super::look::INK;
use super::Editor;
use dsp_kit::spec::note_name;
use ui_kit::{Align, Color, MouseCursor, Pos, Rect, Text, Ui};

/// A0 to C8, as on a big one.
const FIRST: u8 = 21;
const LAST: u8 = 108;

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

fn has(keys: [u64; 2], key: u8) -> bool {
    keys[usize::from(key / 64)] >> (key % 64) & 1 == 1
}

impl Editor {
    pub(super) fn keyboard(&mut self, ui: &mut Ui, area: Rect) {
        let mut area = area;
        self.bend_wheel(ui, area.take_left(20.0));
        area.take_left(6.0);
        let t = ui.theme;
        ui.p.rrect(area, t.radius, t.well);
        let keys = area.inset(3.0);
        let it = ui.interact(Ui::id("keyboard"), area);
        let under = key_at(keys, ui.input.mouse);
        if it.held {
            if let Some(key) = under {
                // Harder toward the front of the key.
                let depth = (ui.input.mouse.y - keys.y) / key_rect(keys, key).h;
                self.core.press_pointer(key, 0.25 + 0.75 * depth.clamp(0.0, 1.0));
            }
        } else if self.core.pointer_key().is_some() {
            self.core.release_pointer();
        }
        let (held, sounding) = if self.playing { (self.tel.held, self.tel.sounding) } else { ([0; 2], [0; 2]) };
        for black in [false, true] {
            for key in (FIRST..=LAST).filter(|k| is_black(*k) == black) {
                let mut rect = key_rect(keys, key);
                let rest = if black { Color::hex(0x211d1a) } else { Color::hex(0xe2dacd) };
                let color = if has(held, key) || self.core.pointer_key() == Some(key) {
                    t.accent
                } else if has(sounding, key) {
                    // Still ringing.
                    rest.mix(t.accent, 0.4)
                } else if it.hovered && under == Some(key) {
                    rest.mix(if black { Color::WHITE } else { t.accent }, 0.22)
                } else {
                    rest
                };
                if !black {
                    rect = Rect::new(rect.x + 0.5, rect.y, rect.w - 1.0, rect.h);
                }
                ui.p.rrect(rect, 2.5, color);
                // Squares off the top, where keys go under the case.
                ui.p.rect(Rect::new(rect.x, rect.y, rect.w, 3.0), color);
                if key % 12 == 0 {
                    ui.p.text(Pos::new(rect.center().x, rect.bottom() - 7.0), &note_name(key), Text::new(8.5, INK.alpha(0.7)).align(Align::Center));
                }
            }
        }
        if let (true, Some(key)) = (it.hovered, under) {
            ui.set_cursor(MouseCursor::Hand);
            self.hover(ui, area, &format!("{}  \u{b7}  Harder toward the front of the key.", note_name(key)));
        }
    }

    fn bend_wheel(&mut self, ui: &mut Ui, rect: Rect) {
        let t = ui.theme;
        let it = ui.interact(Ui::id("bend"), rect);
        let bend = if it.held { (-2.0 * it.from_press.y / (rect.h - 10.0)).clamp(-1.0, 1.0) } else { 0.0 };
        if bend != self.bend {
            // It springs back when it is let go of.
            self.bend = bend;
            self.core.pitch_bend(bend);
        }
        if it.hovered || it.held {
            ui.set_cursor(MouseCursor::NsResize);
        }
        ui.p.rrect(rect, 4.0, t.well);
        for k in 1..6 {
            ui.p.hline(rect.x + 4.0, rect.right() - 4.0, rect.y + rect.h * k as f32 / 6.0, t.border);
        }
        let y = rect.center().y - 0.5 * bend * (rect.h - 10.0);
        ui.p.rrect(Rect::new(rect.x + 2.0, y - 3.0, rect.w - 4.0, 6.0), 2.5, if it.hovered || it.held { Color::WHITE } else { t.accent });
        self.hover(ui, rect, "The pitch wheel. It springs back.");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_key_can_be_hit_where_it_is_drawn() {
        let area = Rect::new(0.0, 0.0, 1030.0, 56.0);
        for key in FIRST..=LAST {
            let r = key_rect(area, key);
            assert!(r.x >= -0.01 && r.right() <= area.right() + 0.01, "{key}");
            assert_eq!(key_at(area, Pos::new(r.center().x, r.bottom() - 2.0)), Some(key));
        }
        assert_eq!(key_at(area, Pos::new(-5.0, 5.0)), None);
    }

    #[test]
    fn bits_are_keys() {
        assert!(has([0, 1], 64) && has([1 << 60, 0], 60) && !has([0, 1], 0));
    }
}
