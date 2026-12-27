//! The setup screen: sound card, MIDI devices, the look, plugin folders and what was found in them.

mod draw;
#[cfg(test)]
mod tests;

use crate::commands::{self, command, Command, Popup, State};
use crate::files::browser::{Browser, Outcome, Purpose};
use crate::form::{choice, Field, Form, Line, Value};
use crate::Settings;
use hum_link::{Happened, PluginChoice, Source, Status};
use hum_screen::input::{Key, KeyEvent, Mods, MouseButton, MouseEvent, MouseKind};
use hum_screen::widgets::{List, ListItem, Reply, Toggle};
use hum_screen::{Cells, Font, Screen, Theme};
use hum_ui::{Action, Ctx, HelpLine, Look, View};
use std::path::PathBuf;

const RATES: [u32; 4] = [44_100, 48_000, 88_200, 96_000];
const BLOCKS: [u32; 6] = [64, 128, 256, 512, 1024, 2048];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Part {
    Rate,
    Block,
    Open,
    Theme,
    Scale,
    Font,
    Assistants,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Do {
    OpenClose,
    Refresh,
    Theme,
    Font,
    AddFolder,
    RemoveFolder,
    Scan,
}

const TABLE: &[Command<Do>] = &[
    command("Sound card", &["Ctrl+O"], "Open or close the sound card", Do::OpenClose),
    command("Sound card", &["Ctrl+D"], "Look for sound cards and MIDI devices again", Do::Refresh),
    command("Look", &["Ctrl+T"], "Amber or slate", Do::Theme),
    command("Look", &["Ctrl+F"], "Tall or square letters", Do::Font),
    command("Plugins", &["Insert"], "Add a folder to search for plugins", Do::AddFolder),
    command("Plugins", &["Delete"], "Take the folder off the list", Do::RemoveFolder),
    command("Plugins", &["Ctrl+R"], "Search for plugins again", Do::Scan),
];

/// The parts of the screen, in the order of Tab.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Zone {
    Cards,
    Sound,
    Midi,
    Look,
    Folders,
    Plugins,
}

const ZONES: [Zone; 6] = [Zone::Cards, Zone::Sound, Zone::Midi, Zone::Look, Zone::Folders, Zone::Plugins];

/// Sound card, MIDI devices, the look and plugin folders. Every change is written to the settings file at once;
/// a change of the look is also sent to the program as `Action::SetLook`.
pub struct SetupView {
    settings: Settings,
    /// Where the settings are written. Tests give a file of their own; the program gives [`Settings::path`].
    file: PathBuf,
    zone: Zone,
    /// The devices as (name, description), asked for when the screen comes up.
    cards: Vec<(String, String)>,
    card_list: List,
    sound: Form<Part>,
    sources: Vec<Source>,
    midi_list: List,
    look: Form<Part>,
    folder_list: List,
    plugins: Vec<PluginChoice>,
    plugin_list: List,
    /// A search was asked for; true once the screen has said so.
    scan: Option<bool>,
    status: Status,
    /// Choosing a folder to search.
    chooser: Option<Browser>,
    popup: Option<Popup<Do>>,
    clipboard: String,
    corner: (i32, i32),
}

impl SetupView {
    pub fn new(settings: Settings, file: PathBuf) -> Self {
        let names = |numbers: &[u32]| numbers.iter().map(u32::to_string).collect::<Vec<_>>();
        let tabs = |names: Vec<String>| choice(&names.iter().map(String::as_str).collect::<Vec<_>>());
        let themes = Theme::ALL.map(|theme| theme.name);
        let sound = Form::new(13, vec![
            Line::new(Part::Rate, "Rate", 31, tabs(names(&RATES))),
            Line::new(Part::Block, "Block", 36, tabs(names(&BLOCKS))),
            Line::new(Part::Open, "", 12, Field::Press(hum_screen::widgets::Button::new("Open"))),
        ]);
        let look = Form::new(13, vec![
            Line::new(Part::Theme, "Colours", 15, choice(&themes)),
            Line::new(Part::Scale, "Size", 15, choice(&["1", "2", "3"])),
            Line::new(Part::Font, "Letters", 15, choice(&["tall", "square"])),
            Line::new(Part::Assistants, "Assistants", 15, Field::Switch(Toggle::new("on", false))),
        ]);
        let empty = || List::new(Vec::<ListItem>::new());
        let mut view = Self {
            settings,
            file,
            zone: Zone::Cards,
            cards: Vec::new(),
            card_list: empty(),
            sound,
            sources: Vec::new(),
            midi_list: empty(),
            look,
            folder_list: empty(),
            plugins: Vec::new(),
            plugin_list: empty(),
            scan: None,
            status: Status::default(),
            chooser: None,
            popup: None,
            clipboard: String::new(),
            corner: (0, 0),
        };
        view.sound.line(Part::Rate).note = "Hz".into();
        view.look.line(Part::Scale).note = "window pixels to a pixel".into();
        view.look.line(Part::Assistants).note = "may work on the open song through the remote control".into();
        view
    }

