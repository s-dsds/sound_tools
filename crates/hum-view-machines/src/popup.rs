//! What lies over the view until it is answered: the menu, a list to choose from, a line to type.

use crate::add::New;
use crate::commands::Cmd;
use crate::connect::Way;
use crate::inspector::{Field, Selected};
use crate::{graph, MachinesView, Zone};
use hum_screen::input::{Key, KeyEvent, Mods, MouseEvent};
use hum_screen::widgets::{List, ListItem, Menu, Reply, Tabs, TextPrompt};
use hum_screen::{Align, Border, Cells, Color, Screen, Theme};
use hum_song::{CableId, Machine, MachineId, Song};
use hum_ui::Ctx;

pub enum Popup {
    /// At a cell of the screen.
    Menu(Menu<Cmd>, (i32, i32)),
    /// How two machines shall be joined, where several ways are possible.
    Ways { menu: Menu<Way>, from: MachineId, to: MachineId, at: (i32, i32) },
    Choose(Box<Choose>),
    Type(TextPrompt, Typing),
}

/// What a typed text is for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Typing {
    Name(MachineId),
    Number(MachineId),
    /// A value of what is selected.
    Value(Field),
}

/// What a list is chosen from for, with what each of its items stands for.
pub enum For {
    Add { new: Vec<New>, into: Option<CableId> },
    Machine(Vec<MachineId>),
    Sound(MachineId),
    /// The knob a control cable starts at; then its target is asked.
    Knob { from: MachineId, to: MachineId, params: Vec<u32> },
    Target { from: MachineId, knob: u32, to: MachineId, params: Vec<u32> },
    /// Another knob or parameter for a cable that is there.
    CableKnob(CableId, Vec<u32>),
    CableTarget(CableId, Vec<u32>),
}

pub struct Choose {
    title: String,
    pub what: For,
    items: Vec<ListItem>,
    /// Names of groups, and the group of each item. The first tab shows all.
    tabs: Option<(Tabs, Vec<usize>)>,
    /// The items that are shown now.
    shown: Vec<usize>,
    list: List,
}

impl Choose {
    pub fn new(title: impl Into<String>, what: For, items: Vec<ListItem>) -> Self {
        let shown = (0..items.len()).collect();
        Self { title: title.into(), what, list: List::new(items.clone()), items, tabs: None, shown }
    }

    pub fn with_tabs(self, names: &[&str], groups: Vec<usize>) -> Self {
        let tabs = Tabs::new(std::iter::once("All").chain(names.iter().copied()));
        Self { tabs: Some((tabs, groups)), ..self }
    }

    pub fn select(&mut self, item: usize) {
        self.list.select(item);
    }

    /// Shows the items of the tab that is open.
    fn filter(&mut self) {
        let Some((tabs, groups)) = &self.tabs else { return };
        let open = tabs.selected();
        self.shown = (0..self.items.len()).filter(|i| open == 0 || groups[*i] == open - 1).collect();
        self.list = List::new(self.shown.iter().map(|i| self.items[*i].clone()));
    }

    /// Gives the number of the item among all.
    fn key(&mut self, event: &KeyEvent) -> Reply<usize> {
        if let Some((tabs, _)) = &mut self.tabs {
            if event.down && event.mods == Mods::NONE && matches!(event.key, Key::Left | Key::Right) {
                tabs.key(event);
                self.filter();
                return Reply::Used;
            }
        }
        let reply = self.list.key(event);
        self.reply(reply)
    }

    fn mouse(&mut self, event: &MouseEvent) -> Reply<usize> {
        if let Some((tabs, _)) = &mut self.tabs {
            if tabs.mouse(event).changed().is_some() {
                self.filter();
                return Reply::Used;
            }
        }
        let reply = self.list.mouse(event);
        self.reply(reply)
    }

    fn reply(&self, reply: Reply<usize>) -> Reply<usize> {
        match reply {
            Reply::Chosen(at) => self.shown.get(at).map_or(Reply::Used, |i| Reply::Chosen(*i)),
            Reply::Cancelled => Reply::Cancelled,
            _ => Reply::Used,
        }
    }

