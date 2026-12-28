//! Every command of the view with its keys: for the keyboard, the menu and the help screen.

use crate::inspector::Selected;
use crate::popup::Popup;
use crate::{add, graph, text, MachinesView, Zone};
use hum_link::Point;
use hum_screen::input::{KeyEvent, Shortcut};
use hum_screen::widgets::{Menu, MenuItem};
use hum_song::{CableKind, Machine, MachineKind, Song};
use hum_ui::{Ctx, Deed, HelpLine};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cmd {
    Add,
    Connect,
    Open,
    Sound,
    Rename,
    Number,
    Mute,
    Solo,
    Bypass,
    TakeOut,
    Delete,
    NextCable,
    LastCable,
    InsertEffect,
    Record,
    Panel,
    Fold,
    Find,
    ShowAll,
    Zoom,
    Tidy,
}

pub struct Entry {
    pub cmd: Cmd,
    group: &'static str,
    what: &'static str,
    /// The first is the one that menus show.
    keys: &'static [&'static str],
}

const fn entry(cmd: Cmd, group: &'static str, what: &'static str, keys: &'static [&'static str]) -> Entry {
    Entry { cmd, group, what, keys }
}

pub const ENTRIES: &[Entry] = &[
    entry(Cmd::Add, "Machines", "Add a machine", &["Insert", "Ctrl+A"]),
    entry(Cmd::Open, "Machines", "Open its own window", &["Enter"]),
    entry(Cmd::Sound, "Machines", "Choose a sound", &["Alt+L"]),
    entry(Cmd::Rename, "Machines", "Rename", &["Alt+N"]),
    entry(Cmd::Number, "Machines", "Make it an instrument", &["Alt+I"]),
    entry(Cmd::Mute, "Machines", "Mute the box or the cable", &["Alt+M"]),
    entry(Cmd::Solo, "Machines", "Solo: only what passes it is heard", &["Alt+S"]),
    entry(Cmd::Bypass, "Machines", "Bypass the effect", &["Alt+B"]),
    entry(Cmd::TakeOut, "Machines", "Take the effect out, join its cables", &["Ctrl+Delete"]),
    entry(Cmd::Delete, "Machines", "Delete the box or the cable", &["Delete"]),
    entry(Cmd::Connect, "Cables", "Connect from here", &["Alt+C"]),
    entry(Cmd::NextCable, "Cables", "Next cable of the box", &["PageDown"]),
    entry(Cmd::LastCable, "Cables", "Previous cable of the box", &["PageUp"]),
    entry(Cmd::InsertEffect, "Cables", "Put an effect into the cable", &["Alt+E"]),
    entry(Cmd::Record, "Cables", "Record what passes, or stop", &["Ctrl+Shift+R"]),
    entry(Cmd::Panel, "Screen", "Go to the panel, and back", &["Tab"]),
    entry(Cmd::Fold, "Screen", "Hide the panel, to see more boxes", &["Alt+P"]),
    entry(Cmd::Find, "Screen", "Find a machine", &["Ctrl+F"]),
    entry(Cmd::ShowAll, "Screen", "Show all boxes", &["Home"]),
    entry(Cmd::Zoom, "Screen", "Small boxes, or large ones", &["Alt+Z"]),
    entry(Cmd::Tidy, "Screen", "Put all boxes in order, and keep them so", &["Alt+T"]),
];

/// What keys and the mouse do that is no command of the menu.
const MORE: &[(&str, &str, &str)] = &[
    ("Boxes", "Arrows", "Select the next box in that direction"),
    ("Boxes", "Ctrl+Arrows", "Move the box"),
    ("Boxes", "Ctrl+Shift+Arrows", "Move the box by one cell"),
    ("Boxes", "Shift+Arrows", "Scroll the plane"),
    ("Boxes", "Piano keys", "Play the selected machine, if it is an instrument"),
    ("Boxes", "Keypad / *", "Octave down, up"),
    ("Boxes", "Esc", "This menu"),
    ("Connecting", "Arrows", "Choose the other box"),
    ("Connecting", "Enter", "Make the cable"),
    ("Connecting", "Esc", "Give up"),
    ("Panel", "Up Down", "Go from line to line"),
    ("Panel", "Ctrl+PageUp Ctrl+PageDown", "Ten lines at once"),
    ("Panel", "Left Right", "Change the value; with Shift finely"),
    ("Panel", "PageUp PageDown", "Change the value in large steps"),
    ("Panel", "Home End", "Lowest and highest value"),
    ("Panel", "Delete", "Back to the default; removes a cable"),
    ("Panel", "Enter", "Type a value, press, or go to the cable"),
    ("Panel", "Letters", "Find a parameter by its name"),
    ("Panel", "Piano keys", "On a key range: set the key. Elsewhere on a cable: play"),
    ("Curve", "Left Right", "Go from point to point"),
    ("Curve", "Ctrl+Arrows", "Move the point; with Shift finely"),
    ("Curve", "Insert Delete", "Add a point, remove it"),
    ("Curve", "Enter", "Type the point: in and out in percent"),
    ("Mouse", "Click ▶ of the panel", "Hide it; a click on what is left opens it"),
    ("Mouse", "Drag a box", "Move it"),
    ("Mouse", "Drop an effect on a cable", "Put it into the cable, if it has no cables yet"),
    ("Mouse", "Drag its edge", "Connect; also with Shift or the right button"),
    ("Mouse", "Click a cable", "Select it"),
    ("Mouse", "Drag its arrow", "Gain of a sound cable, up and down"),
    ("Mouse", "Double click", "Open the plugin's own window"),
    ("Mouse", "Drag the ground", "Scroll; so does the wheel, with Shift sideways"),
    ("Mouse", "Ctrl+Wheel", "Small boxes, or large ones"),
    ("Mouse", "Right button", "The menu"),
];