    /// The settings as they are now.
    pub fn settings(&self) -> &Settings {
        &self.settings
    }

    /// Changes them from outside this screen (the program notes the songs opened lately) and writes the file.
    pub fn change(&mut self, change: impl FnOnce(&mut Settings)) -> std::io::Result<()> {
        change(&mut self.settings);
        self.settings.save(&self.file)
    }

    /// The same from inside, where there is a status line to complain to.
    fn keep(&mut self, ctx: &mut Ctx, change: impl FnOnce(&mut Settings)) {
        if let Err(why) = self.change(change) {
            ctx.say(format!("The settings could not be written to {}: {why}", self.file.display()));
        }
    }

    /// Asks the engine what there is.
    fn refresh(&mut self, ctx: &mut Ctx) {
        let link = ctx.link();
        (self.cards, self.sources, self.plugins) = (link.outputs(), link.sources(), link.plugins());
        self.plugins.sort_by_cached_key(|plugin| plugin.name.to_lowercase());
        self.status = link.status();
        let items = self.plugins.iter().map(|plugin| {
            let kind = if plugin.instrument { "instrument" } else { "effect" };
            ListItem::new(plugin.name.clone(), format!("{}  {kind:10}", plugin.vendor))
        });
        self.plugin_list.set_items(items.collect::<Vec<_>>());
        self.card_list.set_items(Vec::<ListItem>::new());
        self.show();
        let open = self.cards.iter().position(|(name, _)| *name == self.settings.output);
        self.card_list.select(open.filter(|_| self.status.running).map_or(0, |at| at + 1));
    }

    /// Brings lists and fields to what the settings and the engine say now.
    fn show(&mut self) {
        let mark = |on: bool, text: &str| format!("{} {text}", if on { '■' } else { '□' });
        let running = self.status.running;
        let mut cards = vec![ListItem::new(mark(!running, "none"), "")];
        cards.extend(self.cards.iter().map(|(name, words)| {
            let open = running && *name == self.settings.output;
            ListItem::new(mark(open, if words.is_empty() { name } else { words }), name.clone())
        }));
        update(&mut self.card_list, cards);
        let sources = self.sources.iter().map(|source| ListItem::from(mark(source.connected, &source.name)));
        update(&mut self.midi_list, sources.collect());
        let folders = self.settings.plugin_folders.iter().map(|folder| ListItem::from(folder.display().to_string()));
        update(&mut self.folder_list, folders.collect());

        let nearest = |numbers: &[u32], wanted: u32| (0..numbers.len()).min_by_key(|i| numbers[*i].abs_diff(wanted)).unwrap_or(0);
        let settings = &self.settings;
        self.sound.show(Part::Rate, Value::Choice(nearest(&RATES, settings.sample_rate)));
        self.sound.show(Part::Block, Value::Choice(nearest(&BLOCKS, settings.period_frames)));
        let block = f64::from(settings.period_frames) * 1000.0 / f64::from(settings.sample_rate.max(1));
        self.sound.line(Part::Block).note = format!("{block:.1} ms");
        self.sound.line(Part::Open).rename(if running { "Close" } else { "Open" });
        let theme = Theme::ALL.iter().position(|theme| theme.name == settings.theme).unwrap_or(0);
        self.look.show(Part::Theme, Value::Choice(theme));
        self.look.show(Part::Scale, Value::Choice(usize::from(settings.scale.clamp(1, 3)) - 1));
        self.look.show(Part::Font, Value::Choice(usize::from(!settings.tall_font)));
        self.look.show(Part::Assistants, Value::Switch(settings.assistants));
    }

    /// Opens a card, or with an empty name closes the one that is open.
    fn open_card(&mut self, ctx: &mut Ctx, name: &str) {
        let (rate, block) = (self.settings.sample_rate, self.settings.period_frames);
        match ctx.link().open_output(name, rate, block) {
            Ok(()) => {
                let words = self.cards.iter().find(|(card, words)| card == name && !words.is_empty()).map_or(name, |(_, words)| words);
                ctx.say(if name.is_empty() { "The sound card is closed".into() } else { format!("{words} is open at {rate} Hz") });
                self.keep(ctx, |settings| settings.output = name.to_owned());
            }
            Err(why) => ctx.say(why),
        }
        self.status = ctx.link().status();
        self.show();
    }