    fn draw(&mut self, screen: &mut Screen, theme: &Theme) {
        let all = screen.cells();
        let extra = if self.tabs.is_some() { 2 } else { 0 };
        let rows = (self.items.len() as i32).max(3) + 6 + extra;
        let cells = all.centered(68, rows.min(all.rows - (all.rows / 6).clamp(2, 8)));
        screen.fill_rect(screen.area(), Color::BLACK.alpha(120));
        screen.fill_cells(cells, ' ', theme.text, theme.panel);
        screen.frame(cells, Border::Double, Some(&self.title), theme.accent, theme.panel);
        let mut inside = cells.inset_xy(3, 2);
        if let Some((tabs, _)) = &mut self.tabs {
            let (top, rest) = inside.split_top(2);
            tabs.draw(screen, theme, top.line(0), false);
            inside = rest;
        }
        let (list, foot) = inside.split_bottom(2);
        self.list.draw(screen, theme, list, true);
        if self.items.is_empty() {
            screen.print_in(list.line(0), Align::Left, "There is nothing here to choose from.", theme.dim, theme.panel);
        }
        let foot = foot.line(1);
        match self.list.typed() {
            "" => screen.print_in(foot, Align::Left, "Type to find", theme.faint, theme.panel),
            typed => screen.print_in(foot, Align::Left, &format!("Find {typed}"), theme.accent, theme.panel),
        }
        let keys = if self.tabs.is_some() { "← → group   Enter chooses   Esc" } else { "Enter chooses   Esc" };
        screen.print_right(foot.right(), foot.row, keys, theme.dim, theme.panel);
    }
}

impl Popup {
    pub fn rename(machine: &Machine) -> Self {
        Popup::Type(TextPrompt::new("Rename", "The name on the box:", &machine.name), Typing::Name(machine.id))
    }

    pub fn number(machine: MachineId, number: u8) -> Self {
        let ask = "Patterns name the machine by this number, 01 to FF:";
        Popup::Type(TextPrompt::new("Instrument number", ask, &format!("{number:02X}")), Typing::Number(machine))
    }

    pub fn find(song: &Song) -> Self {
        let mut machines: Vec<&Machine> = song.machines.iter().map(|m| &**m).collect();
        machines.sort_by_key(|m| m.name.to_lowercase());
        let items = machines.iter().map(|m| ListItem::new(&*m.name, crate::text::kind(m))).collect();
        let ids = machines.iter().map(|m| m.id).collect();
        Popup::Choose(Box::new(Choose::new("Find a machine", For::Machine(ids), items)))
    }

    pub fn draw(&mut self, screen: &mut Screen, theme: &Theme) {
        match self {
            Popup::Menu(menu, at) => menu.draw(screen, theme, at.0, at.1),
            Popup::Ways { menu, at, .. } => menu.draw(screen, theme, at.0, at.1),
            Popup::Choose(choose) => choose.draw(screen, theme),
            Popup::Type(prompt, _) => prompt.draw(screen, theme),
        }
    }
}

