//! Making cables: the other box is chosen, then the kind of cable, then for a control cable its two ends.

use crate::inspector::Selected;
use crate::popup::{Choose, For, Popup};
use crate::{graph, text, MachinesView, Zone};
use hum_screen::input::{Key, KeyEvent, Mods};
use hum_screen::widgets::{ListItem, Menu, MenuItem};
use hum_song::{CableId, CableKind, Machine, MachineId, NoteRule, Song};
use hum_ui::Ctx;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    Sound,
    Notes,
    Control,
}

/// A cable that has only one end so far.
#[derive(Clone, Copy, Debug)]
pub struct Connect {
    pub from: MachineId,
    /// The box that Enter would connect it to.
    pub to: Option<MachineId>,
    /// Where the mouse holds the free end.
    pub pointer: Option<(i32, i32)>,
}

/// The parameters that a cable can start from or move, in the plugin's order.
fn offered(machine: &Machine) -> Vec<u32> {
    machine.params.iter().filter(|p| !p.hidden && p.automatable).map(|p| p.id).collect()
}

fn ways(from: &Machine, to: &Machine) -> Vec<Way> {
    let both = |a: &[String], b: &[String]| !a.is_empty() && !b.is_empty();
    let mut ways = Vec::new();
    if both(&from.ports.audio_out, &to.ports.audio_in) {
        ways.push(Way::Sound);
    }
    if both(&from.ports.note_out, &to.ports.note_in) {
        ways.push(Way::Notes);
    }
    if !offered(from).is_empty() && !offered(to).is_empty() {
        ways.push(Way::Control);
    }
    ways
}

fn param_items(machine: &Machine, params: &[u32]) -> Vec<ListItem> {
    let param = |id: &u32| machine.params.iter().find(|p| p.id == *id);
    params.iter().filter_map(param).map(|p| ListItem::new(&*p.name, &*p.module)).collect()
}

pub fn knob_chooser(song: &Song, from: MachineId, to: MachineId) -> Option<Popup> {
    let machine = song.machine(from)?;
    let params = offered(machine);
    let items = param_items(machine, &params);
    let title = format!("Which knob of {} moves {}?", machine.name, text::name(song, to));
    Some(Popup::Choose(Box::new(Choose::new(title, For::Knob { from, to, params }, items))))
}

pub fn target_chooser(song: &Song, from: MachineId, knob: u32, to: MachineId) -> Popup {
    let params = song.machine(to).map(offered).unwrap_or_default();
    let items = song.machine(to).map(|m| param_items(m, &params)).unwrap_or_default();
    let title = format!("What does {} move in {}?", text::param(song, from, knob), text::name(song, to));
    Popup::Choose(Box::new(Choose::new(title, For::Target { from, knob, to, params }, items)))
}

/// Another knob or another target for a control cable.
pub fn end_chooser(song: &Song, cable: CableId, target: bool) -> Option<Popup> {
    let cable = graph::cable(song, cable)?;
    let CableKind::Control { knob, param, .. } = cable.kind else { return None };
    let machine = song.machine(if target { cable.to } else { cable.from })?;
    let params = offered(machine);
    let at = params.iter().position(|p| *p == if target { param } else { knob });
    let items = param_items(machine, &params);
    let title = if target { format!("What it moves in {}", machine.name) } else { format!("The knob of {}", machine.name) };
    let what = if target { For::CableTarget(cable.id, params) } else { For::CableKnob(cable.id, params) };
    let mut choose = Choose::new(title, what, items);
    choose.select(at.unwrap_or(0));
    Some(Popup::Choose(Box::new(choose)))
}

impl MachinesView {
    pub(crate) fn connect_from(&mut self, ctx: &mut Ctx, selected: Selected) {
        let from = match selected {
            Selected::Machine(id) => id,
            // From a cable: from where it comes.
            Selected::Cable(id) => match graph::cable(ctx.song(), id) {
                Some(cable) => cable.from,
                None => return,
            },
        };
        self.select_machine(ctx, from);
        self.focus = Zone::Plane;
        self.connect = Some(Connect { from, to: None, pointer: None });
    }