    /// The card the list is on; the first row is none.
    fn card(&self) -> String {
        let at = self.card_list.selected().unwrap_or(0);
        at.checked_sub(1).and_then(|at| self.cards.get(at)).map_or(String::new(), |(name, _)| name.clone())
    }

    fn open_close(&mut self, ctx: &mut Ctx) {
        if self.status.running {
            return self.open_card(ctx, "");
        }
        let wanted = match (self.card(), self.settings.output.clone()) {
            (card, output) if card.is_empty() && output.is_empty() => self.cards.first().map(|(name, _)| name.clone()),
            (card, output) => Some(if card.is_empty() { output } else { card }),
        };
        match wanted {
            Some(name) => self.open_card(ctx, &name),
            None => ctx.say("No sound card was found"),
        }
    }

    fn switch_source(&mut self, ctx: &mut Ctx, at: usize) {
        let Some(source) = self.sources.get(at).cloned() else {
            return;
        };
        let on = !source.connected;
        // The settings know them by name, so those of one name go together.
        for twin in self.sources.iter_mut().filter(|other| other.name == source.name) {
            ctx.link().connect_source(twin.id, on);
            twin.connected = on;
        }
        self.keep(ctx, |settings| {
            settings.midi_off.retain(|name| *name != source.name);
            if !on {
                settings.midi_off.push(source.name.clone());
            }
        });
        self.show();
    }

    fn take(&mut self, ctx: &mut Ctx, part: Part, value: Value) {
        match (part, value) {
            (Part::Open, Value::Pressed) => return self.open_close(ctx),
            (Part::Rate | Part::Block, Value::Choice(at)) => {
                self.keep(ctx, |settings| match part {
                    Part::Rate => settings.sample_rate = RATES[at],
                    _ => settings.period_frames = BLOCKS[at],
                });
                if self.status.running {
                    // An open card takes the change at once.
                    return self.open_card(ctx, &self.settings.output.clone());
                }
            }
            (Part::Theme | Part::Scale | Part::Font, Value::Choice(at)) => {
                self.keep(ctx, |settings| match part {
                    Part::Theme => settings.theme = Theme::ALL[at].name.into(),
                    Part::Scale => settings.scale = at as u8 + 1,
                    _ => settings.tall_font = at == 0,
                });
                ctx.act(Action::SetLook(self.look()));
            }
            (Part::Assistants, Value::Switch(on)) => self.keep(ctx, |settings| settings.assistants = on),
            _ => {}
        }
        self.show();
    }

    /// The look the settings ask for.
    fn look(&self) -> Look {
        let theme = Theme::by_name(&self.settings.theme).unwrap_or_default().name;
        let font = if self.settings.tall_font { Font::Tall } else { Font::Dense };
        Look { theme, scale: self.settings.scale, font }
    }

    fn run(&mut self, ctx: &mut Ctx, what: Do) {
        match what {
            Do::OpenClose => self.open_close(ctx),
            Do::Refresh => self.refresh(ctx),
            Do::Theme => {
                let at = Theme::ALL.iter().position(|theme| theme.name == self.settings.theme).unwrap_or(0);
                self.take(ctx, Part::Theme, Value::Choice((at + 1) % Theme::ALL.len()));
            }
            Do::Font => self.take(ctx, Part::Font, Value::Choice(usize::from(self.settings.tall_font))),
            Do::AddFolder => {
                let mut chooser = Browser::new();
                // Beside the last one, if there is one.
                let near = self.settings.plugin_folders.last().and_then(|folder| folder.parent());
                chooser.visit(Purpose::Folder, "A folder with plugins", near, "", None);
                self.chooser = Some(chooser);
            }
            Do::RemoveFolder => {
                let at = self.folder_list.selected().filter(|_| self.zone == Zone::Folders);
                match at.filter(|at| *at < self.settings.plugin_folders.len()) {
                    Some(at) => self.keep(ctx, |settings| _ = settings.plugin_folders.remove(at)),
                    None => ctx.say("Go to the list of folders first, on the one to take off"),
                }
                self.show();
            }
            Do::Scan => self.scan = Some(false),
        }
    }

    /// The search itself, once the screen has shown that it goes on: the engine does nothing else meanwhile.
    fn scan_now(&mut self, ctx: &mut Ctx) {
        self.scan = None;
        let found = ctx.link().rescan();
        ctx.say(match found {
            Ok(count) => format!("Found {}", crate::look::count(count, "plugin", "plugins")),
            Err(why) => why,
        });
        self.refresh(ctx);
    }

