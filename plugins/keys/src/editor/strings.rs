//! The struck-string keyboard, seen from the side: rubber tip and anvil, foam, two pickups, and the
//! switches.

use super::look::{self, COPPER, INK, RUBBER, STEEL};
use super::{Editor, HARDNESS, MIDDLE};
use keys_engine::params::{keys, strings as p, table, KEYS, STRINGS};
use ui_kit::{Align, Color, MouseCursor, Pos, Rect, Text, Ui};

const PICKUP: usize = STRINGS.at(p::PICKUP);
const MUTE: usize = STRINGS.at(p::MUTE);
const RELEASE: usize = KEYS.at(keys::RELEASE);
/// The pickup setting as the parameter counts.
const LOWER: usize = 0;
const UPPER: usize = 1;
const BOTH: usize = 2;
const AGAINST: usize = 3;
/// How far the foam is above the string when it is off.
const LIFT: f32 = 62.0;

/// The string from the anvil to the bridge.
fn line(r: Rect) -> (Pos, Pos) {
    let y = r.y + 0.46 * r.h;
    (Pos::new(r.x + 170.0, y), Pos::new(r.right() - 34.0, y))
}

/// The setting after a click on the lower (`upper` false) or the upper pickup: it goes on or off, but one
/// always stays on.
fn after_click(setting: usize, upper: bool) -> usize {
    match (setting, upper) {
        (LOWER, true) | (UPPER, false) => BOTH,
        (BOTH | AGAINST, true) => LOWER,
        (BOTH | AGAINST, false) => UPPER,
        (same, _) => same,
    }
}