pub fn help() -> Vec<HelpLine> {
    let commands = ENTRIES.iter().map(|e| HelpLine::new(e.group, &e.keys.join(", "), e.what));
    commands.chain(MORE.iter().map(|(group, keys, what)| HelpLine::new(group, keys, what))).collect()
}

/// The key that menus and lines show for a command.
pub fn key_of(cmd: Cmd) -> &'static str {
    ENTRIES.iter().find(|e| e.cmd == cmd).map_or("", |e| e.keys[0])
}

pub fn label(cmd: Cmd) -> &'static str {
    ENTRIES.iter().find(|e| e.cmd == cmd).map_or("", |e| e.what)
}

pub fn of_key(event: &KeyEvent) -> Option<Cmd> {
    let matches = |key: &&str| key.parse::<Shortcut>().is_ok_and(|shortcut| shortcut.matches(event));
    ENTRIES.iter().find(|e| e.keys.iter().any(|key| matches(&key))).map(|e| e.cmd)
}

/// The command on a line of the menu, which has a separator between groups.
pub fn at_line(line: usize) -> Option<Cmd> {
    let mut at = 0;
    for (i, e) in ENTRIES.iter().enumerate() {
        at += usize::from(i > 0 && ENTRIES[i - 1].group != e.group);
        if at == line {
            return Some(e.cmd);
        }
        at += 1;
    }
    None
}

/// Whether a command can do something for what is selected.
fn applies(cmd: Cmd, song: &Song, selected: Selected) -> bool {
    match selected {
        Selected::Machine(id) => {
            let Some(machine) = song.machine(id) else { return false };
            let plugin = matches!(machine.kind, MachineKind::Plugin(_));
            match cmd {
                Cmd::Open | Cmd::Sound => plugin,
                Cmd::Number => !machine.ports.note_in.is_empty(),
                Cmd::Bypass | Cmd::TakeOut => plugin && !machine.ports.audio_in.is_empty(),
                Cmd::Mute => machine.kind != MachineKind::Macro,
                Cmd::Solo => machine.solo || song.can_be_solo(id),
                Cmd::Delete => machine.kind != MachineKind::Master,
                Cmd::NextCable | Cmd::LastCable => song.cables.iter().any(|c| c.from == id || c.to == id),
                Cmd::InsertEffect => false,
                Cmd::Record => machine.kind == MachineKind::Master || !machine.ports.audio_out.is_empty(),
                _ => true,
            }
        }
        Selected::Cable(id) => {
            let audio = song.cable(id).is_some_and(|c| matches!(c.kind, CableKind::Audio { .. }));
            match cmd {
                Cmd::Open | Cmd::Sound | Cmd::Rename | Cmd::Number | Cmd::Solo | Cmd::Bypass | Cmd::TakeOut => false,
                Cmd::InsertEffect | Cmd::Record => audio,
                _ => true,
            }
        }
    }
}

impl MachinesView {
    pub(crate) fn menu(&self, song: &Song, selected: Selected) -> Menu<Cmd> {
        let mut items = Vec::new();
        for (i, e) in ENTRIES.iter().enumerate() {
            if i > 0 && ENTRIES[i - 1].group != e.group {
                items.push(MenuItem::separator());
            }
            let checked = match (e.cmd, selected) {
                (Cmd::Zoom, _) => self.plane.small,
                (Cmd::Fold, _) => self.folded,
                (Cmd::Mute, Selected::Machine(id)) => song.machine(id).is_some_and(|m| m.muted),
                (Cmd::Mute, Selected::Cable(id)) => song.cable(id).is_some_and(|c| c.muted),
                (Cmd::Solo, Selected::Machine(id)) => song.machine(id).is_some_and(|m| m.solo),
                (Cmd::Bypass, Selected::Machine(id)) => song.machine(id).is_some_and(|m| m.bypassed),
                _ => false,
            };
            let item = MenuItem::new(e.what, e.cmd).with_shortcut(e.keys[0]);
            items.push(item.enabled(applies(e.cmd, song, selected)).checked(checked));
        }
        Menu::new(items)
    }