    fn chosen(&mut self, ctx: &mut Ctx, outcome: Option<Outcome>) {
        let Some(outcome) = outcome else {
            return;
        };
        self.chooser = None;
        if let Outcome::Chosen(folder, _) = outcome {
            self.zone = Zone::Folders;
            if !self.settings.plugin_folders.contains(&folder) {
                self.keep(ctx, |settings| settings.plugin_folders.push(folder));
                ctx.say("Ctrl+R searches it for plugins");
            }
            self.show();
            self.folder_list.select(usize::MAX);
        }
    }

    fn open_menu(&mut self, at: (i32, i32)) {
        let folders = self.zone == Zone::Folders && !self.settings.plugin_folders.is_empty();
        self.popup = Some(Popup::open(TABLE, at, |what| match what {
            Do::RemoveFolder if !folders => State::Off,
            Do::OpenClose if self.status.running => State::On,
            _ => State::Plain,
        }));
    }

    fn picked(&mut self, ctx: &mut Ctx, reply: Reply<Do>) {
        match reply {
            Reply::Chosen(what) => {
                self.popup = None;
                self.run(ctx, what);
            }
            Reply::Cancelled => self.popup = None,
            _ => {}
        }
    }

    /// Enter or the space bar on a row of a list.
    fn press(&mut self, ctx: &mut Ctx) {
        match self.zone {
            Zone::Cards => self.open_card(ctx, &self.card()),
            Zone::Midi => self.switch_source(ctx, self.midi_list.selected().unwrap_or(usize::MAX)),
            Zone::Folders if self.settings.plugin_folders.is_empty() => self.run(ctx, Do::AddFolder),
            _ => {}
        }
    }

    fn go(&mut self, zone: Zone, from_below: bool) {
        self.zone = zone;
        match zone {
            Zone::Sound => self.sound.enter(from_below),
            Zone::Look => self.look.enter(from_below),
            _ => {}
        }
    }

    /// The keys of the part one is in.
    fn part_key(&mut self, ctx: &mut Ctx, event: &KeyEvent) -> Reply<()> {
        let list = match self.zone {
            Zone::Cards => &mut self.card_list,
            Zone::Midi => &mut self.midi_list,
            Zone::Folders => &mut self.folder_list,
            Zone::Plugins => &mut self.plugin_list,
            Zone::Sound | Zone::Look => {
                let form = if self.zone == Zone::Sound { &mut self.sound } else { &mut self.look };
                return match form.key(event, &mut self.clipboard) {
                    Reply::Changed((part, value)) | Reply::Chosen((part, value)) => {
                        self.take(ctx, part, value);
                        Reply::Used
                    }
                    Reply::Ignored => Reply::Ignored,
                    Reply::Cancelled => Reply::Cancelled,
                    Reply::Used => Reply::Used,
                };
            }
        };
        match list.key(event) {
            Reply::Chosen(_) => self.press(ctx),
            Reply::Cancelled => return Reply::Cancelled,
            Reply::Ignored if event.key == Key::Space && event.mods.is_none() => self.press(ctx),
            Reply::Ignored => return Reply::Ignored,
            _ => {}
        }
        Reply::Used
    }

    fn walk(&mut self, event: &KeyEvent) -> bool {
        let at = ZONES.iter().position(|zone| *zone == self.zone).unwrap_or(0);
        let forward = match (event.key, event.mods) {
            (Key::Tab | Key::Down, Mods::NONE) => true,
            (Key::Tab, Mods::SHIFT) | (Key::Up, Mods::NONE) => false,
            // From side to side; the two sides are the first four parts and the last two.
            (Key::Right, Mods::NONE) if at < 4 => {
                self.go(Zone::Folders, false);
                return true;
            }
            (Key::Left, Mods::NONE) if at >= 4 => {
                self.go(Zone::Cards, false);
                return true;
            }
            _ => return false,
        };
        let to = if forward { at + 1 } else { at + ZONES.len() - 1 };
        self.go(ZONES[to % ZONES.len()], !forward);
        true
    }
}

/// Other words in the same rows: neither the row one is on nor a search is lost for them.
fn update(list: &mut List, items: Vec<ListItem>) {
    if list.items() != items {
        list.set_items(items);
    }
}

