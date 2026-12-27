//! Sending the sample through effects: those of the song as they are set there, and every other effect plugin with one
//! of its sounds; one, or several in a row.

use crate::{Last, Over, SamplesView};
use hum_screen::input::{Key, KeyEvent, Mods, MouseEvent, MouseKind};
use hum_screen::widgets::{panel, List, ListItem, Reply};
use hum_screen::{Align, Cells, Color, Screen, Theme};
use hum_song::{MachineId, MachineKind};
use hum_ui::{sounds_of, Ctx, Deed, Station, MOST_STATIONS};

/// How long what rings on is kept, in seconds.
const TAILS: [f64; 8] = [0.0, 0.5, 1.0, 2.0, 5.0, 10.0, 20.0, 30.0];
/// Long enough for most rooms; silence at the end is left out in any case.
const KEPT: usize = 5;
const COLS: i32 = 72;

enum Row {
    /// All that were taken so far, and no more.
    Chain,
    Machine(MachineId),
    /// The id and the name of a plugin.
    Plugin(String, String),
}

/// The sounds of one plugin; the first line is the plugin as it comes.
struct Sounds {
    id: String,
    name: String,
    /// Each as "Group/Name", and its name alone.
    sounds: Vec<(String, String)>,
    list: List,
}

/// The list that is open over the view.
pub(crate) struct Effects {
    rows: Vec<Row>,
    list: List,
    sounds: Option<Sounds>,
    /// What was taken so far, with its name.
    chain: Vec<(Station, String)>,
    tail: usize,
}

/// What an answer comes to.
enum Do {
    Stay,
    Close,
    /// Lists the sounds of the plugin in this row.
    Sounds(usize),
    Run(Vec<Station>),
}

impl Effects {
    fn new(ctx: &mut Ctx, tail: usize) -> Self {
        let effect = |machine: &hum_song::Machine| {
            matches!(machine.kind, MachineKind::Plugin(_)) && !machine.ports.audio_in.is_empty() && !machine.ports.audio_out.is_empty()
        };
        let mut plugins: Vec<_> = ctx.link().plugins().into_iter().filter(|plugin| !plugin.instrument).collect();
        plugins.sort_by_key(|plugin| plugin.name.to_lowercase());
        let mine = ctx.song().machines.iter().filter(|machine| effect(machine));
        let (mut rows, mut items) = (vec![Row::Chain], vec![ListItem::default()]);
        for machine in mine {
            rows.push(Row::Machine(machine.id));
            items.push(ListItem::new(machine.name.clone(), "in the song, as it is set"));
        }
        for plugin in plugins {
            items.push(ListItem::new(plugin.name.clone(), plugin.vendor));
            rows.push(Row::Plugin(plugin.id, plugin.name));
        }
        let mut effects = Self { rows, list: List::new(items), sounds: None, chain: Vec::new(), tail };
        effects.show();
        effects
    }

    /// What was taken so far.
    fn names(&self) -> String {
        self.chain.iter().map(|(_, name)| name.as_str()).collect::<Vec<_>>().join(" → ")
    }

    /// The first line stands for what was taken, once there is something.
    fn show(&mut self) {
        let names = self.names();
        let has_line = matches!(self.rows.first(), Some(Row::Chain));
        let mut items = self.list.items().to_vec();
        if has_line {
            items.remove(0);
            self.rows.remove(0);
        }
        if !names.is_empty() {
            self.rows.insert(0, Row::Chain);
            items.insert(0, ListItem::new(format!("Go: {names}"), ""));
        }
        self.list.set_items(items);
        self.list.select(0);
    }

    /// Takes one more effect. False if the row is full.
    fn take(&mut self, station: Station, name: String) -> bool {
        let fits = self.chain.len() < MOST_STATIONS;
        if fits {
            self.chain.push((station, name));
        }
        self.sounds = None;
        self.show();
        fits
    }

