//! What opens over the arrangement: the menu, lists to choose from, and prompts for a name or a value.

use crate::commands::{self, Cmd, Group, TABLE};
use crate::details::Details;
use crate::edit;
use crate::lines;
use crate::state::ArrangeView;
use crate::words;
use hum_screen::input::{Key, KeyEvent, Mods, MouseEvent, MouseKind};
use hum_screen::widgets::{panel, List, ListItem, Menu, MenuItem, Reply, TextPrompt};
use hum_screen::{Cells, Color, Screen, Theme};
use hum_song::{CableId, CableKind, ClipContent, EnvTarget, EnvelopeId, LaneId, MachineId, ParamTarget, PatternId, SampleId, Song};
use hum_ui::Ctx;

pub enum Ask {
    Menu(Menus),
    Pick(Picker),
    Text(TextPrompt, TextFor),
    Details(Details),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Item {
    Cmd(Cmd),
    Group(Group),
}

/// The menu, and the group of it that was opened.
pub struct Menus {
    main: Menu<Item>,
    group: Option<Menu<Item>>,
    at: (i32, i32),
}

#[cfg(test)]
impl Menus {
    pub fn selected(&self) -> Option<usize> {
        self.group.as_ref().unwrap_or(&self.main).selected()
    }
}

pub struct Picker {
    title: String,
    list: List,
    what: Pick,
    cells: Cells,
}

/// What the lines of a list stand for.
pub enum Pick {
    Patterns(Vec<PatternId>),
    Samples(Vec<SampleId>),
    Movers(Vec<Mover>),
    Params(MachineId, Vec<u32>),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mover {
    Machine(MachineId),
    Cable(CableId),
}

/// What a typed text is for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TextFor {
    Lane(LaneId),
    Marker(f64),
    Value(EnvelopeId, f64),
}

impl ArrangeView {
    /// Closes what asks about something that is gone.
    pub(crate) fn settle_ask(&mut self, song: &Song) {
        let gone = match &self.ask {
            Some(Ask::Text(_, TextFor::Lane(id))) => song.lane(*id).is_none(),
            Some(Ask::Text(_, TextFor::Value(id, _))) => edit::envelope(song, *id).is_none(),
            Some(Ask::Pick(Picker { what: Pick::Params(id, _), .. })) => song.machine(*id).is_none(),
            Some(Ask::Details(details)) => edit::find_clip(song, details.clip).is_none(),
            _ => false,
        };
        if gone {
            self.ask = None;
        }
    }

    pub(crate) fn ask_key(&mut self, ctx: &mut Ctx, event: &KeyEvent) {
        match &mut self.ask {
            Some(Ask::Menu(menus)) => {
                if menus.group.is_none() && event.down {
                    // Every command's own key works, not only those that are in sight.
                    let moves = matches!(event.key, Key::Up | Key::Down | Key::Home | Key::End | Key::Enter);
                    if let Some(cmd) = commands::find(event, self.across).filter(|_| !moves || event.mods != Mods::NONE) {
                        self.ask = None;
                        return self.run(ctx, cmd);
                    }
                }
                // Some commands have these keys themselves. In a menu they belong to the menu, whose widget looks at
                // the keys of its commands first, but only with the modifiers these have.
                let moves = matches!(event.key, Key::Up | Key::Down | Key::Home | Key::End | Key::Enter);
                let mods = if moves && event.mods == Mods::NONE { Mods::CTRL | Mods::ALT | Mods::SHIFT } else { event.mods };
                let reply = menus.group.as_mut().unwrap_or(&mut menus.main).key(&KeyEvent { mods, ..event.clone() });
                self.menu_reply(ctx, reply);
            }
            Some(Ask::Pick(picker)) => {
                let reply = picker.list.key(event);
                self.pick_reply(ctx, reply);
            }
            Some(Ask::Text(prompt, _)) => {
                let reply = prompt.key(event, &mut self.clipboard);
                self.text_reply(ctx, reply);
            }
            Some(Ask::Details(_)) => self.details_key(ctx, event),
            None => {}
        }
    }

    pub(crate) fn ask_mouse(&mut self, ctx: &mut Ctx, event: &MouseEvent) {
        match &mut self.ask {
            Some(Ask::Menu(menus)) => {
                let reply = menus.group.as_mut().unwrap_or(&mut menus.main).mouse(event);
                // A click beside the menu closes all of it.
                if reply == Reply::Cancelled { self.ask = None } else { self.menu_reply(ctx, reply) }
            }
            Some(Ask::Pick(picker)) => {
                let inside = picker.cells.pixels(self.font).contains(event.x, event.y);
                if matches!(event.kind, MouseKind::Down(_)) && !inside {
                    self.ask = None;
                    return;
                }
                let reply = picker.list.mouse(event);
                self.pick_reply(ctx, reply);
            }
            Some(Ask::Text(prompt, _)) => {
                let reply = prompt.mouse(event);
                self.text_reply(ctx, reply);
            }
            Some(Ask::Details(_)) => self.details_mouse(ctx, event),
            None => {}
        }
    }

