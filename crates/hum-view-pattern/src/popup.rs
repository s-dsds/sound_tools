//! What opens over the pattern: the menu, lists to choose from, and questions. While one is open it gets every key.

use crate::commands::{Command, GROUPS, TABLE};
use crate::feel::FeelBox;
use crate::parts::PartsBox;
use crate::playing::ahead;
use crate::shape::track_name;
use crate::PatternView;
use hum_screen::input::{Key, KeyEvent, Mods, MouseEvent, MouseKind};
use hum_screen::widgets::{panel, List, ListItem, Menu, MenuItem, Prompt, Reply, TextPrompt};
use hum_screen::{Color, Screen, Theme};
use hum_song::{MachineId, ParamTarget, Pattern, PatternId, Song};
use hum_ui::Ctx;

pub enum Popup {
    Menu(MenuBox),
    List(ListBox),
    Text(TextPrompt, TextAsk),
    Delete(Prompt, PatternId),
    Parts(PartsBox),
    Feel(FeelBox),
}

/// The groups of commands, and beside them the commands of the one that is open.
pub struct MenuBox {
    /// The cell to stand at. None: at the cursor.
    at: Option<(i32, i32)>,
    groups: Menu<usize>,
    open: Option<(usize, Menu<Command>)>,
}

pub struct ListBox {
    title: String,
    list: List,
    choices: Choices,
}

/// What each line of a list stands for.
enum Choices {
    Pattern(Vec<PatternId>),
    Beside(Vec<Option<PatternId>>),
    Instrument(Vec<u8>),
    TrackInstrument(Vec<u8>),
    NewTrack(Vec<u8>),
    Machine(Vec<MachineId>),
    Param(Vec<ParamTarget>),
}

/// What a typed answer is for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TextAsk {
    Row,
    Step,
    PatternName(PatternId),
    Rows,
    RowsPerBeat,
    TrackName(usize),
    Scale,
}

/// The columns that a menu takes, as the widget lays it out.
fn menu_cols(labels: usize, keys: usize) -> i32 {
    (2 + 3 + labels + if keys > 0 { 2 } else { 0 } + keys + 1) as i32
}

fn group_label(group: &str) -> String {
    let widest = GROUPS.iter().map(|group| group.chars().count()).max().unwrap_or(0);
    format!("{group:<widest$}  ▸")
}

/// The commands of a group as a menu, and how many columns it takes.
fn commands_of(group: &str, checked: impl Fn(Command) -> bool) -> (Menu<Command>, i32) {
    let mut seen = Vec::new();
    let mut items = Vec::new();
    let (mut labels, mut keys) = (0, 0);
    for line in TABLE.iter().filter(|line| line.group == group) {
        if seen.contains(&line.command) {
            continue;
        }
        seen.push(line.command);
        let shortcut = line.shortcut();
        labels = labels.max(line.label.chars().count());
        keys = keys.max(shortcut.to_string().chars().count());
        items.push(MenuItem::new(line.label, line.command).with_key(shortcut).checked(checked(line.command)));
    }
    (Menu::new(items), menu_cols(labels, keys))
}

impl Popup {
    pub fn menu(at: Option<(i32, i32)>) -> Self {
        let groups = GROUPS.iter().enumerate().map(|(i, group)| MenuItem::new(&group_label(group), i));
        Popup::Menu(MenuBox { at, groups: Menu::new(groups), open: None })
    }

    fn list(title: impl Into<String>, items: Vec<ListItem>, selected: usize, choices: Choices) -> Self {
        let mut list = List::new(items);
        list.select(selected);
        Popup::List(ListBox { title: title.into(), list, choices })
    }

    fn text(title: &str, message: &str, text: &str, ask: TextAsk) -> Self {
        Popup::Text(TextPrompt::new(title, message, text), ask)
    }
}

/// Enter and the like move in the menu even where they are the key of a command in it.
fn inside_menu(event: &KeyEvent) -> KeyEvent {
    let moves = matches!(event.key, Key::Enter | Key::Up | Key::Down | Key::Home | Key::End) && event.mods == Mods::NONE;
    if moves { event.clone().with(Mods::META) } else { event.clone() }
}

