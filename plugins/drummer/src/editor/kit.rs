//! The page: a card of sliders for each group of parameters, and a pad for every key.

use super::look::{self, INK};
use super::Editor;
use drummer_engine::keys::{FIRST, KEYS};
use drummer_engine::params::{self, TABLE};
use dsp_kit::spec::tracker_name as note_name;
use ui_kit::{Align, Color, MouseCursor, Pos, Rect, Text, Ui};

/// Height of a slider and of the gap under it.
const LINE: f32 = 20.0;
const BETWEEN: f32 = 4.0;
/// Pads side by side.
const ACROSS: usize = 12;

/// The groups of the table as they are shown: how many columns of sliders each has.
pub(super) const CARDS: [(&str, usize, Color); 7] = [
    ("Kick", 1, look::KICK),
    ("Snare", 1, look::SNARE),
    ("Toms", 1, look::TOMS),
    ("Hats", 1, look::HATS),
    ("Cymbals", 1, look::CYMBALS),
    ("Playing", 2, look::PLAYING),
    ("Microphones", 2, look::MICS),
];

/// Where slider `n` of a card is.
fn slot(inner: Rect, columns: usize, n: usize) -> Rect {
    let column = inner.column(n % columns, columns, 6.0);
    Rect::new(column.x, column.y + (n / columns) as f32 * (LINE + BETWEEN), column.w, LINE)
}

/// The parameters of a group, in the order of the table.
fn of_group(name: &str) -> impl Iterator<Item = usize> + '_ {
    (0..TABLE.len()).filter(move |i| TABLE[*i].module == name)
}

/// The name without the group's, which stands above.
fn short(index: usize) -> &'static str {
    let (name, module) = (TABLE[index].spec.name, TABLE[index].module);
    name.strip_prefix(module).map_or(name, str::trim_start)
}

/// Pad `n` in `area`.
pub(super) fn pad(area: Rect, n: usize) -> Rect {
    area.row(n / ACROSS, KEYS.len().div_ceil(ACROSS), 4.0).column(n % ACROSS, ACROSS, 4.0)
}