    // The menu.

    /// At a cell, or beside the cursor.
    pub(crate) fn open_menu(&mut self, ctx: &mut Ctx, at: Option<(i32, i32)>) {
        let song = ctx.ws.song().clone();
        let at = at.unwrap_or_else(|| {
            let layout = self.layout(&song, self.area);
            let slot = ctx.session.lane.and_then(|id| layout.slot(id));
            let (x, y) = slot.map_or(layout.body_px().center(), |slot| {
                let cell = layout.box_of(slot, ctx.session.beat, self.step.beats(&song));
                if self.across { (cell.x, cell.bottom()) } else { (cell.right(), cell.y) }
            });
            let (col, row) = layout.cell(x, y);
            (col, row + 1)
        });
        let often: &[Cmd] = match self.envelope {
            Some(_) => &[Cmd::SetPoint, Cmd::Shape, Cmd::RemovePoint, Cmd::NextEnvelope],
            None => &[Cmd::Open, Cmd::NewPattern, Cmd::Split, Cmd::Duplicate, Cmd::Mute, Cmd::Delete, Cmd::ClipToSample],
        };
        let mut items: Vec<MenuItem<Item>> = often.iter().map(|cmd| self.item(ctx, *cmd)).collect();
        items.push(MenuItem::separator());
        items.extend(Group::ALL.iter().map(|group| MenuItem::new(&format!("{}…", group.name()), Item::Group(*group))));
        self.ask = Some(Ask::Menu(Menus { main: Menu::new(items), group: None, at }));
    }

    fn item(&self, ctx: &Ctx, cmd: Cmd) -> MenuItem<Item> {
        let entry = TABLE.iter().find(|entry| entry.cmd == cmd).expect("every command is in the table");
        let item = MenuItem::new(entry.what, Item::Cmd(cmd)).enabled(self.can(ctx, cmd)).checked(self.is_on(ctx, cmd));
        match commands::shortcuts(entry, self.across).next() {
            Some(shortcut) => item.with_key(shortcut),
            None => item,
        }
    }

    /// Whether the command has something to work on now.
    fn can(&self, ctx: &Ctx, cmd: Cmd) -> bool {
        let song = ctx.ws.song();
        let clips = || self.chosen(song, ctx.session);
        let plays = |sound: bool| {
            clips().iter().filter_map(|id| edit::find_clip(song, *id)).any(|(_, c)| matches!(c.content, ClipContent::Audio(_)) == sound)
        };
        let lane = ctx.session.lane.and_then(|id| song.lane(id));
        match cmd {
            Cmd::Cut | Cmd::Copy | Cmd::Duplicate | Cmd::Delete | Cmd::Mute | Cmd::Details | Cmd::Shorter | Cmd::Longer
            | Cmd::OwnLength | Cmd::ClipToSample | Cmd::ClipToFile | Cmd::Pick => !clips().is_empty(),
            Cmd::OwnPattern | Cmd::PatternToSample | Cmd::PatternToFile => plays(false),
            Cmd::Louder | Cmd::Softer | Cmd::FadeIn | Cmd::FadeOut | Cmd::Reverse => plays(true),
            Cmd::Paste => !self.held.is_empty(),
            Cmd::RangeToSample | Cmd::RangeToFile => self.mark.is_some() || song.loop_on,
            Cmd::SongToSample | Cmd::SongToFile => song.length() > 0.0,
            Cmd::RemoveLane | Cmd::RenameLane | Cmd::MuteLane | Cmd::SoloLane => lane.is_some(),
            Cmd::NextEnvelope | Cmd::HideEnvelope => lane.is_some_and(|lane| !lane.envelopes.is_empty()),
            Cmd::RemoveEnvelope | Cmd::SetPoint | Cmd::Shape => {
                self.envelope.is_some() || lane.is_some_and(|lane| lane.envelopes.len() == 1)
            }
            Cmd::RemovePoint => self.envelope.is_some_and(|id| self.point_here(ctx, id).is_some()),
            Cmd::ChooseSample => !song.samples.is_empty(),
            Cmd::ChoosePattern => !song.patterns.is_empty(),
            _ => true,
        }
    }

