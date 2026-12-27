//! Adding machines: plugins and Hum's own.

use crate::popup::{Choose, For, Popup};
use crate::{graph, plane, MachinesView, Plane, Zone};
use hum_link::PluginChoice;
use hum_screen::widgets::ListItem;
use hum_song::{CableId, CableKind, MachineId, MachineKind, Song};
use hum_ui::Ctx;

#[derive(Clone, Debug)]
pub enum New {
    Plugin(PluginChoice),
    Own(MachineKind),
}

/// A plugin that is looked into to learn what it offers. That can take a moment, so the screen says so first.
pub struct Working {
    choice: PluginChoice,
    into: Option<CableId>,
    pub drawn: bool,
}

impl Working {
    pub fn text(&self) -> String {
        format!("Loading {} ...", self.choice.name)
    }
}

const GROUPS: [&str; 3] = ["Generators", "Effects", "Hum's own"];

/// Everything that can be added, in three groups; only effects if it goes into a cable.
pub fn chooser(ctx: &mut Ctx, into: Option<CableId>) -> Popup {
    let mut plugins = ctx.link().plugins();
    plugins.sort_by_key(|p| (!p.instrument, p.name.to_lowercase()));
    let (mut new, mut items, mut groups) = (Vec::new(), Vec::new(), Vec::new());
    for plugin in plugins.into_iter().filter(|p| into.is_none() || !p.instrument) {
        let group = usize::from(!plugin.instrument);
        let kind = if plugin.instrument { "generator" } else { "effect" };
        items.push(ListItem::new(&*plugin.name, format!("{}  {kind:>9}", plugin.vendor)));
        groups.push(group);
        new.push(New::Plugin(plugin));
    }
    if into.is_some() {
        return Popup::Choose(Box::new(Choose::new("Put an effect into the cable", For::Add { new, into }, items)));
    }
    let own = [
        ("Macro", "knobs that move others", MachineKind::Macro),
        ("Note hub", "notes to several machines", MachineKind::NoteHub),
        ("MIDI in", "notes from outside", graph::midi_all()),
        ("Tape", "plays audio clips", MachineKind::Tape),
    ];
    for (name, what, kind) in own {
        items.push(ListItem::new(name, what));
        groups.push(2);
        new.push(New::Own(kind));
    }
    Popup::Choose(Box::new(Choose::new("Add a machine", For::Add { new, into: None }, items).with_tabs(&GROUPS, groups)))
}

/// A free place one row above a box, or below it.
fn beside(song: &Song, machine: MachineId, rows: i32) -> (i32, i32) {
    let place = song.machine(machine).map_or((0, 0), |m| m.place);
    plane::free_place(song, (place.0, place.1 + rows))
}

fn takes_notes(song: &Song, id: MachineId) -> bool {
    song.machine(id).is_some_and(|m| !m.ports.note_in.is_empty())
}

impl MachinesView {
    pub(crate) fn add(&mut self, ctx: &mut Ctx, new: &New, into: Option<CableId>) {
        match new {
            New::Plugin(choice) => self.working = Some(Working { choice: choice.clone(), into, drawn: false }),
            New::Own(kind) => {
                let base = self.base(ctx);
                let near = if let crate::Selected::Machine(id) = base { id } else { ctx.song().master().id };
                let kind = kind.clone();
                let mut number = None;
                let made = ctx.edit("Add a machine", |song| {
                    let place = beside(song, near, -9);
                    let tape = kind == MachineKind::Tape;
                    let id = song.add_machine("", kind, place)?;
                    if tape {
                        song.connect_audio(id, song.master_id())?;
                    }
                    // Patterns and the keys play a hub by its number, like any instrument.
                    if takes_notes(song, id) {
                        number = Some(graph::new_number(song, id)?);
                    }
                    Ok(id)
                });
                if let Some(number) = number.filter(|_| made.is_some()) {
                    ctx.session.instrument = number;
                }
                self.added(ctx, made);
            }
        }
    }

    /// Carries out what the last frame announced.
    pub(crate) fn work(&mut self, ctx: &mut Ctx) {
        let Some(Working { choice, into, .. }) = self.working.take_if(|w| w.drawn) else { return };
        let template = match ctx.link().template(&choice.format, &choice.id) {
            Ok(template) => template,
            Err(why) => return ctx.say(format!("{} cannot be loaded: {why}", choice.name)),
        };
        let selected = self.selected(ctx);
        let into = into.or(if let crate::Selected::Cable(id) = selected { Some(id) } else { None });
        let after = if let crate::Selected::Machine(id) = self.base(ctx) { Some(id) } else { None };
        let mut number = None;
        let made = ctx.edit(&format!("Add {}", choice.name), |song| {
            let master = song.master().id;
            let sounds = !template.ports.audio_out.is_empty();
            if choice.instrument || template.ports.audio_in.is_empty() {
                let id = graph::add_plugin(song, &template, beside(song, master, -18))?;
                if sounds {
                    song.connect_audio(id, master)?;
                }
                if !template.ports.note_in.is_empty() {
                    number = Some(graph::new_number(song, id)?);
                }
                return Ok(id);
            }
            let sound = |id: &CableId| song.cable(*id).is_some_and(|c| matches!(c.kind, CableKind::Audio { .. }));
            if let Some(cable) = into.filter(sound) {
                let ends = song.cable(cable).map(|c| (c.from, c.to));
                let place = |id: MachineId| song.machine(id).map_or((0, 0), |m| m.place);
                let (a, b) = ends.map_or(((0, 0), (0, 0)), |(from, to)| (place(from), place(to)));
                let middle = plane::free_place(song, ((a.0 + b.0) / 2, (a.1 + b.1) / 2));
                let id = graph::add_plugin(song, &template, middle)?;
                graph::insert(song, cable, id)?;
                return Ok(id);
            }
            let after = after.filter(|id| song.machine(*id).is_some_and(|m| !m.ports.audio_out.is_empty()));
            let place = after.map_or_else(|| beside(song, master, -9), |id| beside(song, id, Plane::BOX.1 + 5));
            let id = graph::add_plugin(song, &template, place)?;
            match after {
                Some(after) if sounds => graph::put_after(song, after, id)?,
                // It only listens.
                Some(after) => _ = song.connect_audio(after, id)?,
                None if sounds => _ = song.connect_audio(id, master)?,
                None => {}
            }
            Ok(id)
        });
        if let Some(number) = number.filter(|_| made.is_some()) {
            ctx.session.instrument = number;
        }
        self.added(ctx, made);
    }

    fn added(&mut self, ctx: &mut Ctx, machine: Option<MachineId>) {
        if let Some(id) = machine {
            self.select_machine(ctx, id);
            self.focus = Zone::Plane;
        }
    }
}