impl PatternView {
    pub(crate) fn popup_key(&mut self, ctx: &mut Ctx, event: &KeyEvent) {
        let Some(popup) = self.popup.take() else { return };
        match popup {
            Popup::Menu(menu) => self.menu_key(ctx, menu, event),
            Popup::List(list) if self.renders_from(ctx, &list, event) => self.popup = Some(Popup::List(list)),
            Popup::List(mut list) => match list.list.key(event) {
                Reply::Chosen(index) => self.chosen(ctx, list.choices, index),
                Reply::Cancelled => {}
                _ => self.popup = Some(Popup::List(list)),
            },
            Popup::Text(mut prompt, ask) => match prompt.key(event, &mut self.text) {
                Reply::Chosen(text) => self.answered(ctx, ask, &text),
                Reply::Cancelled => {}
                _ => self.popup = Some(Popup::Text(prompt, ask)),
            },
            Popup::Delete(mut prompt, id) => match prompt.key(event) {
                Reply::Chosen(0) => self.delete_pattern(ctx, id),
                Reply::Chosen(_) | Reply::Cancelled => {}
                _ => self.popup = Some(Popup::Delete(prompt, id)),
            },
            Popup::Parts(parts) => self.parts_key(ctx, parts, event),
            Popup::Feel(open) => self.feel_key(ctx, open, event),
        }
    }

    /// In the list of patterns the keys that render mean the marked one.
    fn renders_from(&mut self, ctx: &mut Ctx, list: &ListBox, event: &KeyEvent) -> bool {
        let Choices::Pattern(ids) = &list.choices else { return false };
        let to_file = match self.keys.find(event, self.cursor.stop) {
            Some(Command::Render) => false,
            Some(Command::RenderFile) => true,
            _ => return false,
        };
        if let Some(id) = list.list.selected().and_then(|index| ids.get(index)).copied().filter(|_| event.down) {
            self.render(ctx, id, to_file);
            // The question for the file is another screen: the list is there again after it.
            self.list_again = to_file.then_some(id);
        }
        true
    }

    pub(crate) fn popup_mouse(&mut self, ctx: &mut Ctx, event: &MouseEvent) {
        let Some(popup) = self.popup.take() else { return };
        match popup {
            Popup::Menu(menu) => self.menu_mouse(ctx, menu, event),
            Popup::List(mut list) => match list.list.mouse(event) {
                Reply::Chosen(index) => self.chosen(ctx, list.choices, index),
                // A click beside the list leaves it.
                Reply::Ignored if matches!(event.kind, MouseKind::Down(_)) => {}
                _ => self.popup = Some(Popup::List(list)),
            },
            Popup::Text(mut prompt, ask) => match prompt.mouse(event) {
                Reply::Chosen(text) => self.answered(ctx, ask, &text),
                Reply::Cancelled => {}
                _ => self.popup = Some(Popup::Text(prompt, ask)),
            },
            Popup::Delete(mut prompt, id) => match prompt.mouse(event) {
                Reply::Chosen(0) => self.delete_pattern(ctx, id),
                Reply::Chosen(_) => {}
                _ => self.popup = Some(Popup::Delete(prompt, id)),
            },
            Popup::Parts(parts) => self.parts_mouse(ctx, parts, event),
            Popup::Feel(open) => self.feel_mouse(ctx, open, event),
        }
    }

    fn open_group(&self, ctx: &Ctx, group: usize) -> Option<(usize, Menu<Command>)> {
        Some((group, commands_of(GROUPS[group], |command| self.is_on(ctx, command)).0))
    }