    fn is_on(&self, ctx: &Ctx, cmd: Cmd) -> bool {
        let song = ctx.ws.song();
        let lane = ctx.session.lane.and_then(|id| song.lane(id));
        match cmd {
            Cmd::Follow => ctx.session.follow,
            Cmd::LoopOnOff => song.loop_on,
            Cmd::MuteLane => lane.is_some_and(|lane| lane.muted),
            Cmd::SoloLane => lane.is_some_and(|lane| lane.solo),
            Cmd::Mute => self.clip_here(song, ctx.session).and_then(|id| edit::find_clip(song, id)).is_some_and(|(_, clip)| clip.muted),
            Cmd::WholeSong => self.before.is_some(),
            _ => false,
        }
    }

    fn menu_reply(&mut self, ctx: &mut Ctx, reply: Reply<Item>) {
        let in_group = matches!(&self.ask, Some(Ask::Menu(menus)) if menus.group.is_some());
        match reply {
            Reply::Chosen(Item::Cmd(cmd)) => {
                self.ask = None;
                self.run(ctx, cmd);
            }
            Reply::Chosen(Item::Group(group)) => {
                let items: Vec<_> =
                    TABLE.iter().filter(|entry| entry.group == group).map(|entry| self.item(ctx, entry.cmd)).collect();
                if let Some(Ask::Menu(menus)) = &mut self.ask {
                    menus.group = Some(Menu::new(items));
                }
            }
            Reply::Cancelled if in_group => {
                if let Some(Ask::Menu(menus)) = &mut self.ask {
                    menus.group = None;
                }
            }
            Reply::Cancelled => self.ask = None,
            _ => {}
        }
    }

    // Lists.

    fn choose(&mut self, title: &str, items: Vec<ListItem>, selected: usize, what: Pick) {
        let mut list = List::new(items);
        list.select(selected);
        self.ask = Some(Ask::Pick(Picker { title: title.to_owned(), list, what, cells: Cells::default() }));
    }

    pub(crate) fn ask_pattern(&mut self, ctx: &mut Ctx) {
        let song = ctx.ws.song();
        if song.patterns.is_empty() {
            return ctx.say("The song has no pattern yet; N makes one");
        }
        let items = pattern_items(song);
        let selected = ctx.session.pattern.and_then(|id| edit::pattern_number(song, id)).unwrap_or(0);
        self.choose("Pattern to put here", items, selected, Pick::Patterns(song.patterns.iter().map(|p| p.id).collect()));
    }

    pub(crate) fn ask_sample(&mut self, ctx: &mut Ctx) {
        let song = ctx.ws.song();
        if song.samples.is_empty() {
            return ctx.say("The song has no samples yet; I imports a sound file");
        }
        let long = |s: &hum_song::Sample| format!("{:.2} s", s.frames as f64 / f64::from(s.rate.max(1)));
        let items = song.samples.iter().map(|sample| ListItem::new(sample.name.clone(), long(sample))).collect();
        let selected = song.samples.iter().position(|sample| Some(sample.id) == ctx.session.sample).unwrap_or(0);
        self.choose("Sample to put here", items, selected, Pick::Samples(song.samples.iter().map(|s| s.id).collect()));
    }

    pub(crate) fn ask_machine(&mut self, ctx: &mut Ctx) {
        let song = ctx.ws.song();
        let (mut items, mut movers) = (Vec::new(), Vec::new());
        for machine in &song.machines {
            let count = machine.params.iter().filter(|param| param.automatable && !param.hidden).count();
            if count > 0 {
                items.push(ListItem::new(machine.name.clone(), format!("{count} parameters")));
                movers.push(Mover::Machine(machine.id));
            }
        }
        for cable in song.cables.iter().filter(|cable| matches!(cable.kind, CableKind::Audio { .. })) {
            items.push(ListItem::new(words::cable(song, cable), "cable gain"));
            movers.push(Mover::Cable(cable.id));
        }
        self.choose("Envelope for", items, 0, Pick::Movers(movers));
    }

    fn pick_reply(&mut self, ctx: &mut Ctx, reply: Reply<usize>) {
        if reply == Reply::Cancelled {
            self.ask = None;
        }
        let Reply::Chosen(index) = reply else { return };
        let Some(Ask::Pick(picker)) = self.ask.take() else { return };
        match picker.what {
            Pick::Patterns(ids) => self.place(ctx, ids[index]),
            Pick::Samples(ids) => self.place_sample(ctx, ids[index]),
            Pick::Movers(movers) => match movers[index] {
                Mover::Cable(id) => self.add_envelope(ctx, EnvTarget::CableGain(id)),
                Mover::Machine(id) => {
                    let song = ctx.ws.song().clone();
                    let Some(machine) = song.machine(id) else { return };
                    let params: Vec<_> = machine.params.iter().filter(|param| param.automatable && !param.hidden).collect();
                    let items = params.iter().map(|param| ListItem::new(param.name.clone(), param.module.clone())).collect();
                    let title = format!("Parameter of {}", machine.name);
                    self.choose(&title, items, 0, Pick::Params(id, params.iter().map(|param| param.id).collect()));
                }
            },
            Pick::Params(machine, ids) => self.add_envelope(ctx, EnvTarget::Param(ParamTarget { machine, param: ids[index] })),
        }
    }