    pub(crate) fn run(&mut self, ctx: &mut Ctx, cmd: Cmd) {
        let song = ctx.song().clone();
        let selected = self.selected(ctx);
        let machine = if let Selected::Machine(id) = selected { song.machine(id) } else { None };
        let named = machine.map_or("the cable", |m| m.name.as_str());
        if !applies(cmd, &song, selected) {
            let why = match cmd {
                Cmd::Delete => "the master stays: every song has one".to_owned(),
                Cmd::InsertEffect => "select a cable that carries sound first".to_owned(),
                Cmd::NextCable | Cmd::LastCable => format!("{named} has no cables"),
                Cmd::Number => format!("{named} takes no notes"),
                Cmd::Solo if selected == Selected::Machine(song.master_id()) => "everything goes through the master anyway".into(),
                Cmd::Solo => format!("no sound comes out of {named}"),
                Cmd::Record => format!("no sound passes through {named}"),
                Cmd::Open => return self.to_panel(),
                _ => format!("{} is not for {named}", label(cmd).to_lowercase()),
            };
            return ctx.say(why);
        }
        match cmd {
            Cmd::Add => self.popup = Some(add::chooser(ctx, None)),
            Cmd::Connect => self.connect_from(ctx, selected),
            Cmd::Open => {
                if let Some(m) = machine {
                    if !ctx.link().has_editor(m.id) {
                        self.to_panel();
                    } else if let Err(why) = ctx.link().open_editor(m.id) {
                        ctx.say(why);
                    }
                }
            }
            Cmd::Sound => self.choose_sound(ctx, machine),
            Cmd::Rename => self.popup = machine.map(Popup::rename),
            Cmd::Number => {
                if let Some(m) = machine {
                    match graph::number_of(&song, m.id) {
                        Some(number) => self.popup = Some(Popup::number(m.id, number)),
                        None => {
                            let label = format!("Instrument {}", m.name);
                            if let Some(number) = ctx.edit(&label, |song| graph::new_number(song, m.id)) {
                                ctx.session.instrument = number;
                                ctx.say(format!("{} is instrument {number:02X}", m.name));
                            }
                        }
                    }
                }
            }
            Cmd::Mute => mute(ctx, &song, selected),
            Cmd::Solo => solo(ctx, machine),
            Cmd::Bypass => {
                if let Some(m) = machine {
                    let label = format!("{} {}", if m.bypassed { "Stop bypassing" } else { "Bypass" }, m.name);
                    ctx.edit(&label, |song| {
                        song.machine_mut(m.id).map(|m| m.bypassed = !m.bypassed).ok_or_else(|| "that machine is gone".into())
                    });
                }
            }
            Cmd::Delete | Cmd::TakeOut => self.delete(ctx, &song, selected, cmd == Cmd::TakeOut),
            Cmd::NextCable => self.walk_cables(ctx, &song, 1),
            Cmd::LastCable => self.walk_cables(ctx, &song, -1),
            Cmd::InsertEffect => {
                if let Selected::Cable(id) = selected {
                    self.popup = Some(add::chooser(ctx, Some(id)));
                }
            }
            Cmd::Record => record(ctx, &song, selected),
            Cmd::Panel if self.focus == Zone::Plane => self.to_panel(),
            Cmd::Panel => self.focus = Zone::Plane,
            Cmd::Fold => self.fold(),
            Cmd::Find => self.popup = Some(Popup::find(&song)),
            Cmd::ShowAll => self.show_all(&song),
            Cmd::Zoom => self.zoom(&song, ctx),
            Cmd::Tidy => {
                ctx.edit("Put the boxes in order", |song| Ok(song.tidy_up()));
                let song = ctx.song().clone();
                self.show_all(&song);
            }
        }
    }

    pub(crate) fn show_all(&mut self, song: &Song) {
        self.plane.center(song);
        if !self.plane.holds(song) && !self.plane.small {
            self.plane.small = true;
            self.plane.center(song);
        }
    }

    pub(crate) fn zoom(&mut self, song: &Song, ctx: &mut Ctx) {
        // What is selected stays in the middle.
        self.plane.small = !self.plane.small;
        let (cols, rows) = self.plane.seen();
        if let Some(place) = self.place_of_selected(song, ctx) {
            self.plane.scroll = (place.0 + 9 - cols / 2, place.1 + 2 - rows / 2);
        }
    }