impl Editor {
    pub(super) fn string_picture(&mut self, ui: &mut Ui, r: Rect) {
        let t = ui.theme;
        let (anvil, bridge) = line(r);
        let long = bridge.x - anvil.x;
        let setting = self.get(PICKUP) as usize;
        let spots = keys_engine::strings::pickups(MIDDLE).map(|spot| bridge.x - spot as f32 * long);
        let bar = |x: f32, y: f32| Rect::new(x, anvil.y + y, 58.0, 44.0);
        // A little further apart than they are: easier to hit.
        let bars = [bar(spots[0] - 34.0, 14.0), bar(spots[1] - 40.0, -58.0)];
        let mut over = [false; 2];
        for (i, bar) in bars.iter().enumerate() {
            let it = ui.interact(Ui::id_n(Ui::id("pickup"), i), *bar);
            over[i] = it.hovered;
            if it.hovered {
                ui.set_cursor(MouseCursor::Hand);
            }
            if it.clicked {
                self.core.param_set(PICKUP, after_click(setting, i == 1) as f64);
            }
        }
        let setting = self.get(PICKUP) as usize;
        let mute = self.get(MUTE) as f32;
        let foam = Rect::new(anvil.x + 0.30 * long, anvil.y - 24.0 - LIFT * (1.0 - mute), 0.26 * long, 26.0);
        let around = Rect::new(foam.x, foam.y - 6.0, foam.w, foam.h + 10.0);
        let at_foam = self.handle(ui, Ui::id("foam"), around, &[(MUTE, [0.0, 1.0 / f64::from(LIFT)])]);
        let tip = Rect::new(anvil.x - 26.0, r.y + 4.0, 52.0, anvil.y - r.y - 8.0);
        let at_tip = self.handle(ui, Ui::id("tip"), tip, &[(HARDNESS, [0.0, -1.0 / 110.0])]);
        let yarn = Rect::new(r.x + 20.0, anvil.y - 18.0, anvil.x - r.x - 50.0, 36.0);
        let at_yarn = self.handle(ui, Ui::id("yarn"), yarn, &[(RELEASE, [-1.0 / 160.0, 0.0])]);

        let release = self.core.params.normalized(RELEASE) as f32;
        let swing = if self.playing { (self.tel.swing * 60.0).sqrt().min(14.0) } else { 0.0 };
        ui.p.clipped(r, |paint| {
            // The string, and how it moves.
            paint.line(Pos::new(r.x + 8.0, anvil.y), Pos::new(r.right() - 8.0, anvil.y), 2.4, STEEL);
            if swing > 0.4 {
                // Out to the bridge above, back below.
                let shape: Vec<Pos> = (0..=60)
                    .map(|k| {
                        let u = if k <= 30 { k as f32 / 30.0 } else { (60 - k) as f32 / 30.0 };
                        let way = if k <= 30 { -swing } else { swing };
                        Pos::new(anvil.x + long * u, anvil.y + way * (std::f32::consts::PI * u).sin())
                    })
                    .collect();
                paint.polygon(&shape, STEEL.alpha(0.18));
            }
            // Yarn: the more of it is left, the sooner it is quiet.
            let turns = 4 + (22.0 * (1.0 - release)) as usize;
            let lit = at_yarn.hovered || at_yarn.held;
            for k in 0..turns {
                let x = yarn.right() - 6.0 - (yarn.w - 10.0) * k as f32 / 26.0;
                let color = Color::hex(if k % 2 == 0 { 0xb4553f } else { 0x8f3f31 }).mix(Color::WHITE, if lit { 0.2 } else { 0.0 });
                paint.line(Pos::new(x - 3.0, anvil.y + 11.0), Pos::new(x + 3.0, anvil.y - 11.0), 5.0, color);
            }
            // Anvil and bridge.
            for (x, w) in [(anvil.x, 26.0), (bridge.x, 14.0)] {
                paint.rrect_gradient(Rect::new(x - 0.5 * w, anvil.y + 1.0, w, 40.0), 2.0, STEEL.mix(INK, 0.35), STEEL.mix(INK, 0.7));
            }
            // The tip comes down onto it and stays while a key is held.
            let down = if self.playing && self.tel.held != [0; 2] { 1.0 } else { self.flight() };
            let hard = self.get(HARDNESS) as f32;
            look::plunger(paint, Pos::new(anvil.x, anvil.y - 2.0 - 26.0 * (1.0 - down)), hard, r.y, at_tip.hovered || at_tip.held);
            // Foam.
            let lit = at_foam.hovered || at_foam.held;
            paint.rrect_gradient(foam, 6.0, RUBBER.mix(Color::WHITE, if lit { 0.25 } else { 0.08 }), RUBBER.mix(INK, 0.3));
            paint.rrect(Rect::new(foam.center().x - 16.0, foam.y - 7.0, 32.0, 9.0), 3.0, STEEL.mix(INK, 0.3));
            // The pickups.
            for (i, bar) in bars.iter().enumerate() {
                let on = setting == BOTH || setting == AGAINST || setting == i;
                let color = if on { COPPER } else { t.control };
                let color = if over[i] { color.mix(Color::WHITE, 0.18) } else { color };
                paint.rrect_gradient(*bar, 5.0, color.mix(Color::WHITE, 0.08), color.mix(INK, 0.35));
                let pole = if i == 0 { bar.y - 8.0 } else { bar.bottom() };
                paint.rect(Rect::new(bar.center().x - 5.0, pole, 10.0, 8.0), if on { STEEL } else { STEEL.mix(INK, 0.6) });
                let sign = if i == 1 && setting == AGAINST { "\u{2212}" } else { "+" };
                let (word, size, color) = if on { (sign, 18.0, INK) } else { ("off", 11.0, t.text_dim) };
                paint.text_in(*bar, word, Text::new(size, color).bold().align(Align::Center));
            }
            let style = |on: bool| Text::new(11.0, if on { t.text } else { t.text_dim });
            paint.text(Pos::new(bars[0].x - 8.0, bars[0].center().y), "Lower", style(over[0]).align(Align::Right));
            paint.text(Pos::new(bars[1].x - 8.0, bars[1].center().y), "Upper", style(over[1]).align(Align::Right));
            paint.text(Pos::new(foam.x - 8.0, foam.center().y), "Mute", style(lit).align(Align::Right));
            paint.text(Pos::new(tip.x - 2.0, tip.y + 14.0), "Tip", style(at_tip.hovered || at_tip.held).align(Align::Right));
            paint.text(Pos::new(yarn.x, yarn.bottom() + 12.0), "Yarn", style(at_yarn.hovered || at_yarn.held));
        });
        if over[0] || over[1] {
            self.hint = format!("Pickups: {}  \u{b7}  Click to switch one on or off. The lower one is warm, the upper one bright.", p::PICKUPS[setting.min(3)]);
        }
        self.hover_param(ui, around, MUTE);
        self.hammer_hint(ui, tip, at_tip.held, "", None);
        self.hover_param(ui, yarn, RELEASE);
        self.switches(ui, Rect::new(r.x + 14.0, r.bottom() - 54.0, r.w - 28.0, 42.0), setting);
    }