    // Prompts.

    pub(crate) fn ask_lane_name(&mut self, ctx: &mut Ctx) {
        let Some(lane) = ctx.session.lane.and_then(|id| ctx.song().lane(id)) else { return ctx.say("There is no lane yet") };
        self.ask = Some(Ask::Text(TextPrompt::new("Rename lane", "Name of the lane", &lane.name), TextFor::Lane(lane.id)));
    }

    pub(crate) fn ask_marker(&mut self, ctx: &mut Ctx) {
        let song = ctx.ws.song();
        let step = self.step.beats(song);
        let there = song.markers.iter().find(|marker| self.in_cell(marker.at, ctx.session.beat, step));
        let (at, name) = there.map_or((ctx.session.beat, ""), |marker| (marker.at, marker.name.as_str()));
        let prompt = TextPrompt::new("Marker", &format!("Name of the marker at {}", words::place(song, at)), name);
        self.ask = Some(Ask::Text(prompt, TextFor::Marker(at)));
    }

    /// Asks for the value at the cursor. A key that was typed already is its first character.
    pub(crate) fn ask_value(&mut self, ctx: &mut Ctx, id: EnvelopeId, first: Option<char>) {
        let song = ctx.ws.song();
        let Some((_, envelope)) = edit::envelope(song, id) else { return };
        let at = self.point_here(ctx, id).map_or(ctx.session.beat, |index| envelope.points[index].at);
        let value = edit::value_at(&envelope.points, at).unwrap_or(0.5);
        let (range, now) = lines::typing(song, envelope.target, value);
        let (of, name) = words::target(song, envelope.target);
        let message = format!("{of}: {name} at {}\n{range}", words::place(song, at));
        let mut prompt = TextPrompt::new("Value", &message, &now);
        if let Some(first) = first {
            // The old value is selected, so the first character takes its place.
            prompt.key(&KeyEvent::typed(first), &mut self.clipboard);
        }
        self.ask = Some(Ask::Text(prompt, TextFor::Value(id, at)));
    }

    fn text_reply(&mut self, ctx: &mut Ctx, reply: Reply<String>) {
        if reply == Reply::Cancelled {
            self.ask = None;
        }
        let Reply::Chosen(text) = reply else { return };
        let Some(Ask::Text(_, what)) = self.ask.take() else { return };
        match what {
            TextFor::Lane(id) => {
                ctx.edit("Rename lane", |song| edit::lane(song, id).map(|lane| lane.name = text.trim().to_owned()));
            }
            TextFor::Marker(at) => {
                ctx.edit("Marker", |song| Ok(edit::set_marker(song, at, &text)));
            }
            TextFor::Value(id, at) => self.set_value(ctx, id, at, &text),
        }
    }

    pub(crate) fn draw_ask(&mut self, screen: &mut Screen, theme: &Theme, area: Cells) {
        match &mut self.ask {
            Some(Ask::Menu(menus)) => {
                let (col, row) = menus.at;
                menus.group.as_mut().unwrap_or(&mut menus.main).draw(screen, theme, col, row);
            }
            Some(Ask::Pick(picker)) => {
                let rows = (picker.list.items().len() as i32 + 4).clamp(8, area.rows - 4);
                picker.cells = area.centered(60, rows);
                screen.fill_rect(screen.area(), Color::BLACK.alpha(120));
                let inside = panel(screen, theme, picker.cells, &picker.title, true);
                let (list, foot) = inside.inset_xy(1, 0).split_bottom(2);
                picker.list.draw(screen, theme, list, true);
                let typed = picker.list.typed();
                let hint = match typed {
                    "" => "Type to find, Enter chooses, Esc goes back".into(),
                    typed => format!("Finding {typed}"),
                };
                screen.print(foot.col, foot.row + 1, &hint, theme.dim, theme.panel);
            }
            Some(Ask::Text(prompt, _)) => prompt.draw(screen, theme),
            Some(Ask::Details(details)) => details.draw(screen, theme, area),
            None => {}
        }
    }
}

/// The song's patterns as lines of a list: number and name, and how long they are.
pub fn pattern_items(song: &Song) -> Vec<ListItem> {
    let item = |(number, pattern): (usize, &std::sync::Arc<hum_song::Pattern>)| {
        let beats = f64::from(pattern.rows) / f64::from(song.lpb_of(pattern));
        ListItem::new(format!("{number:02X} {}", pattern.name), words::length(song, beats))
    };
    song.patterns.iter().enumerate().map(item).collect()
}