pub enum Input<'a> {
    Key(&'a KeyEvent),
    Mouse(&'a MouseEvent),
}

impl MachinesView {
    /// Hands an event to what is open. False if nothing is.
    pub(crate) fn answer(&mut self, ctx: &mut Ctx, input: Input) -> bool {
        let Some(mut popup) = self.popup.take() else { return false };
        // An answer may open the next popup, so this one is put back only if it stays.
        let stays = match &mut popup {
            Popup::Menu(menu, _) => {
                let reply = match input {
                    // Enter is also the key of a command, and the menu would take it for that one.
                    Input::Key(event) if event.down && event.key == Key::Enter && event.mods == Mods::NONE => {
                        menu.selected().and_then(crate::commands::at_line).map_or(Reply::Used, Reply::Chosen)
                    }
                    Input::Key(event) => menu.key(event),
                    Input::Mouse(event) => menu.mouse(event),
                };
                if let Reply::Chosen(cmd) = reply {
                    self.run(ctx, cmd);
                }
                !matches!(reply, Reply::Chosen(_) | Reply::Cancelled)
            }
            Popup::Ways { menu, from, to, .. } => {
                let reply = match input {
                    Input::Key(event) => menu.key(event),
                    Input::Mouse(event) => menu.mouse(event),
                };
                if let Reply::Chosen(way) = reply {
                    self.connect_by(ctx, *from, *to, way);
                }
                !matches!(reply, Reply::Chosen(_) | Reply::Cancelled)
            }
            Popup::Choose(choose) => {
                let reply = match input {
                    Input::Key(event) => choose.key(event),
                    Input::Mouse(event) => choose.mouse(event),
                };
                if let Reply::Chosen(item) = reply {
                    self.chosen(ctx, &choose.what, item);
                }
                !matches!(reply, Reply::Chosen(_) | Reply::Cancelled)
            }
            Popup::Type(prompt, typing) => {
                let reply = match input {
                    Input::Key(event) => prompt.key(event, &mut self.clipboard),
                    Input::Mouse(event) => prompt.mouse(event),
                };
                match reply {
                    // A text that makes no sense leaves the prompt open, and says why.
                    Reply::Chosen(text) => match self.typed(ctx, *typing, text.trim()) {
                        Ok(()) => false,
                        Err(why) => {
                            ctx.say(why);
                            true
                        }
                    },
                    reply => reply != Reply::Cancelled,
                }
            }
        };
        if stays {
            self.popup = Some(popup);
        }
        true
    }

    fn chosen(&mut self, ctx: &mut Ctx, what: &For, item: usize) {
        match what {
            For::Add { new, into } => self.add(ctx, &new[item], *into),
            For::Machine(ids) => {
                self.select_machine(ctx, ids[item]);
                self.focus = Zone::Plane;
            }
            For::Sound(machine) => self.load_sound(ctx, *machine, item),
            For::Knob { from, to, params } => {
                self.popup = Some(crate::connect::target_chooser(ctx.song(), *from, params[item], *to));
            }
            For::Target { from, knob, to, params } => {
                self.make_cable(ctx, *from, *to, graph::plain_control(*knob, params[item]));
            }
            For::CableKnob(cable, params) => self.point_cable(ctx, *cable, Some(params[item]), None),
            For::CableTarget(cable, params) => self.point_cable(ctx, *cable, None, Some(params[item])),
        }
    }

    fn typed(&mut self, ctx: &mut Ctx, typing: Typing, text: &str) -> Result<(), String> {
        match typing {
            Typing::Name(id) => {
                if text.is_empty() {
                    return Err("a name needs letters".into());
                }
                ctx.ws.edit(&format!("Rename to {text}"), |song| {
                    let old = song.machine(id).ok_or("that machine is gone")?.name.clone();
                    song.rename_machine(id, text)?;
                    // An instrument that was named after its machine still is.
                    for instrument in song.instruments.iter_mut().filter(|i| i.machine == id && i.name == old) {
                        instrument.name = text.to_owned();
                    }
                    Ok(())
                })
            }
            Typing::Number(id) => {
                let number = u8::from_str_radix(text, 16).map_err(|_| format!("\"{text}\" is no number from 01 to FF"))?;
                ctx.ws.edit(&format!("Instrument number {number:02X}"), |song| graph::give_number(song, id, number))?;
                ctx.session.instrument = number;
                Ok(())
            }
            Typing::Value(field) => {
                let selected: Selected = self.selected(ctx);
                self.type_value(ctx, selected, field, text)
            }
        }
    }

    pub(crate) fn choose_sound(&mut self, ctx: &mut Ctx, machine: Option<&Machine>) {
        let Some(machine) = machine else { return };
        let sounds = ctx.link().sounds(machine.id);
        if sounds.is_empty() {
            return ctx.say(format!("{} brings no sounds", machine.name));
        }
        let items = sounds.iter().map(|(group, name)| ListItem::new(&**name, &**group)).collect();
        let mut choose = Choose::new(format!("A sound for {}", machine.name), For::Sound(machine.id), items);
        choose.select(self.panel.sound_of(machine.id).unwrap_or(0));
        self.popup = Some(Popup::Choose(Box::new(choose)));
    }

    /// A menu at a cell; `at` is in the font of the screen.
    pub(crate) fn open_menu(&mut self, ctx: &mut Ctx, at: Option<(i32, i32)>) {
        let song = ctx.song().clone();
        let selected = self.selected(ctx);
        let beside: Cells = match selected {
            Selected::Machine(id) => {
                let place = song.machine(id).map_or((0, 0), |m| m.place);
                let outline = self.plane.outline(place);
                let (col, row) = self.cell(outline.right(), outline.y);
                Cells::new(col + 2, row, 0, 0)
            }
            Selected::Cable(id) => {
                let wire = self.plane.wires(&song).into_iter().find(|w| w.id == id);
                let (x, y) = wire.map_or((0.0, 0.0), |w| w.arrow);
                let (col, row) = self.cell(x as i32, y as i32);
                Cells::new(col + 3, row, 0, 0)
            }
        };
        self.popup = Some(Popup::Menu(self.menu(&song, selected), at.unwrap_or((beside.col, beside.row))));
    }
}
