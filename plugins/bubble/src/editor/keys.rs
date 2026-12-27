//! The keyboard at the bottom.

use super::look::{CREAM, GOLD, INK, RUST};
use super::Editor;
use bubble_engine::params::MODEL;
use dsp_kit::spec::note_name;
use ui_kit::{Align, Color, MouseCursor, Pos, Rect, Text, Ui};

/// C1 to C7: the pedals' octave and the five of the manual.
const FIRST: u8 = 24;
const LAST: u8 = 96;
const MANUAL: u8 = 36;

fn is_black(key: u8) -> bool {
    matches!(key % 12, 1 | 3 | 6 | 8 | 10)
}

fn whites_before(key: u8) -> usize {
    (FIRST..key).filter(|k| !is_black(*k)).count()
}

pub(super) fn key_rect(area: Rect, key: u8) -> Rect {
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
        ui.p.rrect(area, ui.theme.radius, ui.theme.well);
        let keys = area.inset_xy(4.0, 4.0);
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
        let wheels = !self.is_on(MODEL);
        for black in [false, true] {
            for key in (FIRST..=LAST).filter(|k| is_black(*k) == black) {
                let mut rect = key_rect(keys, key);
                let down = self.core.pointer_key() == Some(key) || self.playing && self.tel.keys >> key & 1 == 1;
                let mut rest = if black { Color::hex(0x211d19) } else { CREAM };
                if wheels && key < MANUAL {
                    // Under the manual are the wheels of the pedals.
                    rest = rest.mix(RUST, 0.35);
                }
                let color = if down { GOLD } else if it.hovered && under == Some(key) { rest.mix(GOLD, 0.3) } else { rest };
                if !black {
                    rect = Rect::new(rect.x + 0.5, rect.y, rect.w - 1.0, rect.h);
                }
                ui.p.rrect(rect, 2.5, color);
                ui.p.rect(Rect::new(rect.x, rect.y, rect.w, 3.0), color);
                if key % 12 == 0 {
                    let at = Pos::new(rect.center().x, rect.bottom() - 8.0);
                    ui.p.text(at, &note_name(key), Text::new(9.0, INK.alpha(0.7)).align(Align::Center));
                }
            }
        }
        if let (true, Some(key)) = (it.hovered, under) {
            ui.set_cursor(MouseCursor::Hand);
            let more = if wheels && key < MANUAL { "  \u{b7}  Under the manual: the wheels the pedals play." } else { "" };
            self.hint = format!("{}{more}", note_name(key));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_key_can_be_hit_where_it_is_drawn() {
        let area = Rect::new(0.0, 0.0, 1000.0, 60.0);
        for key in FIRST..=LAST {
            let r = key_rect(area, key);
            assert!(r.x >= -0.01 && r.right() <= area.right() + 0.01, "{key}");
            assert_eq!(key_at(area, Pos::new(r.center().x, r.bottom() - 2.0)), Some(key));
        }
    }
}