impl View for SetupView {
    fn title(&self) -> &'static str {
        "Setup"
    }

    fn draw(&mut self, ctx: &mut Ctx, screen: &mut Screen, area: Cells) {
        if self.scan == Some(true) {
            self.scan_now(ctx);
        }
        self.scan = self.scan.map(|_| true);
        if let Some(chooser) = &mut self.chooser {
            return chooser.draw(ctx, screen, area);
        }
        self.status = ctx.link().status();
        self.show();
        self.draw_parts(ctx, screen, area);
        if let Some(popup) = &mut self.popup {
            popup.draw(screen, ctx.theme);
        }
    }

    fn key(&mut self, ctx: &mut Ctx, event: &KeyEvent) -> bool {
        if let Some(chooser) = &mut self.chooser {
            let (used, outcome) = chooser.key(ctx, event);
            self.chosen(ctx, outcome);
            return used;
        }
        if let Some(popup) = &mut self.popup {
            let reply = popup.key(event);
            self.picked(ctx, reply);
            return true;
        }
        if !event.down {
            return false;
        }
        match self.part_key(ctx, event) {
            Reply::Cancelled => self.open_menu(self.corner),
            Reply::Ignored => {
                if self.walk(event) {
                    return true;
                }
                let Some(what) = commands::find(TABLE, event) else {
                    return false;
                };
                self.run(ctx, what);
            }
            _ => {}
        }
        true
    }

    fn mouse(&mut self, ctx: &mut Ctx, event: &MouseEvent, _area: Cells) -> bool {
        if let Some(chooser) = &mut self.chooser {
            let (used, outcome) = chooser.mouse(ctx, event);
            self.chosen(ctx, outcome);
            return used;
        }
        if let Some(popup) = &mut self.popup {
            let reply = popup.mouse(event);
            self.picked(ctx, reply);
            return true;
        }
        let press = event.kind == MouseKind::Down(MouseButton::Left);
        let right = commands::is_right_press(event);
        // The right button first takes the row it is on, as the left one does.
        let left = MouseEvent { kind: MouseKind::Down(MouseButton::Left), clicks: 1, ..*event };
        let to_lists = if right { &left } else { event };
        let mut used = right;
        let lists = [
            (Zone::Cards, &mut self.card_list),
            (Zone::Midi, &mut self.midi_list),
            (Zone::Folders, &mut self.folder_list),
            (Zone::Plugins, &mut self.plugin_list),
        ];
        let mut pressed = false;
        for (zone, list) in lists {
            let reply = list.mouse(to_lists);
            if reply.is_ignored() {
                continue;
            }
            used = true;
            if press || right {
                self.zone = zone;
            }
            // A device is switched by one click.
            pressed |= matches!(reply, Reply::Chosen(_)) && zone == Zone::Cards || press && zone == Zone::Midi;
        }
        if pressed {
            self.press(ctx);
        }
        if right {
            self.open_menu((event.x, event.y));
            return true;
        }
        let replies = [(Zone::Sound, self.sound.mouse(event)), (Zone::Look, self.look.mouse(event))];
        for (zone, reply) in replies {
            if reply.is_ignored() {
                continue;
            }
            if press {
                self.zone = zone;
            }
            if let Reply::Changed((part, value)) | Reply::Chosen((part, value)) = reply {
                self.take(ctx, part, value);
            }
            return true;
        }
        used
    }

    fn happened(&mut self, ctx: &mut Ctx, what: &Happened) {
        if *what == Happened::SourcesChanged {
            self.sources = ctx.link().sources();
            self.show();
        }
    }

    fn help(&self) -> Vec<HelpLine> {
        let mut help: Vec<HelpLine> = [
            ("Moving", "Tab  Shift+Tab", "The next, the previous part of the screen"),
            ("Moving", "Up  Down", "Move in a list, from field to field"),
            ("Moving", "letters", "Find a name in a list"),
            ("Moving", "Esc  right button", "Open the menu"),
            ("Changing", "Enter  Space", "Open the sound card, switch the MIDI device on or off"),
            ("Changing", "Left  Right", "Change the field one is on"),
        ]
        .map(|(group, keys, what)| HelpLine::new(group, keys, what))
        .into();
        help.extend(commands::help(TABLE));
        help
    }

    fn enter(&mut self, ctx: &mut Ctx) {
        self.refresh(ctx);
    }

    fn leave(&mut self, _ctx: &mut Ctx) {
        (self.popup, self.chooser) = (None, None);
    }

    fn captures_keys(&self) -> bool {
        self.popup.is_some() || self.chooser.as_ref().is_some_and(Browser::captures)
    }

    fn lively(&self, _ctx: &Ctx) -> bool {
        self.scan.is_some() || self.status.running || self.chooser.as_ref().is_some_and(Browser::is_busy)
    }
}