    fn walk_cables(&mut self, ctx: &mut Ctx, song: &Song, by: isize) {
        let Selected::Machine(id) = self.base(ctx) else { return };
        let cables: Vec<_> = song.cables.iter().filter(|c| c.from == id || c.to == id).map(|c| c.id).collect();
        if cables.is_empty() {
            return;
        }
        let at = ctx.session.cable.and_then(|cable| cables.iter().position(|c| *c == cable));
        let next = match at {
            Some(at) => (at as isize + by).rem_euclid(cables.len() as isize) as usize,
            None if by > 0 => 0,
            None => cables.len() - 1,
        };
        ctx.session.cable = Some(cables[next]);
    }

    fn delete(&mut self, ctx: &mut Ctx, song: &Song, selected: Selected, join: bool) {
        match selected {
            Selected::Cable(id) => {
                let Some(cable) = song.cable(id) else { return };
                let label = format!("Delete the cable {} to {}", text::name(song, cable.from), text::name(song, cable.to));
                ctx.edit(&label, |song| Ok(song.disconnect(id)?));
                ctx.session.cable = None;
            }
            Selected::Machine(id) => {
                let Some(machine) = song.machine(id) else { return };
                // The nearest one is selected next: what it led to, if anything.
                let next = song.cables.iter().find(|c| c.from == id && c.to != id).map(|c| c.to);
                let label = format!("{} {}", if join { "Take out" } else { "Delete" }, machine.name);
                // What the plugin holds goes into the song first, so that undo brings it back as it was.
                ctx.ws.capture_quietly();
                let done = ctx.edit(&label, |song| if join { graph::take_out(song, id) } else { Ok(song.remove_machine(id)?) });
                if done.is_some() {
                    self.select_machine(ctx, next.unwrap_or(song.master().id));
                }
            }
        }
    }
}

fn mute(ctx: &mut Ctx, song: &Song, selected: Selected) {
    let label = |muted: bool, name: &str| format!("{} {name}", if muted { "Unmute" } else { "Mute" });
    match selected {
        Selected::Machine(id) => {
            let Some(machine) = song.machine(id) else { return };
            ctx.edit(&label(machine.muted, &machine.name), |song| {
                song.machine_mut(id).map(|m| m.muted = !m.muted).ok_or_else(|| "that machine is gone".into())
            });
        }
        Selected::Cable(id) => {
            let Some(cable) = song.cable(id) else { return };
            let name = format!("the cable {} to {}", text::name(song, cable.from), text::name(song, cable.to));
            ctx.edit(&label(cable.muted, &name), |song| Ok(song.mute_cable(id, !cable.muted)?));
        }
    }
}

fn solo(ctx: &mut Ctx, machine: Option<&Machine>) {
    let Some(machine) = machine else { return };
    let label = format!("{} {}", if machine.solo { "No more solo for" } else { "Solo" }, machine.name);
    let done = ctx.edit(&label, |song| {
        song.machine_mut(machine.id).map(|m| m.solo = !m.solo).ok_or_else(|| "that machine is gone".into())
    });
    if done.is_none() {
        return;
    }
    let solo: Vec<&str> = ctx.ws.song().machines.iter().filter(|m| m.solo).map(|m| m.name.as_str()).collect();
    ctx.say(match solo.as_slice() {
        [] => "Everything is heard again".to_owned(),
        solo => format!("Only what passes through {} is heard", solo.join(" or ")),
    });
}

/// The place that a recording of what is selected listens to.
pub fn point_of(song: &Song, selected: Selected) -> Point {
    match selected {
        Selected::Cable(id) => Point::Cable(id),
        Selected::Machine(id) if song.master().id == id => Point::Master,
        Selected::Machine(machine) => Point::Machine { machine, port: 0 },
    }
}

fn record(ctx: &mut Ctx, song: &Song, selected: Selected) {
    let deed = if ctx.link().status().recording.is_some() { Deed::RecordStop } else { Deed::RecordStart(point_of(song, selected)) };
    ctx.perform(deed);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_key_is_written_as_a_shortcut_and_stands_for_one_command() {
        let mut seen: Vec<Shortcut> = Vec::new();
        for e in ENTRIES {
            assert!(!e.keys.is_empty(), "{:?} has no key", e.cmd);
            for key in e.keys {
                let shortcut: Shortcut = key.parse().unwrap();
                assert!(!seen.contains(&shortcut), "{key} is used twice");
                assert_eq!(of_key(&shortcut.event()), Some(e.cmd));
                seen.push(shortcut);
            }
        }
    }
}
