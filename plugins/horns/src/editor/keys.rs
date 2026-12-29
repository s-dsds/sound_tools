//! A keyboard to try the sound on.

use super::{Editor, COLORS};
use dsp_kit::spec::note_name;
use horns_engine::instrument;
use horns_engine::params::PLAYERS;
use ui_kit::{Align, Color, MouseCursor, Pos, Rect, Text, Ui};

/// C2 to B5.
const FIRST: u8 = 36;
const LAST: u8 = 83;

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
    pub(super) fn keyboard(&mut self, ui: &mut Ui, area: Rect) {
        let t = ui.theme;
        ui.p.rrect(area, t.radius, t.well);
        let keys = area.inset_xy(3.0, 3.0);
        let it = ui.interact(Ui::id("keyboard"), area);
        let under = key_at(keys, ui.input.mouse);
        if it.held {
            if let Some(key) = under {
                // Harder toward the front of the key.
                let depth = (ui.input.mouse.y - keys.y) / key_rect(keys, key).h;
                self.core.press_pointer(key, 0.3 + 0.7 * depth.clamp(0.0, 1.0));
            }
        } else if self.core.pointer_key().is_some() {
            self.core.release_pointer();
        }
        let ink = Color::hex(0x14161b);
        let what = instrument::made(self.chosen, self.lead().make);
        for black in [false, true] {
            for key in (FIRST..=LAST).filter(|k| is_black(*k) == black) {
                let mut rect = key_rect(keys, key);
                // What the chosen instrument does not have is dim.
                let has = (what.low..=what.high).contains(&key);
                let rest = match (black, has) {
                    (false, true) => Color::hex(0xc9ced9),
                    (false, false) => Color::hex(0x878d99),
                    (true, true) => Color::hex(0x1b1e25),
                    (true, false) => Color::hex(0x33373f),
                };
                let sounded = (0..PLAYERS).find(|who| self.playing && self.tel.players[*who].key == Some(key));
                let color = if self.core.pointer_key() == Some(key) {
                    t.accent
                } else if let Some(who) = sounded {
                    COLORS[who]
                } else if it.hovered && under == Some(key) && !it.held {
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
                    ui.p.text(Pos::new(rect.center().x, rect.bottom() - 7.0), &note_name(key), Text::new(8.5, ink.alpha(0.7)).align(Align::Center));
                }
            }
        }
        if let (true, Some(key)) = (it.hovered, under) {
            ui.set_cursor(MouseCursor::Hand);
            self.hover(ui, area, &format!("{}  \u{b7}  Harder toward the front of the key. Dim keys lie outside this player's range and are moved by octaves.", note_name(key)));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_key_can_be_hit_where_it_is_drawn() {
        let area = Rect::new(0.0, 0.0, 1000.0, 44.0);
        for key in FIRST..=LAST {
            let r = key_rect(area, key);
            assert!(r.x >= -0.01 && r.right() <= area.right() + 0.01, "{key}");
            assert_eq!(key_at(area, Pos::new(r.center().x, r.bottom() - 2.0)), Some(key));
        }
        assert_eq!(key_at(area, Pos::new(-5.0, 5.0)), None);
    }
}
