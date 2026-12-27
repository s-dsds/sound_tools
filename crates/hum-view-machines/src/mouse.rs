//! The mouse on the plane.

use crate::connect::Connect;
use crate::inspector::Selected;
use crate::plane::Hit;
use crate::{graph, MachinesView, Zone};
use hum_screen::input::{MouseButton, MouseEvent, MouseKind};
use hum_song::{CableId, MachineId};
use hum_ui::Ctx;

/// Pixels the pointer moves before a click becomes a drag.
const SLACK: i32 = 4;

/// What the button that is held down does.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Drag {
    #[default]
    None,
    /// The box follows the pointer. `grip`: where on the plane it was taken, from its corner.
    Box { machine: MachineId, grip: (i32, i32), from: (i32, i32), moves: bool },
    /// A cable is pulled out of a box once the pointer moves. `menu`: letting go before that opens the menu.
    Pull { machine: MachineId, from: (i32, i32), menu: bool },
    /// The gain of a cable follows the pointer up and down.
    Gain { cable: CableId, y: i32 },
    /// The plane follows the pointer.
    Ground { from: (i32, i32), scroll: (i32, i32) },
}

impl MachinesView {
    pub(crate) fn plane_mouse(&mut self, ctx: &mut Ctx, event: &MouseEvent) -> bool {
        let (x, y) = (event.x, event.y);
        let song = ctx.song().clone();
        match event.kind {
            MouseKind::Down(button) => {
                self.focus = Zone::Plane;
                if self.connect.is_some_and(|c| c.pointer.is_none()) {
                    // The keyboard began a cable; a click ends it.
                    let from = self.connect.take().map(|c| c.from);
                    if let (Some(from), Hit::Box { machine, .. }, MouseButton::Left) = (from, self.plane.hit(&song, x, y), button) {
                        if machine != from {
                            self.join(ctx, from, machine, Some((x / 8, y / 16)));
                        }
                    }
                    return true;
                }
                let hit = self.plane.hit(&song, x, y);
                match hit {
                    Hit::Box { machine, .. } => self.select_machine(ctx, machine),
                    Hit::Cable { cable, .. } => self.select_cable(ctx, cable),
                    Hit::Ground => {}
                }
                self.drag = match (hit, button) {
                    (Hit::Box { machine, .. }, MouseButton::Left) if event.clicks > 1 => {
                        if ctx.link().has_editor(machine) {
                            self.run(ctx, crate::commands::Cmd::Open);
                        }
                        Drag::None
                    }
                    (Hit::Box { machine, .. }, MouseButton::Right) => Drag::Pull { machine, from: (x, y), menu: true },
                    (Hit::Box { machine, edge }, MouseButton::Left) if edge || event.mods.shift => {
                        Drag::Pull { machine, from: (x, y), menu: false }
                    }
                    (Hit::Box { machine, .. }, MouseButton::Left) => {
                        let place = song.machine(machine).map_or((0, 0), |m| m.place);
                        let at = self.plane.place_at(x, y);
                        Drag::Box { machine, grip: (at.0 - place.0, at.1 - place.1), from: (x, y), moves: false }
                    }
                    (Hit::Cable { cable, arrow: true }, MouseButton::Left) => Drag::Gain { cable, y },
                    (Hit::Ground, MouseButton::Left) | (_, MouseButton::Middle) => {
                        Drag::Ground { from: (x, y), scroll: self.plane.scroll }
                    }
                    (_, MouseButton::Right) => {
                        self.open_menu(ctx, Some((x / 8, y / 16)));
                        Drag::None
                    }
                    _ => Drag::None,
                };
            }
            MouseKind::Move => return self.dragged(ctx, event),
            MouseKind::Up(_) => {
                match std::mem::take(&mut self.drag) {
                    Drag::Pull { menu: true, .. } if self.connect.is_none() => self.open_menu(ctx, Some((x / 8, y / 16))),
                    Drag::Box { moves: true, .. } | Drag::Gain { .. } => ctx.ws.settle(),
                    _ => {}
                }
                if let Some(connect) = self.connect.take_if(|c| c.pointer.is_some()) {
                    match self.plane.hit(&song, x, y) {
                        Hit::Box { machine, .. } if machine != connect.from => {
                            self.join(ctx, connect.from, machine, Some((x / 8, y / 16)));
                        }
                        Hit::Box { .. } => {}
                        _ => ctx.say("let go over another box to connect"),
                    }
                }
            }
            MouseKind::Wheel { x: wide, y: lines } => {
                if event.mods.ctrl {
                    if (lines > 0.0) == self.plane.small {
                        // The place under the pointer stays there.
                        let before = self.plane.place_at(x, y);
                        self.plane.small = !self.plane.small;
                        let after = self.plane.place_at(x, y);
                        self.plane.scroll.0 += before.0 - after.0;
                        self.plane.scroll.1 += before.1 - after.1;
                    }
                } else {
                    let (dx, dy) = if event.mods.shift { (wide - lines, 0.0) } else { (wide, lines) };
                    self.plane.scroll.0 += (dx * 6.0).round() as i32;
                    self.plane.scroll.1 -= (dy * 3.0).round() as i32;
                }
            }
            MouseKind::Leave => return false,
        }
        true
    }

