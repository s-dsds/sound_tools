//! Keys: what is open comes first, then a pattern's number, then the envelope taken up, then the table of commands.

use crate::commands::{self, Cmd};
use crate::state::ArrangeView;
use hum_screen::input::{Key, KeyEvent, Mods};
use hum_ui::Ctx;

impl ArrangeView {
    pub(crate) fn on_key(&mut self, ctx: &mut Ctx, event: &KeyEvent) -> bool {
        if self.ask.is_some() {
            self.ask_key(ctx, event);
            return true;
        }
        if !event.down {
            return false;
        }
        // Whoever goes on with something else does not wait for a sound any more.
        self.awaited = None;
        if self.drag.is_some() && event.key == Key::Esc {
            // What the mouse was doing is only carried out when it lets go.
            self.drag = None;
            return true;
        }
        if self.envelope.is_some() && self.envelope_key(ctx, event) {
            return true;
        }
        if self.envelope.is_none() {
            if let Some(digit) = hex_digit(event) {
                self.type_pattern(ctx, digit);
                return true;
            }
        }
        if self.typed.take().is_some() && matches!(event.key, Key::Esc | Key::Backspace) {
            return true;
        }
        if event.key == Key::Esc && event.mods == Mods::NONE {
            self.open_menu(ctx, None);
            return true;
        }
        match commands::find(event, self.across) {
            Some(cmd) => {
                self.run(ctx, cmd);
                true
            }
            None => false,
        }
    }

    /// Two digits are a pattern's number.
    fn type_pattern(&mut self, ctx: &mut Ctx, digit: u32) {
        let Some(first) = self.typed.take() else {
            self.typed = Some(digit);
            self.reveal = true;
            return;
        };
        let number = (first * 16 + digit) as usize;
        match ctx.song().patterns.get(number).map(|pattern| pattern.id) {
            Some(pattern) => self.place(ctx, pattern),
            None => ctx.say(format!("There is no pattern {number:02X}; N makes a new one")),
        }
    }

    /// Keys that mean something else while an envelope is edited.
    fn envelope_key(&mut self, ctx: &mut Ctx, event: &KeyEvent) -> bool {
        let Some(id) = self.envelope else { return false };
        let (less, more) = if self.across { (Key::Down, Key::Up) } else { (Key::Left, Key::Right) };
        let digit = event.typed_text().and(event.digit()).and_then(|digit| char::from_digit(digit, 10));
        let sign = matches!(event.key, Key::Char('-')).then_some('-');
        match (event.key, event.mods) {
            (key, Mods::NONE) if key == less => self.nudge_value(ctx, -0.01),
            (key, Mods::NONE) if key == more => self.nudge_value(ctx, 0.01),
            (Key::Enter, Mods::NONE) => self.ask_value(ctx, id, None),
            (Key::Delete, Mods::NONE) => self.run(ctx, Cmd::RemovePoint),
            _ => match digit.or(sign) {
                Some(first) if !event.mods.ctrl && !event.mods.alt => self.ask_value(ctx, id, Some(first)),
                _ => return false,
            },
        }
        true
    }
}

/// Digits by the place of the key as well, letters as they are printed.
fn hex_digit(event: &KeyEvent) -> Option<u32> {
    event.typed_text()?;
    event.digit().or(match event.key {
        Key::Char(ch) => ch.to_digit(16),
        _ => None,
    })
}