    fn menu_key(&mut self, ctx: &mut Ctx, mut menu: MenuBox, event: &KeyEvent) {
        let event = &inside_menu(event);
        if let Some((_, commands)) = &mut menu.open {
            match event.key {
                // Back to the groups.
                Key::Esc | Key::Left if event.mods == Mods::NONE => menu.open = None,
                _ => {
                    if let Reply::Chosen(command) = commands.key(event) {
                        return self.run(ctx, command);
                    }
                }
            }
        } else if let Some(command) = self.keys.find(event, self.cursor.stop).filter(|c| *c != Command::Menu && !event.mods.is_none()) {
            // Keys with Ctrl or Alt work here as they do without the menu.
            return self.run(ctx, command);
        } else {
            let chosen = if event.key == Key::Right { menu.groups.selected() } else { None };
            match menu.groups.key(event) {
                Reply::Chosen(group) => menu.open = self.open_group(ctx, group),
                Reply::Cancelled => return,
                _ => menu.open = chosen.and_then(|group| self.open_group(ctx, group)),
            }
        }
        self.popup = Some(Popup::Menu(menu));
    }

    fn menu_mouse(&mut self, ctx: &mut Ctx, mut menu: MenuBox, event: &MouseEvent) {
        let mut beside = matches!(event.kind, MouseKind::Down(_));
        if let Some((_, commands)) = &mut menu.open {
            match commands.mouse(event) {
                Reply::Chosen(command) => return self.run(ctx, command),
                Reply::Cancelled => {}
                _ => beside = false,
            }
        }
        let was = menu.groups.selected();
        match menu.groups.mouse(event) {
            Reply::Chosen(group) => {
                menu.open = self.open_group(ctx, group);
                beside = false;
            }
            Reply::Cancelled => {}
            _ => {
                beside = false;
                // Moving over the groups opens them once one is open.
                if menu.open.is_some() && menu.groups.selected() != was {
                    menu.open = menu.groups.selected().and_then(|group| self.open_group(ctx, group));
                }
            }
        }
        if !beside {
            self.popup = Some(Popup::Menu(menu));
        }
    }

    /// For the ticks in the menu.
    fn is_on(&self, ctx: &Ctx, command: Command) -> bool {
        let song = ctx.song();
        let pattern = ctx.session.pattern.and_then(|id| song.pattern(id));
        let track = pattern.and_then(|pattern| pattern.tracks.get(self.cursor.track));
        match command {
            Command::Record => ctx.session.record,
            Command::Follow => ctx.session.follow,
            Command::TakeInstrument => !self.keep_instrument,
            Command::SmallRows => self.small,
            Command::SideBySide => self.beside.is_some(),
            Command::MuteTrack => track.is_some_and(|track| track.muted),
            Command::Fold => track.is_some_and(|track| track.collapsed),
            Command::Graph => match pattern.and_then(|pattern| self.cursor.on(pattern)) {
                Some(hum_song::Column::Param(param)) => pattern.is_some_and(|p| self.graphs.contains(&(p.id, param.target))),
                _ => false,
            },
            _ => false,
        }
    }

    fn chosen(&mut self, ctx: &mut Ctx, choices: Choices, index: usize) {
        match choices {
            Choices::Pattern(ids) => self.show_pattern(ctx, ids.get(index).copied()),
            Choices::Beside(ids) => self.beside = ids.get(index).copied().flatten(),
            Choices::Instrument(numbers) => {
                let number = numbers.get(index).copied();
                number.into_iter().for_each(|number| self.choose_instrument(ctx, number));
            }
            Choices::TrackInstrument(numbers) => {
                let (track, number) = (self.cursor.track, numbers.get(index).copied().unwrap_or(0));
                self.change(ctx, "Instrument of the track", |pattern| match pattern.tracks.get_mut(track) {
                    Some(track) => Ok(track.instrument = number),
                    None => Err(hum_song::EditError::NoTrack(track)),
                });
                self.take_instrument(ctx);
            }
            Choices::NewTrack(numbers) => self.add_track(ctx, numbers.get(index).copied().unwrap_or(0)),
            Choices::Machine(ids) => {
                let song = ctx.song().clone();
                ids.get(index).into_iter().for_each(|id| self.ask_param(&song, *id));
            }
            Choices::Param(targets) => targets.get(index).into_iter().for_each(|target| self.add_param_column(ctx, *target)),
        }
    }

