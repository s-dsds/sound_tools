//! The keyboard at the bottom, the volume and the scope at the top.

use super::controls::Axis;
use super::look::{self, INK};
use super::Editor;
use dsp_kit::spec::tracker_name as note_name;
use stomp_engine::params;
use ui_kit::{Align, Color, MouseCursor, Pos, Rect, Text, Ui};

/// C1 to B6, the keys on screen.
const FIRST: u8 = 24;
const LAST: u8 = 95;

fn is_black(key: i32) -> bool {
    matches!(key.rem_euclid(12), 1 | 3 | 6 | 8 | 10)
}

/// Where key `key` is on a keyboard from `first` to `last` (both white) in `area`.
fn key_rect(area: Rect, (first, last): (i32, i32), key: i32) -> Rect {
    let whites = |to: i32| (first..to).filter(|k| !is_black(*k)).count() as f32;
    let w = area.w / whites(last + 1);
    let x = area.x + whites(key) * w;
    if is_black(key) {
        Rect::new(x - 0.31 * w, area.y, 0.62 * w, area.h * 0.6)
    } else {
        Rect::new(x + 0.5, area.y, w - 1.0, area.h)
    }
}

/// The key at `at`: black ones lie on top.
fn key_at(area: Rect, (first, last): (i32, i32), at: Pos) -> Option<i32> {
    let hit = |black: bool| (first..=last).find(|k| is_black(*k) == black && key_rect(area, (first, last), *k).contains(at));
    hit(true).or_else(|| hit(false))
}

fn draw_key(ui: &mut Ui, rect: Rect, black: bool, lit: Option<Color>, hovered: bool) {
    let rest = if black { Color::hex(0x20242c) } else { Color::hex(0xcfd5de) };
    let color = lit.unwrap_or(if hovered { rest.mix(look::TAIL, 0.35) } else { rest });
    ui.p.rrect(rect, 2.5, color);
    // Squares off the top, where keys go under the case.
    ui.p.rect(Rect::new(rect.x, rect.y, rect.w, 3.0), color);
}

impl Editor {
    pub(super) fn keyboard(&mut self, ui: &mut Ui, rect: Rect) {
        const SPAN: (i32, i32) = (FIRST as i32, LAST as i32);
        ui.p.rrect(rect, ui.theme.radius, ui.theme.well);
        let area = rect.inset(4.0);
        let it = ui.interact(Ui::id("keyboard"), rect);
        let under = key_at(area, SPAN, ui.input.mouse);
        if it.held {
            if let Some(key) = under {
                // Harder toward the front of the key.
                let depth = (ui.input.mouse.y - area.y) / key_rect(area, SPAN, key).h;
                self.core.press_pointer(key as u8, 0.35 + 0.65 * depth.clamp(0.0, 1.0));
            }
        } else if self.core.pointer_key().is_some() {
            self.core.release_pointer();
        }
        let sounds = |key: i32| u8::try_from(key).is_ok_and(|k| self.core.pointer_key() == Some(k) || (self.playing && self.tel.key == Some(k)));
        for black in [false, true] {
            for key in (SPAN.0..=SPAN.1).filter(|k| is_black(*k) == black) {
                let cell = key_rect(area, SPAN, key);
                let lit = sounds(key).then_some(look::PUNCH);
                draw_key(ui, cell, black, lit, it.hovered && !it.held && under == Some(key));
                if key % 12 == 0 {
                    let at = Pos::new(cell.center().x, cell.bottom() - 7.0);
                    ui.p.text(at, &note_name(key as u8), Text::new(8.0, INK.alpha(0.65)).align(Align::Center));
                }
            }
        }
        if let (true, Some(key)) = (it.hovered, under) {
            ui.set_cursor(MouseCursor::Hand);
            self.hint = format!("{}  \u{b7}  Harder toward the front of the key; slide along for tied notes", note_name(key as u8));
        }
    }

    /// The volume as a slider with the output's level under it.
    pub(super) fn volume(&mut self, ui: &mut Ui, rect: Rect) {
        let mut rest = rect;
        let meter = rest.take_bottom(5.0);
        rest.take_bottom(2.0);
        self.slider(ui, params::VOLUME, rest, "Volume", look::OUT);
        for (n, level) in self.level.into_iter().enumerate() {
            let line = meter.row(n, 2, 1.0);
            ui.p.rect(line, ui.theme.well);
            // 60 dB of it.
            let far = (1.0 + 20.0 * level.max(1e-6).log10() / 60.0).clamp(0.0, 1.0);
            let color = if level >= 1.0 { ui.theme.danger } else { look::CHOP };
            ui.p.rect(Rect::new(line.x, line.y, line.w * far, line.h), color);
        }
    }

    /// The latest output, as it looks: dragging it moves the whole thing louder or softer.
    pub(super) fn scope(&mut self, ui: &mut Ui, rect: Rect) {
        ui.well(rect);
        let it = self.grip(ui, Ui::id("scope"), rect, None, Some(Axis::new(params::VOLUME, 200.0)));
        let c = rect.center();
        ui.p.hline(rect.x + 2.0, rect.right() - 2.0, c.y, ui.theme.border);
        if !self.playing {
            return;
        }
        let last = (self.tel.scope.len() - 1) as f32;
        let height = |v: f32| c.y - v.clamp(-1.0, 1.0) * (0.5 * rect.h - 3.0);
        let line: Vec<Pos> =
            self.tel.scope.iter().enumerate().map(|(i, v)| Pos::new(rect.x + 2.0 + (rect.w - 4.0) * i as f32 / last, height(*v))).collect();
        look::glow(&mut ui.p, &line, if it.hovered { 1.8 } else { 1.4 }, look::TAIL);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const AREA: Rect = Rect::new(10.0, 0.0, 600.0, 50.0);

    #[test]
    fn every_key_can_be_hit_where_it_is_drawn() {
        for span in [(i32::from(FIRST), i32::from(LAST))] {
            assert!(!is_black(span.0) && !is_black(span.1), "it begins and ends with a white key");
            for key in span.0..=span.1 {
                let r = key_rect(AREA, span, key);
                assert!(r.x >= AREA.x - 0.01 && r.right() <= AREA.right() + 0.01, "{key}");
                assert_eq!(key_at(AREA, span, Pos::new(r.center().x, r.bottom() - 2.0)), Some(key));
            }
            assert_eq!(key_at(AREA, span, Pos::new(5.0, 5.0)), None);
        }
    }
}
