//! The notes that pass a cable, as a strip that runs away from a keyboard.

use hum_link::NoteSeen;
use hum_screen::{Color, Rect, Screen, Theme};
use hum_song::NoteRule;
use hum_ui::piano;

/// Seconds that fit into the strip.
const SPAN: f64 = 4.0;
/// The keys that are shown at least, C-3 to B-6; more octaves as soon as notes pass there.
const MIDDLE: (i32, i32) = (36, 84);
const KEYBOARD: i32 = 14;

#[derive(Clone, Copy, Debug, PartialEq)]
struct Bar {
    key: u8,
    velocity: f32,
    from: f64,
    to: Option<f64>,
}

#[derive(Default)]
pub struct Strip {
    bars: Vec<Bar>,
    /// The last note that began.
    last: Option<(u8, f32)>,
}

impl Strip {
    pub fn clear(&mut self) {
        *self = Self::default();
    }

    pub fn last(&self) -> Option<(u8, f32)> {
        self.last
    }

    pub fn feed(&mut self, notes: &[NoteSeen], now: f64) {
        for note in notes {
            // A key that begins again ends itself first.
            for bar in self.bars.iter_mut().filter(|bar| bar.key == note.key && bar.to.is_none()) {
                bar.to = Some(now);
            }
            if note.velocity > 0.0 {
                self.bars.push(Bar { key: note.key, velocity: note.velocity, from: now, to: None });
                self.last = Some((note.key, note.velocity));
            }
        }
        self.bars.retain(|bar| bar.to.is_none_or(|to| now - to < SPAN));
    }

    /// Whole octaves: from a key to the one behind the last.
    fn range(&self) -> (i32, i32) {
        let keys = || self.bars.iter().map(|bar| i32::from(bar.key));
        let (low, high) = (keys().fold(MIDDLE.0, i32::min), keys().fold(MIDDLE.1 - 1, i32::max));
        (low / 12 * 12, (high / 12 + 1) * 12)
    }

    /// The keyboard stands at the bottom, now is right above it, and what was is further up. Keys that the rule does
    /// not let through are dark.
    pub fn draw(&self, screen: &mut Screen, theme: &Theme, area: Rect, rule: &NoteRule, now: f64) {
        screen.fill_rect(area, theme.background);
        let (first, end) = self.range();
        let wide = (area.w / (end - first)).max(1);
        let left = area.x + (area.w - (end - first) * wide) / 2;
        let (floor, height) = (area.bottom() - KEYBOARD, area.h - KEYBOARD - 1);
        let sharp = |key: i32| matches!(key % 12, 1 | 3 | 6 | 8 | 10);
        let passes = |key: i32| (i32::from(rule.key_low)..=i32::from(rule.key_high)).contains(&key);
        screen.push_clip(area);
        for key in first..end {
            let x = left + (key - first) * wide;
            if passes(key) && !sharp(key) {
                screen.fill_rect(Rect::new(x, area.y, wide, height + 1), theme.panel);
            }
            if key % 12 == 0 {
                screen.vline(x, area.y, height, theme.grid);
            }
            let ivory = if passes(key) { theme.dim } else { theme.grid };
            screen.fill_rect(Rect::new(x, floor, (wide - 1).max(1), KEYBOARD), if sharp(key) { theme.raised } else { ivory });
        }
        if height > 40 {
            screen.with_font(hum_screen::Font::Dense, |screen| {
                for key in (first..end).step_by(12) {
                    screen.print_px(left + (key - first) * wide + 3, area.y + 2, &piano::name(key as u8), theme.dim, Color::NONE);
                }
            });
        }
        let y = |time: f64| floor - 1 - ((now - time) / SPAN * f64::from(height)) as i32;
        for bar in &self.bars {
            let key = i32::from(bar.key);
            let x = left + (key - first) * wide;
            let (top, bottom) = (y(bar.from), bar.to.map_or(floor, y));
            let color = theme.background.mix(theme.note, 0.35 + 0.65 * bar.velocity.clamp(0.0, 1.0));
            screen.fill_rect(Rect::new(x, top, wide, (bottom - top).max(2)), color);
            if bar.to.is_none() {
                screen.fill_rect(Rect::new(x, floor, wide, KEYBOARD), theme.live);
            }
        }
        screen.hline(area.x, floor - 1, area.w, theme.grid);
        screen.pop_clip();
    }

    /// The last note in words.
    pub fn words(&self) -> String {
        self.last.map_or_else(String::new, |(key, velocity)| format!("{} {:.0} %", piano::name(key), velocity * 100.0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seen(key: u8, velocity: f32) -> NoteSeen {
        NoteSeen { key, velocity, beat: 0.0 }
    }

    #[test]
    fn a_note_grows_until_it_ends_and_then_runs_away() {
        let mut strip = Strip::default();
        strip.feed(&[seen(60, 0.5)], 1.0);
        strip.feed(&[], 2.0);
        assert_eq!(strip.bars, [Bar { key: 60, velocity: 0.5, from: 1.0, to: None }]);
        strip.feed(&[seen(60, 0.0)], 3.0);
        assert_eq!(strip.bars[0].to, Some(3.0));
        strip.feed(&[], 3.0 + SPAN + 0.1);
        assert!(strip.bars.is_empty());
        assert_eq!(strip.words(), "C-5 50 %");
    }

    #[test]
    fn a_note_is_drawn_above_its_key() {
        let (mut strip, mut screen) = (Strip::default(), Screen::new(384, 200));
        let theme = Theme::AMBER;
        strip.feed(&[seen(60, 1.0)], 10.0);
        let area = screen.area();
        strip.draw(&mut screen, &theme, area, &NoteRule::default(), 12.0);
        // 48 keys of 8 pixels: key 60 begins at 192. Two seconds are half the strip.
        assert_eq!(screen.get(193, 150), Some(theme.note));
        assert_ne!(screen.get(193, 60), Some(theme.note), "it had not begun then");
        assert_ne!(screen.get(202, 150), Some(theme.note));
        assert_eq!(screen.get(193, 195), Some(theme.live), "its key is held");
    }

    #[test]
    fn keys_outside_the_middle_make_room_for_themselves() {
        let mut strip = Strip::default();
        assert_eq!(strip.range(), (36, 84));
        strip.feed(&[seen(30, 1.0), seen(127, 1.0)], 1.0);
        assert_eq!(strip.range(), (24, 132));
        let mut screen = Screen::new(400, 200);
        let area = screen.area();
        strip.draw(&mut screen, &Theme::AMBER, area, &NoteRule::default(), 2.0);
    }
}