    fn answered(&mut self, ctx: &mut Ctx, ask: TextAsk, text: &str) {
        let name = text.trim();
        match ask {
            TextAsk::Row => self.go_to_row(ctx, name),
            TextAsk::Step => match name.parse::<u8>() {
                Ok(step) if step <= 64 => ctx.session.step = step,
                _ => ctx.say("The step is 0 to 64 rows"),
            },
            TextAsk::PatternName(id) => _ = self.reshape(ctx, "Rename pattern", |song| song.rename_pattern(id, name)),
            TextAsk::Rows => self.set_rows(ctx, name),
            TextAsk::RowsPerBeat => self.set_rows_per_beat(ctx, name),
            TextAsk::TrackName(track) => {
                self.change(ctx, "Rename track", |pattern| match pattern.tracks.get_mut(track) {
                    Some(track) => Ok(track.name = name.to_owned()),
                    None => Err(hum_song::EditError::NoTrack(track)),
                });
            }
            TextAsk::Scale => self.scale(ctx, name),
        }
    }

    fn go_to_row(&mut self, ctx: &mut Ctx, text: &str) {
        let Some((song, id)) = self.open(ctx) else { return };
        let rows = song.pattern(id).map_or(0, |pattern| pattern.rows);
        match u32::from_str_radix(text, 16).ok().filter(|row| *row < rows) {
            Some(row) => {
                self.cursor.row = row;
                self.moved(ctx, self.cursor);
            }
            None => ctx.say(format!("There is no row \"{text}\": they go from 00 to {:02X}", rows.saturating_sub(1))),
        }
    }

    // The questions.

    pub(crate) fn ask_row(&mut self, ctx: &Ctx) {
        let Some((song, id)) = self.open(ctx) else { return };
        let last = song.pattern(id).map_or(0, |pattern| pattern.rows.saturating_sub(1));
        let text = format!("{:02X}", self.cursor.row);
        self.popup = Some(Popup::text("Go to row", &format!("Its number, in hex: 00 to {last:02X}"), &text, TextAsk::Row));
    }

    pub(crate) fn ask_step(&mut self, ctx: &Ctx) {
        let text = ctx.session.step.to_string();
        self.popup = Some(Popup::text("Step", "Rows the cursor goes down after typing", &text, TextAsk::Step));
    }

    pub(crate) fn ask_scale(&mut self) {
        let message = "Percent of what they are. Two numbers make a fade: 100 0";
        self.popup = Some(Popup::text("Scale volumes", message, "100", TextAsk::Scale));
    }

    pub(crate) fn ask_pattern_name(&mut self, pattern: &Pattern) {
        self.popup = Some(Popup::text("Rename pattern", "Name of the pattern", &pattern.name, TextAsk::PatternName(pattern.id)));
    }

    pub(crate) fn ask_track_name(&mut self, pattern: &Pattern, track: usize) {
        let message = format!("Name of track {}", track + 1);
        self.popup = Some(Popup::text("Rename track", &message, &pattern.tracks[track].name, TextAsk::TrackName(track)));
    }

    pub(crate) fn ask_rows(&mut self, pattern: &Pattern) {
        let message = "Rows of the pattern. Cells beyond the end are lost";
        self.popup = Some(Popup::text("Number of rows", message, &pattern.rows.to_string(), TextAsk::Rows));
    }

    pub(crate) fn ask_rows_per_beat(&mut self, song: &Song, pattern: &Pattern) {
        let message = format!("Rows in a beat of this pattern. 0 takes the song's: {}", song.lpb);
        self.popup = Some(Popup::text("Rows per beat", &message, &pattern.lpb.to_string(), TextAsk::RowsPerBeat));
    }

    pub(crate) fn ask_delete(&mut self, song: &Song, id: PatternId, clips: usize) {
        let name = song.pattern(id).map_or("", |pattern| &pattern.name);
        let clips = if clips == 1 { "1 clip of the arrangement plays".to_owned() } else { format!("{clips} clips of the arrangement play") };
        let message = format!("{clips} \"{name}\" and would go with it.");
        self.popup = Some(Popup::Delete(Prompt::new("Delete pattern", &message, &["Delete", "Cancel"]), id));
    }