    fn station(&self, index: usize) -> Option<(Station, String)> {
        match &self.sounds {
            Some(sounds) => {
                let sound = index.checked_sub(1).and_then(|index| sounds.sounds.get(index));
                let name = sound.map_or(sounds.name.clone(), |(_, name)| format!("{} \"{name}\"", sounds.name));
                Some((Station::plugin(&sounds.id, sound.map(|(full, _)| full.as_str())), name))
            }
            None => match self.rows.get(index)? {
                Row::Machine(id) => Some((Station::Machine(*id), self.list.items()[index].text.clone())),
                _ => None,
            },
        }
    }

    /// Enter on a line, or a double click: goes, after a plugin was asked for its sound.
    fn chosen(&mut self, index: usize) -> Do {
        if self.sounds.is_none() {
            match self.rows.get(index) {
                Some(Row::Plugin(..)) => return Do::Sounds(index),
                Some(Row::Chain) => return Do::Run(self.chain.iter().map(|(station, _)| station.clone()).collect()),
                _ => {}
            }
        }
        let Some((station, _)) = self.station(index) else { return Do::Stay };
        Do::Run(self.chain.iter().map(|(station, _)| station.clone()).chain([station]).collect())
    }

    fn reply(&mut self, reply: Reply<usize>) -> Do {
        match reply {
            Reply::Chosen(index) => self.chosen(index),
            // Back from the sounds to the plugins.
            Reply::Cancelled if self.sounds.take().is_some() => Do::Stay,
            Reply::Cancelled => Do::Close,
            _ => Do::Stay,
        }
    }

    fn open_list(&mut self) -> &mut List {
        self.sounds.as_mut().map_or(&mut self.list, |sounds| &mut sounds.list)
    }

    fn key(&mut self, ctx: &mut Ctx, event: &KeyEvent) -> Do {
        let selected = self.open_list().selected();
        let is_finding = !self.open_list().typed().is_empty();
        match event.key {
            _ if event.mods != Mods::NONE || !event.down => {}
            Key::Right => self.tail = (self.tail + 1).min(TAILS.len() - 1),
            Key::Left => self.tail = self.tail.saturating_sub(1),
            Key::Insert => {
                let Some(index) = selected else { return Do::Stay };
                match self.station(index) {
                    Some((station, name)) => {
                        if !self.take(station, name) {
                            ctx.say(format!("At most {MOST_STATIONS} effects can stand in a row"));
                        }
                    }
                    None if matches!(self.rows.get(index), Some(Row::Plugin(..))) => return Do::Sounds(index),
                    None => {}
                }
                return Do::Stay;
            }
            Key::Backspace if !is_finding && self.sounds.is_none() => {
                self.chain.pop();
                self.show();
                return Do::Stay;
            }
            _ => {}
        }
        let reply = self.open_list().key(event);
        self.reply(reply)
    }

    fn mouse(&mut self, event: &MouseEvent) -> Do {
        match self.open_list().mouse(event) {
            Reply::Ignored if matches!(event.kind, MouseKind::Down(_)) => Do::Close,
            reply => self.reply(reply),
        }
    }