    fn dragged(&mut self, ctx: &mut Ctx, event: &MouseEvent) -> bool {
        let (x, y) = (event.x, event.y);
        let far = |from: (i32, i32)| (x - from.0).abs().max((y - from.1).abs()) >= SLACK;
        match self.drag {
            Drag::None => return false,
            Drag::Box { machine, grip, from, moves } => {
                if moves || far(from) {
                    self.drag = Drag::Box { machine, grip, from, moves: true };
                    let at = self.plane.place_at(x, y);
                    self.place_box(ctx, machine, (at.0 - grip.0, at.1 - grip.1));
                }
            }
            Drag::Pull { machine, from, .. } => {
                if self.connect.is_some() || far(from) {
                    let over = match self.plane.hit(ctx.song(), x, y) {
                        Hit::Box { machine: over, .. } if over != machine => Some(over),
                        _ => None,
                    };
                    self.connect = Some(Connect { from: machine, to: over, pointer: Some((x, y)) });
                }
            }
            Drag::Gain { cable, y: last } => {
                // Three pixels are half a decibel, with Shift thirty.
                let steps = (last - y) / 3;
                if steps != 0 {
                    self.drag = Drag::Gain { cable, y: last - steps * 3 };
                    self.pull_gain(ctx, cable, f64::from(steps) * if event.mods.shift { 0.1 } else { 1.0 });
                }
            }
            Drag::Ground { from, scroll } => {
                let (now, then) = (self.plane.place_at(x, y), self.plane.place_at(from.0, from.1));
                self.plane.scroll = (scroll.0 - now.0 + then.0, scroll.1 - now.1 + then.1);
            }
        }
        true
    }

    /// The box it leaves counts as the one it was reached from, so that piano keys go on playing that.
    fn select_cable(&mut self, ctx: &mut Ctx, id: CableId) {
        if let Some(from) = graph::cable(ctx.song(), id).map(|c| c.from) {
            self.select_machine(ctx, from);
            ctx.session.cable = Some(id);
        }
    }

    pub(crate) fn mouse_over_panel(&self, ctx: &Ctx, event: &MouseEvent) -> bool {
        let _ = ctx;
        self.drag == Drag::None && self.connect.is_none_or(|c| c.pointer.is_none()) && event.x >= self.plane.area.right()
    }

    pub(crate) fn place_of_selected(&self, song: &hum_song::Song, ctx: &Ctx) -> Option<(i32, i32)> {
        match self.selected(ctx) {
            Selected::Machine(id) => song.machine(id).map(|m| m.place),
            Selected::Cable(id) => graph::cable(song, id).and_then(|c| song.machine(c.from)).map(|m| m.place),
        }
    }
}