    pub(crate) fn ask_pattern(&mut self, ctx: &Ctx, marked: Option<PatternId>) {
        let song = ctx.song();
        let line = |(index, pattern): (usize, &std::sync::Arc<Pattern>)| {
            ListItem::new(format!("{index:02X}  {}", pattern.name), format!("{} rows", pattern.rows))
        };
        let items = song.patterns.iter().enumerate().map(line).collect();
        let at = song.patterns.iter().position(|pattern| Some(pattern.id) == marked).unwrap_or(0);
        let ids = song.patterns.iter().map(|pattern| pattern.id).collect();
        self.popup = Some(Popup::list("Patterns", items, at, Choices::Pattern(ids)));
    }

    /// First the patterns that are heard together with this one, then the others.
    pub(crate) fn ask_beside(&mut self, song: &Song, id: PatternId) {
        let others = song.patterns.iter().enumerate().filter(|(_, pattern)| pattern.id != id);
        let mut lines: Vec<_> = others.map(|(index, pattern)| (ahead(song, id, pattern.id).is_none(), index, pattern)).collect();
        lines.sort_by_key(|(apart, index, _)| (*apart, *index));
        let mut items = vec![ListItem::new("None", "")];
        let mut ids = vec![None];
        for (apart, index, pattern) in lines {
            items.push(ListItem::new(format!("{index:02X}  {}", pattern.name), if apart { "" } else { "plays with this one" }));
            ids.push(Some(pattern.id));
        }
        let at = ids.iter().position(|id| *id == self.beside).filter(|at| *at > 0).unwrap_or(1.min(ids.len() - 1));
        self.popup = Some(Popup::list("Side by side with", items, at, Choices::Beside(ids)));
    }

    fn instruments(song: &Song) -> (Vec<ListItem>, Vec<u8>) {
        let line = |instrument: &hum_song::Instrument| {
            let machine = song.machine(instrument.machine).map_or("", |machine| &machine.name);
            ListItem::new(format!("{:02X}  {}", instrument.number, track_name(song, instrument.number)), machine)
        };
        (song.instruments.iter().map(line).collect(), song.instruments.iter().map(|instrument| instrument.number).collect())
    }

    pub(crate) fn ask_instrument(&mut self, ctx: &mut Ctx) {
        let (items, numbers) = Self::instruments(ctx.song());
        if items.is_empty() {
            return ctx.say("The song has no instruments yet: machines are added with F4");
        }
        let at = numbers.iter().position(|number| *number == ctx.session.instrument).unwrap_or(0);
        self.popup = Some(Popup::list("Instrument", items, at, Choices::Instrument(numbers)));
    }

    fn none_or_instrument(song: &Song) -> (Vec<ListItem>, Vec<u8>) {
        let (mut items, mut numbers) = Self::instruments(song);
        items.insert(0, ListItem::new("--  No instrument", ""));
        numbers.insert(0, 0);
        (items, numbers)
    }

    pub(crate) fn ask_track_instrument(&mut self, song: &Song, now: u8) {
        let (items, numbers) = Self::none_or_instrument(song);
        let at = numbers.iter().position(|number| *number == now).unwrap_or(0);
        self.popup = Some(Popup::list("Instrument of the track", items, at, Choices::TrackInstrument(numbers)));
    }

    pub(crate) fn ask_new_track(&mut self, song: &Song) {
        let (items, numbers) = Self::none_or_instrument(song);
        // Another track for the instrument at hand is not what one asks for most: begin at the first.
        let at = 1.min(items.len() - 1);
        self.popup = Some(Popup::list("New track for", items, at, Choices::NewTrack(numbers)));
    }

