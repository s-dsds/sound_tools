//! The instrument part by part: everything a parameter sets is a slider with its name on it.

use super::look;
use super::Editor;
use piano_engine::params;
use ui_kit::{Align, Color, Rect, Text, Ui};

/// Height of a slider, and the room under it.
const ROW: f32 = 34.0;
const BETWEEN: f32 = 8.0;

/// A part, its colour, what its sliders set, and what it is.
type Part = (&'static str, Color, &'static [usize], &'static str);

const PARTS: [Part; 5] = [
    ("Strings", look::STRINGS, &[params::SIZE, params::DETUNE, params::DECAY, params::RELEASE], "one to three for a key, on one bridge"),
    ("Hammers", look::HAMMERS, &[params::HAMMER, params::DYNAMICS], "felt that is harder the harder it hits"),
    ("Pedal", look::PEDAL, &[params::PEDAL, params::RINGING], "all the strings nobody struck"),
    ("Wood", look::WOOD, &[params::BOARD, params::KNOCK, params::LID], "soundboard, case and lid"),
    ("Output", look::SOUND, &[params::WIDTH, params::TUNE, params::BEND], "dry: rooms come after it"),
];

/// Where the cards are.
pub(super) fn cards(area: Rect) -> [Rect; PARTS.len()] {
    std::array::from_fn(|n| area.column(n, PARTS.len(), 8.0))
}

/// Where slider `n` of a card is.
fn row(card: Rect, n: usize) -> Rect {
    let inner = card.inset_xy(10.0, 0.0);
    Rect::new(inner.x, inner.y + 52.0 + (ROW + BETWEEN) * n as f32, inner.w, ROW)
}

/// Where the slider of a parameter is.
pub(super) fn slider(area: Rect, index: usize) -> Option<Rect> {
    let cards = cards(area);
    PARTS.iter().zip(cards).find_map(|((_, _, all, _), card)| all.iter().position(|i| *i == index).map(|n| row(card, n)))
}

impl Editor {
    pub(super) fn parts(&mut self, ui: &mut Ui, area: Rect) {
        for ((name, color, all, what), card) in PARTS.into_iter().zip(cards(area)) {
            ui.panel(card);
            let mut words = card.inset_xy(10.0, 9.0);
            ui.p.text_in(words.take_top(16.0), name, Text::new(13.0, color).bold());
            look::text_in(&mut ui.p, words.take_top(15.0), what, Text::new(10.0, ui.theme.text_faint));
            for (n, index) in all.iter().enumerate() {
                self.slider(ui, *index, row(card, n), params::TABLE[*index].spec.name, color);
            }
        }
        let strings = cards(area)[1];
        let rest = Rect::new(strings.x + 10.0, strings.bottom() - 52.0, strings.w - 20.0, 40.0);
        self.last_blow(ui, rest);
    }

    /// How hard the last key was struck.
    fn last_blow(&mut self, ui: &mut Ui, rect: Rect) {
        let mut rest = rect;
        let words = rest.take_top(16.0);
        ui.p.text_in(words, "Last touch", Text::new(10.0, ui.theme.text_faint));
        let touch = if self.tel.strikes > 0 { self.tel.touch.clamp(0.0, 1.0) } else { 0.0 };
        let said = if self.tel.strikes > 0 { format!("{} at {:02X}", dsp_kit::spec::tracker_name(self.tel.key), (touch * 127.0).round() as u8) } else { String::new() };
        ui.p.text_in(words, &said, Text::new(10.0, ui.theme.text_dim).align(Align::Right));
        let bar = rest.take_top(8.0);
        ui.p.rrect(bar, 3.0, ui.theme.well);
        ui.p.rrect(Rect { w: (bar.w * touch).max(1.0), ..bar }, 3.0, look::HAMMERS.alpha(if self.playing { 1.0 } else { 0.4 }));
        if ui.hovers(rect) {
            self.hint = "How hard the last key was struck, as a pattern writes it. The felt turns force into brightness.".to_owned();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use piano_engine::params::{COUNT, VOLUME};

    #[test]
    fn every_parameter_has_its_slider_and_none_leaves_its_card() {
        let area = super::super::areas(Rect::new(0.0, 0.0, super::super::WIDTH, super::super::HEIGHT)).middle;
        for index in (0..COUNT).filter(|i| *i != VOLUME) {
            let at = slider(area, index).unwrap_or_else(|| panic!("{} cannot be reached", params::TABLE[index].spec.name));
            assert!(at.bottom() < area.bottom() - 4.0 && at.w > 120.0, "{index}: {at:?}");
        }
        assert!(slider(area, params::DYNAMICS).unwrap().bottom() < area.bottom() - 60.0, "room for the last touch");
    }
}
