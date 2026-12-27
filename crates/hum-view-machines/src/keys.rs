//! The keyboard: boxes and cables on the plane, lines in the panel.

use crate::commands::{self, Cmd};
use crate::inspector::{change, set_key, transfer, Field, Line, Move, Selected};
use crate::{graph, plane, text, MachinesView, Zone};
use hum_screen::input::{Key, KeyEvent, Mods, Physical};
use hum_ui::{piano, Ctx, Session};

const CTRL_SHIFT: Mods = Mods { ctrl: true, shift: true, alt: false, meta: false };

pub fn arrow(key: Key) -> Option<(i32, i32)> {
    Some(match key {
        Key::Left => (-1, 0),
        Key::Right => (1, 0),
        Key::Up => (0, -1),
        Key::Down => (0, 1),
        _ => return None,
    })
}

impl MachinesView {
    pub(crate) fn on_key(&mut self, ctx: &mut Ctx, event: &KeyEvent) -> bool {
        // A note ends when its key comes up, whatever has happened since.
        if !event.down && self.held.release(ctx.ws.link(), event.physical) {
            return true;
        }
        if self.connect.is_some() {
            return self.connect_key(ctx, event);
        }
        if !event.down {
            return false;
        }
        if event.key == Key::Esc && event.mods == Mods::NONE {
            if self.focus == Zone::Panel && !self.panel.typed.is_empty() {
                self.panel.typed.clear();
            } else {
                self.open_menu(ctx, None);
            }
            return true;
        }
        let selected = self.selected(ctx);
        let used = match self.focus {
            Zone::Plane => self.plane_key(ctx, event, selected),
            Zone::Panel => self.panel_key(ctx, event, selected),
        };
        if used {
            return true;
        }
        if let Some(cmd) = commands::of_key(event) {
            // Enter in the panel is the line's.
            if !(cmd == Cmd::Open && self.focus == Zone::Panel) {
                self.run(ctx, cmd);
            }
            return true;
        }
        self.play(ctx, event, selected)
    }

    fn plane_key(&mut self, ctx: &mut Ctx, event: &KeyEvent, selected: Selected) -> bool {
        let Some(direction) = arrow(event.key) else { return false };
        match event.mods {
            Mods::NONE => self.go(ctx, selected, direction),
            Mods::SHIFT => {
                self.plane.scroll.0 += direction.0 * 8;
                self.plane.scroll.1 += direction.1 * 4;
            }
            Mods::CTRL => self.move_box(ctx, selected, (direction.0 * 4, direction.1 * 2)),
            CTRL_SHIFT => self.move_box(ctx, selected, direction),
            _ => return false,
        }
        true
    }

    /// To the nearest box that way; from a cable to the box at its end.
    fn go(&mut self, ctx: &mut Ctx, selected: Selected, direction: (i32, i32)) {
        let song = ctx.song().clone();
        let next = match selected {
            Selected::Machine(id) => {
                let place = song.machine(id).map_or((0, 0), |m| m.place);
                plane::neighbour(&song, place, Some(id), direction)
            }
            Selected::Cable(id) => graph::cable(&song, id).map(|cable| {
                let place = |id| song.machine(id).map_or((0, 0), |m| m.place);
                let (a, b) = (place(cable.from), place(cable.to));
                let ahead = (b.0 - a.0) * direction.0 + (b.1 - a.1) * 2 * direction.1;
                if ahead >= 0 { cable.to } else { cable.from }
            }),
        };
        if let Some(next) = next {
            self.select_machine(ctx, next);
        }
    }

    fn move_box(&mut self, ctx: &mut Ctx, selected: Selected, by: (i32, i32)) {
        let Selected::Machine(id) = selected else { return ctx.say("a cable moves with its boxes") };
        let Some(place) = ctx.song().machine(id).map(|m| m.place) else { return };
        self.place_box(ctx, id, (place.0 + by.0, place.1 + by.1));
        self.plane.reveal((place.0 + by.0, place.1 + by.1));
    }

    pub(crate) fn place_box(&mut self, ctx: &mut Ctx, id: hum_song::MachineId, place: (i32, i32)) {
        let song = ctx.song().clone();
        if song.machine(id).is_some_and(|m| m.place != place) {
            ctx.edit_more(&format!("Move {}", text::name(&song, id)), |song| {
                song.machine_mut(id).map(|m| m.place = place).ok_or_else(|| "that machine is gone".into())
            });
        }
    }

