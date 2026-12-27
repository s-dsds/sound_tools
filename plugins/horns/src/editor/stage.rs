//! The stage: every player is a bell, seen from the front. Left and right is where it stands, up
//! and down how loud it is.

use super::{Editor, COLORS, GAP};
use dsp_kit::spec::note_name;
use horns_engine::bell::Mute;
use horns_engine::params::{play, player, PLAYERS, PLAYER_NAMES};
use ui_kit::{Align, Color, MouseCursor, Pos, Rect, Shade, Text, Ui};

const RADIUS: f32 = 34.0;

/// Where on the stage a bell may be.
fn floor(area: Rect) -> Rect {
    Rect::new(area.x + 52.0, area.y + 48.0, area.w - 104.0, area.h - 126.0)
}

/// The middle of a bell for a pan (-1..=1) and a place of the level in its range (0..=1).
pub(super) fn spot(area: Rect, pan: f32, level: f32) -> Pos {
    let f = floor(area);
    Pos::new(f.x + f.w * 0.5 * (pan + 1.0), f.bottom() - f.h * level)
}

/// The other way round.
pub(super) fn unspot(area: Rect, at: Pos) -> (f32, f32) {
    let f = floor(area);
    (((at.x - f.x) / f.w * 2.0 - 1.0).clamp(-1.0, 1.0), ((f.bottom() - at.y) / f.h).clamp(0.0, 1.0))
}

impl Editor {
    pub(super) fn stage(&mut self, ui: &mut Ui, area: Rect) {
        self.backdrop(ui, area);
        // The chosen one is on top: it gets the pointer first and is drawn last.
        let mut order: Vec<usize> = (0..PLAYERS).filter(|who| *who != self.chosen).collect();
        order.insert(0, self.chosen);
        for &who in &order {
            self.move_bell(ui, area, who);
        }
        for &who in order.iter().rev() {
            self.draw_bell(ui, area, who);
        }
        self.hover(ui, area, "Left and right: where a player stands. Up and down: how loud. Click a bell to choose it, the dot beside its name to send it home.");
    }

    fn backdrop(&mut self, ui: &mut Ui, area: Rect) {
        let t = ui.theme;
        ui.p.rrect(area, t.radius + 2.0, t.well);
        let f = floor(area);
        ui.p.clipped(area, |p| {
            let middle = Pos::new(area.center().x, area.bottom() + 210.0);
            for i in 0..5 {
                p.circle_stroke(middle, 262.0 + 46.0 * i as f32, 1.0, t.border.alpha(0.55 - 0.08 * i as f32));
            }
        });
        ui.p.vline(area.center().x, f.y - 20.0, f.bottom() + 26.0, t.border.alpha(0.5));
        let style = Text::new(10.0, t.text_faint);
        ui.p.text(Pos::new(area.x + 12.0, area.bottom() - 12.0), "left", style);
        ui.p.text(Pos::new(area.right() - 12.0, area.bottom() - 12.0), "right", style.align(Align::Right));
    }

    fn bell_at(&self, area: Rect, who: usize) -> Pos {
        spot(area, self.values[player(who, play::PAN)], self.place(player(who, play::LEVEL)))
    }

    /// The switch beside a bell's name.
    fn switch_rect(at: Pos) -> Rect {
        Rect::new(at.x - 54.0, at.y + RADIUS + 5.0, 18.0, 18.0)
    }

    fn move_bell(&mut self, ui: &mut Ui, area: Rect, who: usize) {
        let at = self.bell_at(area, who);
        let on = player(who, play::ON);
        let switch = ui.interact(Ui::id_n(Ui::id("bell-switch"), who), Self::switch_rect(at));
        if switch.clicked {
            self.set(on, 1.0 - self.values[on]);
        }
        let it = ui.interact(Ui::id_n(Ui::id("bell"), who), Rect::new(at.x - RADIUS, at.y - RADIUS, 2.0 * RADIUS, 2.0 * RADIUS));
        let (pan, level) = (player(who, play::PAN), player(who, play::LEVEL));
        if it.pressed {
            self.chosen = who;
            self.grab(pan);
            self.grab(level);
            if it.double {
                self.turn(pan, Self::spec(pan).default);
                self.turn(level, Self::spec(level).default);
            }
        } else if it.held && (it.delta.x != 0.0 || it.delta.y != 0.0) {
            let (x, y) = unspot(area, at + it.delta);
            self.turn(pan, x);
            self.turn(level, Self::spec(level).from_normalized(y));
        }
        if it.hovered || switch.hovered {
            ui.set_cursor(MouseCursor::Hand);
        }
        if it.held {
            self.hint = format!("{}: {}, position {}", PLAYER_NAMES[who], self.text(level), self.text(pan));
        }
    }

