//! The time and the character of the player: how a pattern feels, and how much of it is his own.

use super::{signs, Page};
use crate::editor::{control, widgets, Ctx};
use string_engine::params::{groove, play, GROOVE, PLAY};
use ui_kit::{Align, MouseCursor, Pos, Rect, Text, Ui};

const SWING: usize = GROOVE.at(groove::SWING);
const FEEL: usize = GROOVE.at(groove::FEEL);
const SEED: usize = GROOVE.at(groove::SEED);
/// The sliders of the player, by their words.
const CHARACTER: [(usize, &str); 3] =
    [(GROOVE.at(groove::GHOSTS), "Ghost notes"), (GROOVE.at(groove::VARY), "Own ideas"), (PLAY.at(play::HUMAN), "Loose hands")];

/// Slider `i` of the card of the player.
pub(in crate::editor) fn slider(card: Rect, i: usize) -> Rect {
    let mut room = widgets::card_room(card);
    room.take_top(5.0);
    Rect { h: widgets::SLIDER, ..room.row(i, CHARACTER.len(), 8.0) }
}

/// Where the dot is, in words: "a bit late, light swing".
fn pocket_words(feel: f64, swing: f64) -> String {
    let time = match feel {
        f if f <= -15.0 => "pushing",
        f if f <= -3.0 => "a bit early",
        f if f < 3.0 => "on the beat",
        f if f < 15.0 => "a bit late",
        _ => "laid back",
    };
    let swings = match swing {
        s if s < 0.05 => "straight",
        s if s < 0.3 => "light swing",
        s if s < 0.7 => "swung",
        s if s < 0.95 => "hard swing",
        _ => "shuffle",
    };
    format!("{time}, {swings}")
}

impl Page {
    /// Early or late, straight or swung, as one dot; and both as numbers.
    pub(super) fn pocket(&mut self, ui: &mut Ui, card: Rect, ctx: &mut Ctx) {
        let words = pocket_words(ctx.value(FEEL), ctx.value(SWING));
        let mut room = widgets::card(ui, card, "Pocket", &words);
        let mut numbers = room.take_bottom(16.0);
        room.take_bottom(7.0);
        ctx.field(ui, (FEEL, SWING), room, ["swung", "", "early", "laid back"]);
        let half = 0.5 * numbers.w;
        self.number(ui, FEEL, numbers.take_left(half - 4.0), ctx);
        self.number(ui, SWING, numbers.take_right(half - 4.0), ctx);
    }

    /// A parameter as a word and a number that can be pulled sideways, turned with the wheel and typed.
    fn number(&mut self, ui: &mut Ui, index: usize, rect: Rect, ctx: &mut Ctx) {
        if ctx.typed_over(ui, index, rect) {
            return;
        }
        let t = ui.theme;
        let it = ui.interact(control::param_id(index), rect);
        ctx.pull(ui, index, it, Pos::new(200.0, 0.0));
        let hot = it.hovered || it.held;
        let name = Text::new(11.0, if hot { t.text } else { t.text_dim });
        let w = ui.p.text_width(ctx.spec(index).name, name) + 7.0;
        ui.p.text_in(rect, ctx.spec(index).name, name);
        let value = Rect { x: rect.x + w, w: rect.w - w, ..rect };
        ui.p.text_in(value, &ctx.value_text(index), Text::new(11.0, if hot { t.accent } else { t.text }).bold());
        ctx.hint_param(ui, rect, index);
    }

    pub(super) fn player(&mut self, ui: &mut Ui, card: Rect, ctx: &mut Ctx) {
        widgets::card(ui, card, "The player", "");
        for (i, (index, words)) in CHARACTER.into_iter().enumerate() {
            ctx.slider(ui, index, slider(card, i), words);
        }
        self.take(ui, take(card), ctx);
    }

    /// Another take of the same: what the player adds of his own is played anew.
    fn take(&mut self, ui: &mut Ui, rect: Rect, ctx: &mut Ctx) {
        if ctx.typed_over(ui, SEED, rect) {
            return;
        }
        let t = ui.theme;
        let it = ui.interact(control::param_id(SEED), rect);
        let spec = ctx.spec(SEED);
        let now = ctx.value(SEED);
        let to = if it.clicked { now + 1.0 } else if it.hovered && !it.held { now + f64::from(ui.input.wheel.y.signum()) * f64::from(u8::from(ui.input.wheel.y != 0.0)) } else { now };
        // Round and round: there is no first take.
        let (min, max) = (f64::from(spec.min), f64::from(spec.max));
        let to = if to > max { min } else if to < min { max } else { to };
        if to != now {
            ctx.set(SEED, to);
        }
        if it.right_pressed {
            ctx.type_value(ui, SEED);
        }
        let hot = it.hovered || it.held;
        ui.p.rrect(rect, 0.5 * rect.h, if hot { t.control_hover } else { t.control });
        let ink = if hot { t.accent } else { t.text };
        signs::again(&mut ui.p, Pos::new(rect.right() - 13.0, rect.center().y), 4.6, ink);
        let words = Rect { w: rect.w - 32.0, x: rect.x + 10.0, ..rect };
        ui.p.text_in(words, &format!("take {:.0}", ctx.value(SEED)), Text::new(11.0, t.text).align(Align::Center));
        if hot {
            ui.set_cursor(MouseCursor::Hand);
        }
        ctx.hover(ui, rect, "Click for another take: other ghosts, other little changes. The same number always plays the same.");
    }
}

/// The button for another take, in the head of the card.
pub(in crate::editor) fn take(card: Rect) -> Rect {
    Rect::new(card.right() - 14.0 - 82.0, card.y + 7.0, 82.0, 21.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pocket_is_said_in_words() {
        let said = [(0.0, 0.0), (6.0, 0.2), (-20.0, 0.5), (30.0, 1.0)].map(|(feel, swing)| pocket_words(feel, swing));
        assert_eq!(said, ["on the beat, straight", "a bit late, light swing", "pushing, swung", "laid back, shuffle"]);
    }

    #[test]
    fn the_card_of_the_player_has_room_for_its_sliders() {
        let card = Rect::new(288.0, 442.0, 270.0, 190.0);
        assert!(take(card).bottom() < slider(card, 0).y);
        assert!(slider(card, 2).bottom() < card.bottom() - 8.0 && slider(card, 0).bottom() < slider(card, 1).y);
    }
}