    fn panel_key(&mut self, ctx: &mut Ctx, event: &KeyEvent, selected: Selected) -> bool {
        let lines = self.panel_lines(ctx, selected);
        let Some(field) = self.panel.at(&lines) else { return false };
        if let (Selected::Cable(id), Field::Curve) = (selected, field) {
            let curve = graph::cable(ctx.song(), id).and_then(transfer).cloned();
            let reply = curve.map_or(crate::curve::Reply::Ignored, |curve| self.panel.curve.key(event, &curve));
            if self.curve_replied(ctx, id, reply) {
                return true;
            }
        }
        // On a key range the piano keys say which key.
        if let (Selected::Cable(id), Field::Low | Field::High, Mods::NONE) = (selected, field, event.mods) {
            if let Some(key) = piano::key_of(event.physical, ctx.session.octave).filter(|_| !event.repeat) {
                set_key(ctx, id, field, key);
                return true;
            }
        }
        if matches!(selected, Selected::Machine(_)) {
            if let Some(typed) = event.typed_text().filter(|typed| *typed != " " || !self.panel.typed.is_empty()) {
                self.find_param(ctx, &lines, selected, &typed.to_lowercase());
                return true;
            }
            if event.key == Key::Backspace && !self.panel.typed.is_empty() {
                self.panel.typed.pop();
                return true;
            }
        }
        let fine = match event.mods {
            Mods::NONE => 1.0,
            Mods::SHIFT => 0.1,
            Mods::CTRL if matches!(event.key, Key::PageUp | Key::PageDown) => {
                self.panel.step(&lines, if event.key == Key::PageUp { -10 } else { 10 });
                return true;
            }
            _ => return false,
        };
        let how = match event.key {
            Key::Up | Key::Down => {
                self.panel.typed.clear();
                self.panel.step(&lines, if event.key == Key::Up { -1 } else { 1 });
                return true;
            }
            Key::Enter if fine == 1.0 => {
                self.panel.typed.clear();
                self.press(ctx, selected, field);
                return true;
            }
            Key::Delete if fine == 1.0 => match field {
                Field::Cable(id) | Field::Rule(id) => {
                    ctx.edit("Delete a cable", |song| graph::remove_cable(song, id));
                    return true;
                }
                _ => Move::Default,
            },
            Key::Left => Move::By(-fine),
            Key::Right => Move::By(fine),
            Key::PageUp => Move::By(10.0 * fine),
            Key::PageDown => Move::By(-10.0 * fine),
            Key::Home if fine == 1.0 => Move::Lowest,
            Key::End if fine == 1.0 => Move::Highest,
            _ => return false,
        };
        self.change(ctx, selected, field, how);
        true
    }

    /// Adds to the letters typed so far if that still finds a parameter: one that begins with them before one that has
    /// them inside.
    fn find_param(&mut self, ctx: &Ctx, lines: &[Line], selected: Selected, more: &str) {
        let Selected::Machine(id) = selected else { return };
        let Some(machine) = ctx.song().machine(id) else { return };
        let typed = format!("{}{more}", self.panel.typed);
        let param = |line: &Line| if let Line::Field(Field::Param(id)) = line { Some(*id) } else { None };
        let named = || lines.iter().filter_map(param).filter_map(|id| machine.params.iter().find(|p| p.id == id));
        let begins = named().find(|p| p.name.to_lowercase().starts_with(&typed));
        if let Some(found) = begins.or_else(|| named().find(|p| p.name.to_lowercase().contains(&typed))) {
            self.panel.go(Field::Param(found.id));
            self.panel.typed = typed;
        }
    }

    /// The piano keys, on the box that is selected or that the cable was reached from.
    fn play(&mut self, ctx: &mut Ctx, event: &KeyEvent, selected: Selected) -> bool {
        if event.mods != Mods::NONE {
            return false;
        }
        match event.physical {
            Physical::NumpadDivide => ctx.session.octave = ctx.session.octave.saturating_sub(1),
            Physical::NumpadMultiply => ctx.session.octave = (ctx.session.octave + 1).min(Session::MAX_OCTAVE),
            _ => {
                let machine = match selected {
                    Selected::Machine(id) => Some(id),
                    Selected::Cable(_) => ctx.session.machine,
                };
                let number = machine.and_then(|id| graph::number_of(ctx.song(), id));
                let (Some(key), Some(number)) = (piano::key_of(event.physical, ctx.session.octave), number) else { return false };
                let velocity = ctx.session.velocity;
                self.held.press(ctx.ws.link(), event.physical, number, key, velocity);
            }
        }
        true
    }

    /// The wheel or a drag on the arrow of a cable.
    pub(crate) fn pull_gain(&mut self, ctx: &mut Ctx, cable: hum_song::CableId, steps: f64) {
        let song = ctx.song().clone();
        change(ctx, &song, cable, Move::By(steps));
    }
}