    fn draw_bell(&mut self, ui: &mut Ui, area: Rect, who: usize) {
        let t = ui.theme;
        let style = self.style(who);
        let at = self.bell_at(area, who);
        let chosen = who == self.chosen;
        let color = if style.on { COLORS[who] } else { t.text_faint };
        let glance = self.tel.players[who];
        let loud = if self.playing && style.on { (glance.level * 2.2).clamp(0.0, 1.0).sqrt() } else { 0.0 };
        if loud > 0.0 {
            let reach = RADIUS + 40.0 * loud;
            ui.p.circle_shaded(at, reach, Shade::Around(at, (RADIUS * 0.8, reach), color.alpha(0.42 * loud), color.alpha(0.0)));
        }
        if chosen {
            ui.p.circle_stroke(at, RADIUS + 4.0, 1.5, Color::WHITE.alpha(0.8));
        }
        if style.on {
            ui.p.circle_shaded(at, RADIUS, Shade::Around(at, (RADIUS * 0.12, RADIUS), Color::hex(0x120d08), color));
            ui.p.circle_stroke(at, RADIUS - 1.0, 2.0, color.mix(Color::WHITE, 0.35));
        } else {
            ui.p.circle(at, RADIUS, t.panel);
            ui.p.circle_stroke(at, RADIUS - 1.0, 1.5, t.text_faint);
        }
        // What sits in the bell.
        match style.mute {
            Mute::Open => ui.p.circle(at, 6.0, Color::hex(0x0a0705)),
            Mute::Straight => {
                ui.p.circle(at, 13.0, Color::hex(0xb9c0cc));
                ui.p.circle_stroke(at, 9.0, 1.0, Color::hex(0x5a6170));
            }
            Mute::Cup => {
                ui.p.circle(at, 22.0, Color::hex(0x7b2f36));
                ui.p.circle_stroke(at, 14.0, 1.5, Color::hex(0xc58a8f));
            }
            // It covers less the wider it is open.
            Mute::Hand => ui.p.circle(at, 26.0 - 17.0 * self.lead().hand, Color::hex(0x5a3b2a)),
        }
        let dot = Self::switch_rect(at).center();
        ui.p.circle_stroke(dot, 5.5, 1.5, if style.on { color } else { t.text_dim });
        if style.on {
            ui.p.circle(dot, 3.0, color);
        }
        let name = Text::new(12.0, if chosen { t.text } else { t.text_dim }).bold();
        ui.p.text_in(Rect::new(dot.x + 12.0, dot.y - 9.0, 90.0, 18.0), PLAYER_NAMES[who], name);
        if let Some(key) = glance.key.filter(|_| self.playing && style.on) {
            ui.p.text_in(Rect::new(at.x - 40.0, at.y - RADIUS - 22.0, 80.0, 16.0), &note_name(key), Text::new(12.0, color).bold().align(Align::Center));
        }
    }

    /// The chosen player: who, what is in the bell, and the dynamics.
    pub(super) fn player_card(&mut self, ui: &mut Ui, area: Rect) {
        ui.panel(area);
        let who = self.chosen;
        let color = COLORS[who];
        let mut body = area.inset(10.0);
        let names = body.take_top(24.0);
        for i in 0..PLAYERS {
            if ui.button_ex(Ui::id_n(Ui::id("choose"), i), names.column(i, PLAYERS, 3.0), PLAYER_NAMES[i], i == who, COLORS[i]) {
                self.chosen = i;
            }
        }
        body.take_top(6.0);
        self.tabs(ui, player(who, play::MUTE), body.take_top(20.0), color);
        body.take_top(6.0);
        let mut foot = body.take_bottom(34.0);
        body.take_bottom(6.0);
        let octave = player(who, play::OCTAVE);
        let mut steps = foot.take_right(104.0);
        steps.take_top(8.0);
        foot.take_right(2.0 * GAP);
        let text = match self.values[octave] as i32 {
            0 => "8va 0".to_owned(),
            n => format!("8va {n:+}"),
        };
        let by = ui.stepper(Ui::id("octave"), steps, &text);
        if by != 0 {
            self.set(octave, self.values[octave] + by as f32);
        }
        self.hover(ui, steps, Self::spec(octave).hint);
        self.slider(ui, player(who, play::BRIGHT), foot, "Brightness", color);
        self.dynamics(ui, body);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bell_dragged_to_a_spot_is_drawn_there() {
        let area = Rect::new(12.0, 56.0, 616.0, 252.0);
        for (pan, level) in [(-1.0, 0.0), (0.3, 0.7), (1.0, 1.0)] {
            let at = spot(area, pan, level);
            let (x, y) = unspot(area, at);
            assert!((x - pan).abs() < 1e-4 && (y - level).abs() < 1e-4);
            assert!(area.contains(at) && at.y + RADIUS + 22.0 < area.bottom() && at.y - RADIUS > area.y);
        }
        assert_eq!(unspot(area, Pos::new(-500.0, 9000.0)), (-1.0, 0.0), "no further than the edge");
    }
}