    /// Phase and the four tone switches.
    fn switches(&mut self, ui: &mut Ui, area: Rect, setting: usize) {
        let t = ui.theme;
        let mut row = area;
        let phase = row.take_right(136.0).centered(136.0, 30.0);
        let two = setting == BOTH || setting == AGAINST;
        let text = match setting {
            AGAINST => "Out of phase",
            BOTH => "In phase",
            _ => "One pickup",
        };
        if look::small_button(ui, Ui::id("phase"), phase, text, two.then_some(if setting == AGAINST { t.accent2 } else { t.accent })) && two {
            self.core.param_set(PICKUP, (if setting == BOTH { AGAINST } else { BOTH }) as f64);
        }
        self.hover(ui, phase, "Turns the upper pickup's signal around: what both hear alike goes, and it gets thin and hollow. Needs both pickups.");
        for (i, offset) in [p::BRILLIANT, p::TREBLE, p::MEDIUM, p::SOFT].into_iter().enumerate() {
            let index = STRINGS.at(offset);
            let mut rect = row.take_left(108.0);
            row.take_left(8.0);
            let on = self.is_on(index);
            let it = ui.interact(Ui::id_n(Ui::id("tone"), i), rect);
            if it.hovered {
                ui.set_cursor(MouseCursor::Hand);
            }
            if it.clicked {
                self.flip(index);
            }
            // A rocker, pressed at one end.
            let rocker = rect.take_left(26.0).inset_xy(0.0, 2.0);
            ui.p.rrect(rocker, 4.0, INK);
            let half = Rect::new(rocker.x + 2.0, if on { rocker.y + 2.0 } else { rocker.center().y - 2.0 }, 22.0, 0.5 * rocker.h);
            let color = if on { t.accent } else { t.control_hover };
            ui.p.rrect(half, 3.0, if it.hovered { color.mix(Color::WHITE, 0.2) } else { color });
            rect.take_left(8.0);
            ui.p.text_in(rect, table()[index].spec.name, Text { bold: on, ..Text::new(12.0, if on { t.text } else { t.text_dim }) });
            self.hover_param(ui, Rect::new(rocker.x, rocker.y, 108.0, rocker.h), index);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_click_switches_one_pickup_and_never_the_last_one() {
        assert_eq!([after_click(LOWER, true), after_click(BOTH, true)], [BOTH, LOWER]);
        assert_eq!([after_click(UPPER, false), after_click(BOTH, false)], [BOTH, UPPER]);
        assert_eq!([after_click(LOWER, false), after_click(UPPER, true)], [LOWER, UPPER]);
        assert_eq!([after_click(AGAINST, false), after_click(AGAINST, true)], [UPPER, LOWER]);
        assert_eq!(p::PICKUPS, ["Lower", "Upper", "Both", "Out of phase"]);
    }
}