    pub(crate) fn draw(&mut self, s: &mut Screen, t: &Theme) {
        let names = self.names();
        let (title, chain) = match &self.sounds {
            Some(sounds) => (format!("A sound for {}", sounds.name), names.clone()),
            None => ("Process through effects".to_owned(), String::new()),
        };
        let all = s.cells();
        let rows = (self.open_list().items().len() as i32).clamp(3, (all.rows - 12).clamp(3, 24));
        let cells = all.centered(COLS.min(all.cols), rows + 6);
        s.fill_rect(s.area(), Color::BLACK.alpha(120));
        let inside = panel(s, t, cells, &title, true).inset_xy(1, 0);
        self.open_list().draw(s, t, Cells { rows, ..inside }, true);
        let find = self.open_list().typed().to_owned();
        let find = if find.is_empty() { "Type to find".to_owned() } else { format!("Find {find}") };
        s.print_in(inside.line(rows), Align::Right, &find, t.faint, t.panel);
        if !chain.is_empty() {
            s.print_in(inside.line(rows), Align::Left, &format!("After {chain}"), t.accent, t.panel);
        }
        let tail = inside.line(rows + 1);
        s.print(tail.col, tail.row, "What rings on", t.dim, t.panel);
        let words = match TAILS[self.tail] {
            0.0 => "is cut".to_owned(),
            most => format!("is kept until it is silent, {most} s at most"),
        };
        s.print(tail.col + 14, tail.row, &format!("← {words} →"), t.text, t.panel);
        let keys = match (self.sounds.is_some(), names.is_empty()) {
            (true, _) => "Enter goes   Insert takes it and asks for the next   Esc back",
            (false, true) => "Enter chooses   Insert takes several in a row   Esc leaves",
            (false, false) => "Enter goes   Insert one more   Backspace takes the last out   Esc leaves",
        };
        s.print_in(inside.line(rows + 3), Align::Left, keys, t.dim, t.panel);
    }
}

impl SamplesView {
    pub(crate) fn choose_effects(&mut self, ctx: &mut Ctx) {
        // The end of a loop and of a slice is a place in the music: nothing is hung behind it unasked.
        let to_the_end = self.place.selection().is_none_or(|range| range.end == self.frames);
        let is_cut_to_fit = self.sample.as_ref().is_some_and(|sample| sample.looping.is_some() || !sample.slices.is_empty());
        let effects = Effects::new(ctx, if to_the_end && is_cut_to_fit { 0 } else { KEPT });
        if effects.rows.is_empty() {
            return ctx.say("There is no effect: Hum has found no effect plugin, and the song has no effect machine");
        }
        self.over = Over::Effects(Box::new(effects));
    }

    pub(crate) fn effects_key(&mut self, ctx: &mut Ctx, event: &KeyEvent) {
        let Over::Effects(effects) = &mut self.over else { return };
        let what = effects.key(ctx, event);
        self.effects_do(ctx, what);
    }

    pub(crate) fn effects_mouse(&mut self, ctx: &mut Ctx, event: &MouseEvent) {
        let Over::Effects(effects) = &mut self.over else { return };
        let what = effects.mouse(event);
        self.effects_do(ctx, what);
    }

    fn effects_do(&mut self, ctx: &mut Ctx, what: Do) {
        let Over::Effects(effects) = &mut self.over else { return };
        match what {
            Do::Stay => {}
            Do::Close => self.over = Over::Nothing,
            Do::Sounds(index) => {
                let Some(Row::Plugin(id, name)) = effects.rows.get(index) else { return };
                let found = match sounds_of(ctx.ws, id) {
                    Ok(found) => found,
                    Err(why) => return ctx.say(why),
                };
                let items = found.iter().map(|(group, name)| ListItem::new(name.clone(), group.clone()));
                let list = List::new([ListItem::new("As it comes", "")].into_iter().chain(items));
                let full = |(group, name): (String, String)| (if group.is_empty() { name.clone() } else { format!("{group}/{name}") }, name);
                let sounds = found.into_iter().map(full).collect();
                effects.sounds = Some(Sounds { id: id.clone(), name: name.clone(), sounds, list });
            }
            Do::Run(chain) => {
                let tail = TAILS[effects.tail];
                self.over = Over::Nothing;
                self.through(ctx, chain, tail);
            }
        }
    }

    pub(crate) fn through(&mut self, ctx: &mut Ctx, chain: Vec<Station>, tail: f64) {
        let Some(sample) = self.shown else { return };
        let frames = self.place.selection().unwrap_or(0..self.frames);
        self.last = Some(Last::Through(chain.clone(), tail));
        ctx.perform(Deed::Through { sample, frames, chain, tail });
    }
}