    pub(crate) fn ask_machine(&mut self, song: &Song) {
        let machines = || song.machines.iter().filter(|machine| machine.params.iter().any(|param| param.automatable && !param.hidden));
        let line = |machine: &std::sync::Arc<hum_song::Machine>| {
            let count = machine.params.iter().filter(|param| param.automatable && !param.hidden).count();
            ListItem::new(machine.name.clone(), format!("{count} parameter{}", if count == 1 { "" } else { "s" }))
        };
        let ids: Vec<_> = machines().map(|machine| machine.id).collect();
        // The machine that this track plays is the likeliest.
        let at = self.pattern.and_then(|id| song.pattern(id)).and_then(|pattern| pattern.tracks.get(self.cursor.track));
        let at = at.and_then(|track| song.instrument(track.instrument)).and_then(|i| ids.iter().position(|id| *id == i.machine));
        let items = machines().map(line).collect();
        self.popup = Some(Popup::list("A column for a parameter of", items, at.unwrap_or(0), Choices::Machine(ids)));
    }

    fn ask_param(&mut self, song: &Song, id: MachineId) {
        let Some(machine) = song.machine(id) else { return };
        let params = || machine.params.iter().filter(|param| param.automatable && !param.hidden);
        let items = params().map(|param| ListItem::new(param.name.clone(), param.module.clone())).collect();
        let targets = params().map(|param| ParamTarget { machine: id, param: param.id }).collect();
        self.popup = Some(Popup::list(format!("Parameter of {}", machine.name), items, 0, Choices::Param(targets)));
    }

    /// `cursor`: the cell the cursor is drawn in, for the menu.
    pub(crate) fn draw_popup(&mut self, ctx: &mut Ctx, screen: &mut Screen, cursor: (i32, i32)) {
        let theme = ctx.theme;
        match &mut self.popup {
            None => {}
            Some(Popup::Menu(menu)) => menu.draw(screen, theme, cursor),
            Some(Popup::List(list)) => list.draw(screen, theme),
            Some(Popup::Text(prompt, _)) => prompt.draw(screen, theme),
            Some(Popup::Delete(prompt, _)) => prompt.draw(screen, theme),
            Some(Popup::Parts(_)) => self.draw_parts(ctx, screen),
            Some(Popup::Feel(_)) => self.draw_feel(ctx, screen),
        }
    }
}

impl MenuBox {
    fn draw(&mut self, screen: &mut Screen, theme: &Theme, cursor: (i32, i32)) {
        let width = menu_cols(group_label("").chars().count(), 0);
        let (col, row) = self.at.unwrap_or((cursor.0 + 4, cursor.1 + 1));
        let seen = screen.clip_cells();
        let col = col.min(screen.cols() - width).max(0);
        let row = row.min(seen.bottom() - GROUPS.len() as i32 - 2).max(seen.row);
        self.groups.draw(screen, theme, col, row);
        if let Some((group, commands)) = &mut self.open {
            let sub = commands_of(GROUPS[*group], |_| false).1;
            let right = col + width;
            let col = if right + sub <= screen.cols() { right } else { (col - sub).max(0) };
            commands.draw(screen, theme, col, row + *group as i32);
        }
    }
}

impl ListBox {
    fn draw(&mut self, screen: &mut Screen, theme: &Theme) {
        screen.fill_rect(screen.area(), Color::BLACK.alpha(120));
        let rows = (self.list.items().len() as i32).clamp(1, (screen.rows() - 10).max(1));
        let renders = i32::from(matches!(self.choices, Choices::Pattern(_)));
        let cells = screen.cells().centered(64, rows + renders + 6);
        let inside = panel(screen, theme, cells, &self.title, true).inset_xy(2, 1);
        let (inside, below) = inside.split_bottom(renders);
        if renders > 0 {
            let keys = "Render: Ctrl+R to a sample, Ctrl+Shift+R to a file";
            screen.print_in(below, hum_screen::Align::Left, keys, theme.dim, theme.panel);
        }
        let (list, hint) = inside.split_bottom(1);
        self.list.draw(screen, theme, list.split_bottom(1).0, true);
        let typed = self.list.typed();
        let hint_text = if typed.is_empty() { "Type to find, Enter takes, Esc leaves".to_owned() } else { format!("Find: {typed}") };
        screen.print_in(hint, hum_screen::Align::Left, &hint_text, theme.dim, theme.panel);
    }
}
