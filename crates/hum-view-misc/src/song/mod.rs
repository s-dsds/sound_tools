//! The song screen: what the song is called, how its time runs, what is in it, and its instruments.

mod area;

use crate::commands::{self, command, Command, Popup, State};
use crate::form::{Field, Form, Line, Value};
use crate::instruments::roster::{self, Roster, Used};
use crate::look::{self, count, part};
use area::TextArea;
use hum_screen::input::{Key, KeyEvent, Mods, MouseButton, MouseEvent, MouseKind};
use hum_screen::widgets::{NumberField, Reply, TextField, Toggle};
use hum_screen::{Cells, Screen, Theme};
use hum_song::{ParamTarget, Song, MASTER_TEMPO};
use hum_ui::{Ctx, HelpLine, View};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Part {
    Title,
    Author,
    Tempo,
    RowsPerBeat,
    TicksPerRow,
    BeatsPerBar,
    Loop,
    LoopStart,
    LoopEnd,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Do {
    LoopOn,
    LoopSong,
    Message,
    List(roster::Do),
}

const OWN: &[Command<Do>] = &[
    command("Song", &["Alt+L"], "Play the loop round and round", Do::LoopOn),
    command("Song", &["Alt+W"], "Loop the whole song", Do::LoopSong),
    command("Song", &["Alt+M"], "Write the message", Do::Message),
];

/// The screen's own commands, then those of the instrument list.
fn table() -> Vec<Command<Do>> {
    let list = roster::TABLE.iter().map(|c| Command { group: c.group, keys: c.keys, what: c.what, id: Do::List(c.id) });
    OWN.iter().copied().chain(list).collect()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Zone {
    Fields,
    Message,
    Instruments,
}

/// The song's own settings.
pub struct SongView {
    form: Form<Part>,
    message: TextArea,
    roster: Roster,
    zone: Zone,
    popup: Option<Popup<Do>>,
    clipboard: String,
    corner: (i32, i32),
}

impl Default for SongView {
    fn default() -> Self {
        let text = || Field::Text(TextField::default().with_limit(200));
        let number = |min, max| Field::Number(NumberField::new(min, min, max));
        let beats = || Field::Number(NumberField::new(0.0, 0.0, 1e6).with_decimals(2));
        let form = Form::new(16, vec![
            Line::new(Part::Title, "Title", 48, text()),
            Line::new(Part::Author, "Author", 48, text()),
            Line::new(Part::Tempo, "Tempo", 12, Field::Number(NumberField::new(125.0, 20.0, 999.0).with_decimals(2))),
            Line::new(Part::RowsPerBeat, "Rows per beat", 12, number(1.0, 64.0)),
            Line::new(Part::TicksPerRow, "Ticks per row", 12, number(1.0, 64.0)),
            Line::new(Part::BeatsPerBar, "Beats per bar", 12, number(1.0, 32.0)),
            Line::new(Part::Loop, "Loop", 12, Field::Switch(Toggle::new("on", false))),
            Line::new(Part::LoopStart, "Loop from beat", 12, beats()),
            Line::new(Part::LoopEnd, "Loop to beat", 12, beats()),
        ]);
        Self {
            form,
            message: TextArea::new(),
            roster: Roster::new(),
            zone: Zone::Fields,
            popup: None,
            clipboard: String::new(),
            corner: (0, 0),
        }
    }
}

impl SongView {
    pub fn new() -> Self {
        Self::default()
    }

    /// Brings the fields to what the song says now.
    fn show(&mut self, song: &Song) {
        let form = &mut self.form;
        form.show(Part::Title, Value::Text(song.title.clone()));
        form.show(Part::Author, Value::Text(song.author.clone()));
        form.show(Part::Tempo, Value::Number(song.tempo()));
        form.show(Part::RowsPerBeat, Value::Number(song.lpb.into()));
        form.show(Part::TicksPerRow, Value::Number(song.tpl.into()));
        form.show(Part::BeatsPerBar, Value::Number(song.beats_per_bar.into()));
        form.show(Part::Loop, Value::Switch(song.loop_on));
        form.show(Part::LoopStart, Value::Number(song.loop_start));
        form.show(Part::LoopEnd, Value::Number(song.loop_end));
        let row = 60.0 / song.tempo().max(1.0) / f64::from(song.lpb.max(1));
        form.line(Part::Tempo).note = "quarter notes a minute".into();
        form.line(Part::RowsPerBeat).note = format!("a row takes {:.1} ms", row * 1000.0);
        form.line(Part::TicksPerRow).note = format!("a tick takes {:.1} ms", row * 1000.0 / f64::from(song.tpl.max(1)));
        form.line(Part::RowsPerBeat).short = format!("{:.1} ms", row * 1000.0);
        form.line(Part::TicksPerRow).short = format!("{:.1} ms", row * 1000.0 / f64::from(song.tpl.max(1)));
        for (part, beat) in [(Part::LoopStart, song.loop_start), (Part::LoopEnd, song.loop_end)] {
            form.line(part).note = place(song, beat);
        }
        self.message.show(&song.message);
    }

    fn change(&mut self, ctx: &mut Ctx, part: Part, value: Value) {
        match (part, value) {
            (Part::Title, Value::Text(text)) if text != ctx.song().title => {
                ctx.edit_more("Song title", |song| Ok(song.title = text));
            }
            (Part::Author, Value::Text(text)) if text != ctx.song().author => {
                ctx.edit_more("Author", |song| Ok(song.author = text));
            }
            (Part::Tempo, Value::Number(tempo)) if tempo != ctx.song().tempo() => {
                ctx.edit_more("Tempo", |song| {
                    let target = ParamTarget { machine: song.master_id(), param: MASTER_TEMPO };
                    song.set_param(target, tempo).map_err(|e| e.to_string())
                });
            }
            (Part::RowsPerBeat, Value::Number(rows)) if rows as u8 != ctx.song().lpb => {
                ctx.edit_more("Rows per beat", |song| Ok(song.lpb = rows as u8));
            }
            (Part::TicksPerRow, Value::Number(ticks)) if ticks as u8 != ctx.song().tpl => {
                ctx.edit_more("Ticks per row", |song| Ok(song.tpl = ticks as u8));
            }
            (Part::BeatsPerBar, Value::Number(beats)) if beats as u8 != ctx.song().beats_per_bar => {
                ctx.edit_more("Beats per bar", |song| Ok(song.beats_per_bar = beats as u8));
            }
            (Part::Loop, Value::Switch(on)) if on != ctx.song().loop_on => {
                ctx.edit(if on { "Loop on" } else { "Loop off" }, |song| Ok(song.loop_on = on));
            }
            (Part::LoopStart, Value::Number(at)) if at != ctx.song().loop_start => {
                // The end stays behind the start: the loop moves on as a whole if it has to.
                ctx.edit_more("Loop start", |song| {
                    let length = (song.loop_end - song.loop_start).max(1.0);
                    if at >= song.loop_end {
                        song.loop_end = at + length;
                    }
                    Ok(song.loop_start = at)
                });
            }
            (Part::LoopEnd, Value::Number(at)) if at != ctx.song().loop_end => {
                ctx.edit_more("Loop end", |song| {
                    if at <= song.loop_start {
                        return Err(format!("The loop ends after its start, beat {}", song.loop_start));
                    }
                    Ok(song.loop_end = at)
                });
            }
            _ => {}
        }
    }

    fn take(&mut self, ctx: &mut Ctx, reply: Reply<(Part, Value)>) {
        if let Reply::Changed((part, value)) | Reply::Chosen((part, value)) = reply {
            self.change(ctx, part, value);
        }
        self.show(&ctx.song().clone());
    }

    fn write_message(&mut self, ctx: &mut Ctx) {
        let text = self.message.text();
        ctx.edit_more("Message", |song| Ok(song.message = text));
    }

    fn go(&mut self, ctx: &mut Ctx, zone: Zone) {
        if self.zone == zone {
            return;
        }
        if let Some((part, value)) = self.form.leave() {
            self.change(ctx, part, value);
        }
        if self.zone == Zone::Instruments {
            self.roster.leave(ctx);
        }
        self.zone = zone;
    }

    fn open_menu(&mut self, ctx: &Ctx, at: (i32, i32)) {
        let state = |what: Do| match what {
            Do::LoopOn if ctx.song().loop_on => State::On,
            Do::LoopSong if ctx.song().length() <= 0.0 => State::Off,
            Do::List(what) => Roster::state(ctx, what),
            _ => State::Plain,
        };
        self.popup = Some(Popup::open(&table(), at, state));
    }

    fn run(&mut self, ctx: &mut Ctx, what: Do) {
        match what {
            Do::LoopOn => {
                let on = !ctx.song().loop_on;
                self.change(ctx, Part::Loop, Value::Switch(on));
            }
            Do::LoopSong => {
                let bar = f64::from(ctx.song().beats_per_bar.max(1));
                let end = (ctx.song().length() / bar).ceil() * bar;
                if end > 0.0 {
                    ctx.edit("Loop the song", |song| {
                        (song.loop_on, song.loop_start, song.loop_end) = (true, 0.0, end);
                        Ok(())
                    });
                }
            }
            Do::Message => self.go(ctx, Zone::Message),
            Do::List(what) => {
                self.go(ctx, Zone::Instruments);
                self.roster.run(ctx, what);
            }
        }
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

    /// Tab, and the arrows at the ends of a part, go on to the next.
    fn walk(&mut self, ctx: &mut Ctx, event: &KeyEvent) -> bool {
        let to = match (event.key, event.mods, self.zone) {
            (Key::Tab | Key::Down, Mods::NONE, Zone::Fields) => Zone::Message,
            (Key::Tab, Mods::NONE, Zone::Message) => Zone::Instruments,
            (Key::Tab, Mods::NONE, Zone::Instruments) => Zone::Fields,
            (Key::Tab, Mods::SHIFT, Zone::Fields) => Zone::Instruments,
            (Key::Tab, Mods::SHIFT, Zone::Instruments) => Zone::Message,
            (Key::Tab, Mods::SHIFT, Zone::Message) | (Key::Up, Mods::NONE, Zone::Message) => Zone::Fields,
            _ => return false,
        };
        self.form.enter(event.mods.shift || event.key == Key::Up);
        self.go(ctx, to);
        true
    }
}

/// A beat as bar and beat, both from 1.
fn place(song: &Song, beat: f64) -> String {
    let bar = f64::from(song.beats_per_bar.max(1));
    let in_bar = beat.rem_euclid(bar) + 1.0;
    let whole = (in_bar - in_bar.round()).abs() < 1e-6;
    let in_bar = if whole { format!("{in_bar:.0}") } else { format!("{in_bar:.2}") };
    format!("bar {}, beat {in_bar}", (beat / bar).floor() as i64 + 1)
}

/// The rows that the counts take, with one free below the list above them.
const COUNTS: i32 = 7;

/// How long the song is and how much of everything it has.
fn draw_counts(song: &Song, screen: &mut Screen, theme: &Theme, cells: Cells) {
    let inside = part(screen, theme, cells, "Contents", "", false).inset_xy(1, 0);
    let beats = song.length();
    let bars = beats / f64::from(song.beats_per_bar.max(1));
    let wide = if inside.cols < 44 { 12 } else { 16 };
    let length = if beats > 0.0 {
        let time = look::length(song.seconds_between(0.0, beats));
        let bars = if (bars - bars.round()).abs() < 1e-6 { format!("{bars:.0}") } else { format!("{bars:.2}") };
        let all = format!("{bars} bars   {beats} beats   {time}");
        if all.chars().count() as i32 <= inside.cols - wide { all } else { format!("{bars} bars   {time}") }
    } else if inside.cols - wide < 23 {
        "nothing yet".to_owned()
    } else {
        "nothing is arranged yet".to_owned()
    };
    let clips: usize = song.lanes.iter().map(|lane| lane.clips.len()).sum();
    let lines = [
        ("Length", length),
        ("Machines", format!("{}   {}", song.machines.len(), count(song.cables.len(), "cable", "cables"))),
        ("Patterns", song.patterns.len().to_string()),
        ("Arrangement", format!("{}   {}", count(song.lanes.len(), "lane", "lanes"), count(clips, "clip", "clips"))),
        ("Samples", song.samples.len().to_string()),
    ];
    for (row, (label, value)) in (0..inside.rows).zip(&lines) {
        let (left, right) = inside.line(row).split_left(wide);
        look::label(screen, theme, left, label);
        let value = if value.chars().count() as i32 <= right.cols { value.clone() } else { value.replace("   ", " ") };
        screen.print(right.col, right.row, &look::fit(&value, right.cols), theme.text, theme.panel);
    }
}

impl View for SongView {
    fn title(&self) -> &'static str {
        "Song"
    }

    fn draw(&mut self, ctx: &mut Ctx, screen: &mut Screen, area: Cells) {
        let song = ctx.song().clone();
        let theme = ctx.theme;
        self.show(&song);
        let (body, hint) = area.split_bottom(1);
        let (left, list) = body.split_left((area.cols / 2).min(80));
        let left = Cells { cols: left.cols - 1, ..left };

        // The fields come first; where there is no room for the counts under them, they go under the instruments.
        let fields_rows = self.form.rows() + 2;
        let (fields, rest) = left.split_top(fields_rows);
        let below = rest.rows >= 14;
        let (message, counts) = rest.split_bottom(if below { COUNTS } else { 0 });
        let (list, beside) = list.split_bottom(if !below && list.rows >= COUNTS + 5 { COUNTS } else { 0 });
        let active = self.zone == Zone::Fields;
        let file = ctx.ws.path.as_ref().map_or("not saved yet".into(), |path| path.display().to_string());
        let inside = part(screen, theme, fields, "Song", &look::fit_end(&file, fields.cols - 9), active).inset_xy(1, 0);
        self.form.draw(screen, theme, Cells { rows: inside.rows.min(self.form.rows()), ..inside }, active);
        let active = self.zone == Zone::Message;
        let inside = part(screen, theme, message, "Message", "goes with the song", active).inset_xy(1, 0);
        self.message.draw(screen, theme, Cells { rows: inside.rows - i32::from(!counts.is_empty()), ..inside }, active);
        if !counts.is_empty() {
            draw_counts(&song, screen, theme, counts);
        }
        self.roster.draw(ctx, screen, list, self.zone == Zone::Instruments);
        if !beside.is_empty() {
            draw_counts(&song, screen, theme, beside);
        }

        let words: &[(&str, &str)] = match self.zone {
            Zone::Fields => &[("Up Down", "field"), ("Left Right", "change"), ("Tab", "next"), ("Esc", "all commands")],
            Zone::Message => &[("Enter", "new line"), ("Tab", "instruments"), ("Esc", "all commands")],
            Zone::Instruments => {
                &[("piano keys", "play"), ("Enter", "window"), ("Insert", "add"), ("Ctrl+R", "rename"), ("Esc", "all commands")]
            }
        };
        look::hints(screen, theme, hint, words);
        let corner = match self.zone {
            Zone::Instruments => Cells::new(list.col + 6, list.row + 3, 1, 1),
            _ => Cells::new(left.col + 16, left.row + 3, 1, 1),
        };
        self.corner = (screen.rect_of(corner).x, screen.rect_of(corner).y);
        self.roster.draw_asking(screen, theme, area);
        if let Some(popup) = &mut self.popup {
            popup.draw(screen, theme);
        }
    }

    fn key(&mut self, ctx: &mut Ctx, event: &KeyEvent) -> bool {
        if let Some(popup) = &mut self.popup {
            let reply = popup.key(event);
            self.picked(ctx, reply);
            return true;
        }
        if self.roster.captures() || self.zone == Zone::Instruments || !event.down {
            match self.roster.key(ctx, event) {
                Used::Yes => return true,
                Used::No if !event.down => return false,
                Used::No => {}
                Used::Menu => {
                    self.open_menu(ctx, self.corner);
                    return true;
                }
            }
        }
        match self.zone {
            Zone::Fields => match self.form.key(event, &mut self.clipboard) {
                Reply::Ignored => {}
                Reply::Cancelled => {
                    self.open_menu(ctx, self.corner);
                    return true;
                }
                reply => {
                    self.take(ctx, reply);
                    return true;
                }
            },
            Zone::Message => match self.message.key(event, &mut self.clipboard) {
                Reply::Ignored => {}
                Reply::Cancelled => {
                    self.open_menu(ctx, self.corner);
                    return true;
                }
                Reply::Changed(()) => {
                    self.write_message(ctx);
                    return true;
                }
                _ => return true,
            },
            Zone::Instruments => {}
        }
        if self.walk(ctx, event) {
            return true;
        }
        // The list's keys are the list's own: here only what the menu shows for the whole screen.
        let Some(what) = commands::find(OWN, event) else {
            return false;
        };
        self.run(ctx, what);
        true
    }

    fn mouse(&mut self, ctx: &mut Ctx, event: &MouseEvent, _area: Cells) -> bool {
        if let Some(popup) = &mut self.popup {
            let reply = popup.mouse(event);
            self.picked(ctx, reply);
            return true;
        }
        let asking = self.roster.captures();
        let press = event.kind == MouseKind::Down(MouseButton::Left);
        match self.roster.mouse(ctx, event) {
            _ if asking => return true,
            Used::No => {}
            used => {
                if press || used == Used::Menu {
                    self.go(ctx, Zone::Instruments);
                }
                if used == Used::Menu {
                    self.open_menu(ctx, (event.x, event.y));
                }
                return true;
            }
        }
        if commands::is_right_press(event) {
            self.open_menu(ctx, (event.x, event.y));
            return true;
        }
        let reply = self.form.mouse(event);
        if !reply.is_ignored() {
            if press {
                self.go(ctx, Zone::Fields);
            }
            self.take(ctx, reply);
            return true;
        }
        if !self.message.mouse(event).is_ignored() {
            if press {
                self.go(ctx, Zone::Message);
            }
            return true;
        }
        false
    }

    fn help(&self) -> Vec<HelpLine> {
        let mut help: Vec<HelpLine> = [
            ("Fields", "Up  Down", "Go from field to field"),
            ("Fields", "Tab  Shift+Tab", "The next, the previous field or part of the screen"),
            ("Fields", "Left  Right", "Change a number or a switch; with Shift in smaller steps"),
            ("Fields", "PgUp  PgDn", "Change a number in larger steps"),
            ("Fields", "digits", "Type a number; Enter takes it"),
            ("Fields", "Ctrl+A  C  X  V", "In a text: select all, copy, cut, paste"),
            ("Fields", "Esc  right button", "Open the menu"),
        ]
        .map(|(group, keys, what)| HelpLine::new(group, keys, what))
        .into();
        help.extend(commands::help(OWN));
        help.extend(crate::instruments::more_help().into_iter().filter(|line| !line.keys.starts_with("Esc")));
        help.extend(commands::help(roster::TABLE));
        help
    }

    fn enter(&mut self, _ctx: &mut Ctx) {
        self.zone = Zone::Fields;
    }

    fn leave(&mut self, ctx: &mut Ctx) {
        if let Some((part, value)) = self.form.leave() {
            self.change(ctx, part, value);
        }
        self.roster.leave(ctx);
        self.popup = None;
    }

    fn captures_keys(&self) -> bool {
        self.popup.is_some() || self.roster.captures()
    }

    fn close_menu(&mut self) -> bool {
        self.popup.take().is_some() || self.roster.close_menu()
    }

    fn lively(&self, _ctx: &Ctx) -> bool {
        self.roster.is_lively()
    }
}
