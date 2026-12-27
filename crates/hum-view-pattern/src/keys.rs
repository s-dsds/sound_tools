//! What a key does: open boxes first, then piano keys, commands, and last what types into a field.

use crate::fields::Stop;
use crate::typing::is_piano;
use crate::PatternView;
use hum_screen::input::{Key, KeyEvent, Mods, Physical};
use hum_ui::Ctx;

impl PatternView {
    pub(crate) fn pressed(&mut self, ctx: &mut Ctx, event: &KeyEvent) -> bool {
        let is_shift = matches!(event.physical, Physical::ShiftLeft | Physical::ShiftRight) || event.key == Key::Shift;
        if self.chord.is_some() && (is_shift && !event.down || !is_shift && !event.mods.shift) {
            self.end_chord(ctx);
        }
        if !event.down {
            // Also with a box open: a note must end when its key comes up.
            return self.released(ctx, event) || self.popup.is_some();
        }
        self.hand.down = Some((event.physical, event.key));
        if self.popup.is_some() {
            self.popup_key(ctx, event);
            return true;
        }
        let Mods { ctrl, alt, meta, shift } = event.mods;
        let plain = !ctrl && !alt && !meta;
        if plain && self.cursor.stop == Stop::Note && is_piano(event.physical) {
            self.type_note(ctx, event.physical, shift);
            return true;
        }
        if let Some(command) = self.keys.find(event, self.cursor.stop) {
            self.run(ctx, command);
            return true;
        }
        self.arrow(ctx, event) || plain && self.typed(ctx, event)
    }

    fn typed(&mut self, ctx: &mut Ctx, event: &KeyEvent) -> bool {
        let letter = match event.key {
            Key::Char(ch) => ch.to_ascii_lowercase(),
            _ => return false,
        };
        if matches!(self.cursor.stop, Stop::Effect(_, 0)) {
            return self.type_letter(ctx, letter);
        }
        let digit = event.digit().or_else(|| letter.to_digit(16).filter(|digit| *digit > 9));
        digit.is_some_and(|digit| self.type_digit(ctx, digit as u8))
    }

    /// Arrows, and everything that marks a block while it moves.
    fn arrow(&mut self, ctx: &mut Ctx, event: &KeyEvent) -> bool {
        let marks = event.mods == Mods::SHIFT;
        if !marks && event.mods != Mods::NONE {
            return false;
        }
        let Some((song, id)) = self.open(ctx) else { return false };
        let Some(pattern) = song.pattern(id) else { return false };
        let before = self.cursor;
        let step = i64::from(ctx.session.step.max(1));
        let bar = i64::from(song.lpb_of(pattern)) * i64::from(song.beats_per_bar.max(1));
        let cursor = &mut self.cursor;
        match (event.key, marks) {
            (Key::Up, false) => cursor.down(pattern, -step),
            (Key::Down, false) => cursor.down(pattern, step),
            (Key::Left, false) => cursor.left(pattern),
            (Key::Right, false) => cursor.right(pattern),
            (Key::Up, true) => cursor.page(pattern, -1),
            (Key::Down, true) => cursor.page(pattern, 1),
            (Key::Left, true) => _ = cursor.left_column(pattern),
            (Key::Right, true) => _ = cursor.right_column(pattern),
            (Key::PageUp, true) => cursor.page(pattern, -bar),
            (Key::PageDown, true) => cursor.page(pattern, bar),
            (Key::Home, true) => cursor.home(pattern),
            (Key::End, true) => cursor.end(pattern),
            _ => return false,
        }
        if marks {
            self.mark_from(ctx, before);
        }
        self.moved(ctx, before);
        true
    }
}