impl Editor {
    pub(super) fn group_card(&mut self, ui: &mut Ui, rect: Rect, (name, columns, color): (&'static str, usize, Color)) {
        let inner = self.card(ui, rect, name, color);
        for (n, index) in of_group(name).enumerate() {
            self.slider(ui, index, slot(inner, columns, n), short(index), color);
        }
    }

    /// The mix goes out; and whether the microphones do.
    pub(super) fn output_card(&mut self, ui: &mut Ui, rect: Rect) {
        let mut inner = self.card(ui, rect, "Outputs", look::MICS);
        self.switch(ui, params::DIRECT, inner.take_top(LINE), "Direct outs", look::MICS);
        inner.take_top(BETWEEN);
        for line in ["Kick, Snare, Hats, Toms,", "Overheads and Room, each", "on an output of its own"] {
            ui.p.text_in(inner.take_top(14.0), line, Text::new(9.5, ui.theme.text_faint));
        }
    }

    /// Every key of the kit: the higher a pad is struck, the harder.
    pub(super) fn pads(&mut self, ui: &mut Ui, area: Rect) {
        let it = ui.interact(Ui::id("pads"), area);
        let under = (0..KEYS.len()).find(|n| pad(area, *n).contains(ui.input.mouse)).filter(|_| it.hovered || it.held);
        match under {
            Some(n) if it.held => {
                let place = pad(area, n);
                let force = (place.bottom() - ui.input.mouse.y) / place.h;
                self.core.press_pointer(FIRST + n as u8, 0.1 + 0.9 * force.clamp(0.0, 1.0));
            }
            _ if self.core.pointer_key().is_some() => self.core.release_pointer(),
            _ => {}
        }
        for (n, key) in KEYS.iter().enumerate() {
            let place = pad(area, n);
            let color = match key.act.piece() {
                Some(0) => look::KICK,
                Some(1) => look::SNARE,
                Some(2..=5) => look::TOMS,
                Some(6) => look::HATS,
                _ => look::CYMBALS,
            };
            let glow = key.act.piece().map_or(0.0, |p| self.lit[p]);
            let rest = if under == Some(n) { ui.theme.control_hover } else { ui.theme.control };
            ui.p.rrect(place, ui.theme.radius, rest.mix(color, 0.75 * glow));
            ui.p.rect(Rect::new(place.x + 6.0, place.bottom() - 4.0, place.w - 12.0, 2.0), color.alpha(0.8));
            let ink = if glow > 0.5 { INK } else { ui.theme.text };
            let name = key.name.split([',', '(']).next().unwrap_or("").trim_end();
            let mut inner = place.inset_xy(4.0, 4.0);
            let head = inner.take_top(12.0);
            ui.p.text_in(head, &note_name(FIRST + n as u8), Text::new(9.0, ink.alpha(0.6)).align(Align::Center));
            look::text_in(&mut ui.p, inner, name, Text::new(10.0, ink).align(Align::Center));
        }
        if let Some(n) = under {
            ui.set_cursor(MouseCursor::Hand);
            self.hint = format!("{}  {}  \u{b7}  The higher you strike a pad, the harder", note_name(FIRST + n as u8), KEYS[n].name);
        }
    }

    /// The volume as a slider with the output's level under it.
    pub(super) fn volume(&mut self, ui: &mut Ui, rect: Rect) {
        let mut rest = rect;
        let meter = rest.take_bottom(5.0);
        rest.take_bottom(2.0);
        self.slider(ui, params::VOLUME, rest, "Volume", look::SNARE);
        for (n, level) in self.level.into_iter().enumerate() {
            let line = meter.row(n, 2, 1.0);
            ui.p.rect(line, ui.theme.well);
            // 60 dB of it.
            let far = (1.0 + 20.0 * level.max(1e-6).log10() / 60.0).clamp(0.0, 1.0);
            let color = if level >= 1.0 { ui.theme.danger } else { look::PLAYING };
            ui.p.rect(Rect::new(line.x, line.y, line.w * far, line.h), color);
        }
    }
}

/// The middle of a parameter's slider in the card at `rect`, for tests that use the mouse.
pub(super) fn slider_of(rect: Rect, name: &str, index: usize) -> Option<Pos> {
    let columns = CARDS.iter().find(|c| c.0 == name)?.1;
    let mut inner = rect.inset_xy(8.0, 6.0);
    inner.take_top(18.0);
    of_group(name).position(|i| i == index).map(|n| slot(inner, columns, n).center())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_parameter_is_somewhere_in_the_window() {
        let shown: usize = CARDS.iter().map(|c| of_group(c.0).count()).sum();
        // Volume is at the top, Direct outs has a card of its own.
        assert_eq!(shown + 2, TABLE.len());
        assert_eq!(of_group("Output").count(), 2);
        assert_eq!((short(params::KICK_SIZE), short(params::STRAINER)), ("Size", "Strainer"));
    }

    #[test]
    fn every_slider_fits_its_card_and_every_pad_the_area() {
        let a = super::super::areas(Rect::new(0.0, 0.0, super::super::WIDTH, super::super::HEIGHT));
        for (card, rect) in CARDS.iter().zip(a.cards) {
            for index in of_group(card.0) {
                let at = slider_of(rect, card.0, index).unwrap();
                assert!(rect.contains(Pos::new(at.x, at.y + 0.5 * LINE)), "{}", TABLE[index].spec.key);
            }
        }
        for n in 0..KEYS.len() {
            let p = pad(a.pads, n);
            assert!(p.w > 60.0 && p.h > 30.0 && a.pads.contains(p.center()) && p.bottom() <= a.pads.bottom() + 0.01, "{n}: {p:?}");
        }
    }
}
