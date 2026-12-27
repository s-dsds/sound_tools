//! The bottom of the window: the chord as keys to click, how notes are played, the keyboard.

use super::controls::Axis;
use super::curves::params_values;
use super::look::{self, INK};
use super::Editor;
use dsp_kit::spec::note_name;
use raver_engine::chord::{Chord, YOURS};
use raver_engine::params::{self, CHORD_KIND, CHORD_NOTES};
use ui_kit::{Align, Color, MouseCursor, Pos, Rect, Text, Ui};

/// C1 to B6, the keys on screen.
const FIRST: u8 = 24;
const LAST: u8 = 95;
/// The notes a chord can be given with the mouse, in semitones from the key.
const LEAST: i8 = -12;
const MOST: i8 = 28;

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
    let rest = if black { Color::hex(0x231f1a) } else { Color::hex(0xdcd2c2) };
    let color = lit.unwrap_or(if hovered { rest.mix(look::CHORD, 0.35) } else { rest });
    ui.p.rrect(rect, 2.5, color);
    // Squares off the top, where keys go under the case.
    ui.p.rect(Rect::new(rect.x, rect.y, rect.w, 3.0), color);
}

impl Editor {
    /// What one key plays, as keys: the bright one is the key itself.
    pub(super) fn chord_card(&mut self, ui: &mut Ui, rect: Rect) {
        const SPAN: (i32, i32) = (LEAST as i32, MOST as i32);
        let color = look::CHORD;
        let inner = self.card(ui, rect, "Chord: what one key plays", color);
        self.choice(ui, CHORD_KIND, Rect::new(rect.right() - 100.0, rect.y + 5.0, 92.0, 17.0), Some(color));
        let area = Rect::new(inner.x, inner.y + 3.0, inner.w, inner.h - 3.0);
        let chord = Chord::of(&params_values(self));
        let it = ui.interact(Ui::id("chord-keys"), area);
        let under = key_at(area, SPAN, ui.input.mouse).filter(|_| it.hovered);
        for black in [false, true] {
            for key in (SPAN.0..=SPAN.1).filter(|k| is_black(*k) == black) {
                let cell = key_rect(area, SPAN, key);
                let lit = if key == 0 { Some(look::DIST) } else { chord.has(key as i8).then_some(color) };
                draw_key(ui, cell, black, lit, under == Some(key));
            }
        }
        let Some(key) = under else { return };
        ui.set_cursor(MouseCursor::Hand);
        self.hint = match key {
            0 => "The key you play. Click others to add them to it or take them away.".to_owned(),
            _ if chord.has(key as i8) => format!("{key:+} semitones: click to take it out of the chord"),
            _ => format!("{key:+} semitones: click to add it to the chord, up to four"),
        };
        if it.clicked {
            match chord.toggled(key as i8) {
                Some(notes) => {
                    let mut all: Vec<(usize, f64)> = notes.iter().enumerate().map(|(i, v)| (CHORD_NOTES + i, f64::from(*v))).collect();
                    all.push((CHORD_KIND, YOURS as f64));
                    self.core.params_set(&all);
                }
                None if key != 0 => self.notify("A chord has at most four notes beside the key"),
                None => {}
            }
        }
    }

    /// How notes are played.
    pub(super) fn playing_card(&mut self, ui: &mut Ui, rect: Rect) {
        let color = look::UNISON;
        let mut inner = self.card(ui, rect, "Playing", color);
        let modes = inner.take_top(18.0);
        self.segments(ui, params::MODE, modes, &["Poly", "Mono", "Legato"], color);
        inner.take_top(4.0);
        let glide = inner.take_top(18.0);
        let mut row = glide;
        let tied = row.take_right(56.0);
        row.take_right(4.0);
        self.slider(ui, params::GLIDE, row, "Glide", color);
        self.switch(ui, params::GLIDE_TIED, tied, "Tied", color);
        inner.take_top(4.0);
        self.slider(ui, params::TUNE, inner.column(0, 2, 4.0), "Tune", color);
        self.slider(ui, params::BEND, inner.column(1, 2, 4.0), "Wheel", color);
    }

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
        let chord = Chord::of(&params_values(self));
        let sounds = |key: i32| u8::try_from(key).is_ok_and(|k| self.core.pointer_key() == Some(k) || (self.playing && self.tel.key_sounds(k)));
        for black in [false, true] {
            for key in (SPAN.0..=SPAN.1).filter(|k| is_black(*k) == black) {
                let cell = key_rect(area, SPAN, key);
                let rest = if black { Color::hex(0x231f1a) } else { Color::hex(0xdcd2c2) };
                // The rest of the chord glows along.
                let along = chord.notes().iter().any(|add| *add != 0 && sounds(key - i32::from(*add)));
                let lit = if sounds(key) { Some(look::DIST) } else { along.then(|| rest.mix(look::CHORD, 0.6)) };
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
        self.slider(ui, params::VOLUME, rest, "Volume", look::UNISON);
        for (n, level) in self.level.into_iter().enumerate() {
            let line = meter.row(n, 2, 1.0);
            ui.p.rect(line, ui.theme.well);
            // 60 dB of it.
            let far = (1.0 + 20.0 * level.max(1e-6).log10() / 60.0).clamp(0.0, 1.0);
            let color = if level >= 1.0 { ui.theme.danger } else { look::OSC[2] };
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
        look::glow(&mut ui.p, &line, if it.hovered { 1.8 } else { 1.4 }, look::OSC[0]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const AREA: Rect = Rect::new(10.0, 0.0, 600.0, 50.0);

    #[test]
    fn every_key_can_be_hit_where_it_is_drawn() {
        for span in [(i32::from(FIRST), i32::from(LAST)), (i32::from(LEAST), i32::from(MOST))] {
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