    pub(crate) fn connect_key(&mut self, ctx: &mut Ctx, event: &KeyEvent) -> bool {
        let Some(mut connect) = self.connect else { return false };
        if !event.down {
            return true;
        }
        let song = ctx.song().clone();
        if event.key == Key::Esc {
            self.connect = None;
        } else if event.key == Key::Enter {
            match connect.to {
                Some(to) => {
                    self.connect = None;
                    self.join(ctx, connect.from, to, None);
                }
                None => ctx.say("choose the other box with the arrows first"),
            }
        } else if let Some(direction) = crate::keys::arrow(event.key).filter(|_| event.mods == Mods::NONE) {
            let at = connect.to.unwrap_or(connect.from);
            let place = song.machine(at).map_or((0, 0), |m| m.place);
            let next = crate::plane::neighbour(&song, place, Some(at), direction);
            if let Some(next) = next {
                connect.to = (next != connect.from).then_some(next);
                self.connect = Some(connect);
                if let Some(machine) = song.machine(next) {
                    self.plane.reveal(machine.place);
                }
            }
        }
        true
    }

    /// Asks how, if there is more than one way. `at`: where the question appears, in cells.
    pub(crate) fn join(&mut self, ctx: &mut Ctx, from: MachineId, to: MachineId, at: Option<(i32, i32)>) {
        let song = ctx.song().clone();
        let (Some(source), Some(target)) = (song.machine(from), song.machine(to)) else { return };
        match ways(source, target)[..] {
            [] => ctx.say(format!("{} gives nothing that {} takes", source.name, target.name)),
            [only] => self.connect_by(ctx, from, to, only),
            ref several => {
                let item = |way: &Way| match way {
                    Way::Sound => MenuItem::new("Sound", Way::Sound),
                    Way::Notes => MenuItem::new("Notes", Way::Notes),
                    Way::Control => MenuItem::new("Control: a knob moves a parameter", Way::Control),
                };
                let outline = self.plane.outline(target.place);
                let at = at.unwrap_or((outline.x / 8 + 2, outline.bottom() / 16 + 1));
                self.popup = Some(Popup::Ways { menu: Menu::new(several.iter().map(item)), from, to, at });
            }
        }
    }

    pub(crate) fn connect_by(&mut self, ctx: &mut Ctx, from: MachineId, to: MachineId, way: Way) {
        match way {
            Way::Sound => self.make_cable(ctx, from, to, graph::plain_audio()),
            Way::Notes => self.make_cable(ctx, from, to, CableKind::Notes { from_port: 0, to_port: 0, rule: NoteRule::default() }),
            Way::Control => self.popup = knob_chooser(ctx.song(), from, to),
        }
    }

    pub(crate) fn make_cable(&mut self, ctx: &mut Ctx, from: MachineId, to: MachineId, kind: CableKind) {
        let label = format!("Connect {} to {}", text::name(ctx.song(), from), text::name(ctx.song(), to));
        if let Some(cable) = ctx.edit(&label, |song| graph::connect(song, from, to, kind)) {
            ctx.session.machine = Some(from);
            ctx.session.cable = Some(cable);
        }
    }

    /// Gives a control cable another knob or another target.
    pub(crate) fn point_cable(&mut self, ctx: &mut Ctx, cable: CableId, new_knob: Option<u32>, new_param: Option<u32>) {
        ctx.edit("Control cable", |song| {
            graph::change_cable(song, cable, |cable| {
                if let CableKind::Control { knob, param, .. } = &mut cable.kind {
                    *knob = new_knob.unwrap_or(*knob);
                    *param = new_param.unwrap_or(*param);
                }
            })
        });
    }
}
