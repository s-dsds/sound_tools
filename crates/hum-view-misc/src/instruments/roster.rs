//! The song's instrument list with everything that can be done to it. The instruments screen is made of it, and
//! the song screen has it at its side.

use super::edit;
use crate::commands::{self, command, Answer, Command, Popup, State};
use hum_link::Point;
use hum_screen::input::{Key, KeyEvent, Mods, MouseButton, MouseEvent, MouseKind};
use hum_screen::widgets::{List, ListItem, Meter, Prompt, Reply, ScrollBar, TextPrompt};
use hum_screen::Rect;
use hum_song::{Instrument, MachineId, Song};
use hum_ui::{piano, Ctx, Held, Session, Which};
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Do {
    Window,
    Rename,
    Number,
    Add,
    Remove,
    Up,
    Down,
    Higher,
    Lower,
    Machine,
    OctaveUp,
    OctaveDown,
}

const GROUP: &str = "Instruments";

pub const TABLE: &[Command<Do>] = &[
    command(GROUP, &["Enter"], "Open the machine's window", Do::Window),
    command(GROUP, &["Ctrl+G"], "Show it in the machine view", Do::Machine),
    command(GROUP, &["Insert"], "Add an instrument for a machine", Do::Add),
    command(GROUP, &["Ctrl+R"], "Rename", Do::Rename),
    command(GROUP, &["Ctrl+N"], "Give it another number", Do::Number),
    command(GROUP, &["Ctrl+Up"], "Move up; its notes follow", Do::Up),
    command(GROUP, &["Ctrl+Down"], "Move down; its notes follow", Do::Down),
    command(GROUP, &["Ctrl+Right"], "Play a semitone higher", Do::Higher),
    command(GROUP, &["Ctrl+Left"], "Play a semitone lower", Do::Lower),
    command(GROUP, &["Delete"], "Remove from the list", Do::Remove),
    // As in the pattern editor.
    command("Playing", &["Alt+Up", "[NumpadMultiply]"], "Piano keys an octave up", Do::OctaveUp),
    command("Playing", &["Alt+Down", "[NumpadDivide]"], "Piano keys an octave down", Do::OctaveDown),
];

pub enum Asking {
    Name(u8, TextPrompt),
    Number(u8, TextPrompt),
    /// From, to: shall the notes follow?
    Follow(u8, u8, Prompt),
    /// The machines in the order of the list.
    Machine(Vec<MachineId>, List),
}

/// What an event came to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Used {
    No,
    Yes,
    /// Escape: whoever holds the list opens a menu.
    Menu,
}

pub struct Roster {
    pub bar: ScrollBar,
    pub asking: Option<Asking>,
    clipboard: String,
    held: Held,
    pub meters: HashMap<MachineId, Meter>,
    pub fed: f64,
    /// The song ran at the last drawing.
    pub playing: bool,
    /// The rows as drawn last, and how high one was.
    pub place: Rect,
    pub row_height: i32,
    /// The instrument shown last: the list scrolls when it is another one.
    pub shown: Option<u8>,
    /// The number of the instrument that the mouse holds, and the row it is over.
    pub drag: Option<(u8, usize)>,
}

impl Roster {
    pub fn new() -> Self {
        Self {
            bar: ScrollBar::vertical(0, 1),
            asking: None,
            clipboard: String::new(),
            held: Held::default(),
            meters: HashMap::new(),
            fed: 0.0,
            playing: false,
            place: Rect::default(),
            row_height: 16,
            shown: None,
            drag: None,
        }
    }

    pub fn captures(&self) -> bool {
        self.asking.is_some()
    }

    /// Closes a list or a question with buttons. False if none is open, or a name or a number is being typed.
    pub fn close_menu(&mut self) -> bool {
        let chooses = matches!(self.asking, Some(Asking::Follow(..) | Asking::Machine(..)));
        if chooses {
            self.asking = None;
        }
        chooses
    }

    /// Something still sounds, so that the marks move.
    pub fn is_lively(&self) -> bool {
        self.playing || !self.held.is_empty() || self.meters.values().any(sounds)
    }

    pub fn leave(&mut self, ctx: &mut Ctx) {
        self.held.release_all(ctx.link());
        self.drag = None;
    }

    /// The row the session's instrument is in.
    pub fn row(ctx: &Ctx) -> Option<usize> {
        let number = ctx.session.instrument;
        ctx.song().instruments.iter().position(|instrument| instrument.number == number)
    }

    fn select(&mut self, ctx: &mut Ctx, row: usize) {
        let Some(last) = ctx.song().instruments.len().checked_sub(1) else {
            return;
        };
        let number = ctx.song().instruments[row.min(last)].number;
        choose(ctx, number);
    }

    pub fn state(ctx: &Ctx, what: Do) -> State {
        let row = Self::row(ctx);
        let last = ctx.song().instruments.len().saturating_sub(1);
        let on = match what {
            Do::Add | Do::OctaveUp | Do::OctaveDown => true,
            Do::Up => row.is_some_and(|row| row > 0),
            Do::Down => row.is_some_and(|row| row < last),
            _ => row.is_some(),
        };
        if on { State::Plain } else { State::Off }
    }

    pub fn popup(ctx: &Ctx, at: (i32, i32)) -> Popup<Do> {
        Popup::open(TABLE, at, |what| Self::state(ctx, what))
    }

    pub fn key(&mut self, ctx: &mut Ctx, event: &KeyEvent) -> Used {
        if let Some(asking) = &mut self.asking {
            let answer = match asking {
                Asking::Name(_, prompt) | Asking::Number(_, prompt) => prompt.key(event, &mut self.clipboard).into(),
                Asking::Follow(.., prompt) => prompt.key(event).into(),
                Asking::Machine(_, list) => list.key(event).into(),
            };
            self.answered(ctx, answer);
            return Used::Yes;
        }
        if !event.down {
            return if self.held.release(ctx.link(), event.physical) { Used::Yes } else { Used::No };
        }
        if event.mods == Mods::NONE {
            if let Some(key) = piano::key_of(event.physical, ctx.session.octave) {
                let (instrument, velocity) = (ctx.session.instrument, ctx.session.velocity);
                if ctx.song().instrument(instrument).is_some() {
                    self.held.press(ctx.link(), event.physical, instrument, key, velocity);
                }
                return Used::Yes;
            }
            let page = (self.place.h / self.row_height.max(1) - 1).max(1) as usize;
            let row = Self::row(ctx).unwrap_or(0);
            let to = match event.key {
                Key::Up => Some(row.saturating_sub(1)),
                Key::Down => Some(row + 1),
                Key::PageUp => Some(row.saturating_sub(page)),
                Key::PageDown => Some(row + page),
                Key::Home => Some(0),
                Key::End => Some(usize::MAX),
                Key::Esc => return Used::Menu,
                _ => None,
            };
            if let Some(to) = to {
                self.select(ctx, to);
                return Used::Yes;
            }
        }
        match commands::find(TABLE, event) {
            Some(what) => {
                self.run(ctx, what);
                Used::Yes
            }
            None => Used::No,
        }
    }

    pub fn mouse(&mut self, ctx: &mut Ctx, event: &MouseEvent) -> Used {
        if let Some(asking) = &mut self.asking {
            let answer = match asking {
                Asking::Name(_, prompt) | Asking::Number(_, prompt) => prompt.mouse(event).into(),
                Asking::Follow(.., prompt) => prompt.mouse(event).into(),
                Asking::Machine(_, list) => match list.mouse(event) {
                    // A click beside the box closes it.
                    Reply::Ignored if matches!(event.kind, MouseKind::Down(_)) => Answer::Cancel,
                    reply => reply.into(),
                },
            };
            self.answered(ctx, answer);
            return Used::Yes;
        }
        if self.bar.is_needed() && !self.bar.mouse(event).is_ignored() {
            return Used::Yes;
        }
        let over = self.place.contains(event.x, event.y);
        let row = self.bar.position() + ((event.y - self.place.y).max(0) / self.row_height.max(1)) as usize;
        let count = ctx.song().instruments.len();
        match event.kind {
            MouseKind::Wheel { y, .. } if over => {
                self.bar.set_position(self.bar.position().saturating_add_signed((-y * 3.0).round() as isize));
                return Used::Yes;
            }
            MouseKind::Down(button @ (MouseButton::Left | MouseButton::Right)) if over => {
                if row < count {
                    self.select(ctx, row);
                    match button {
                        MouseButton::Right => {}
                        _ if event.clicks > 1 => self.run(ctx, Do::Window),
                        _ => self.drag = Some((ctx.session.instrument, row)),
                    }
                }
                return if button == MouseButton::Right { Used::Menu } else { Used::Yes };
            }
            MouseKind::Move => {
                if let Some((_, to)) = &mut self.drag {
                    *to = row.min(count.saturating_sub(1));
                    return Used::Yes;
                }
            }
            MouseKind::Up(MouseButton::Left) => {
                if let Some((number, to)) = self.drag.take() {
                    self.move_to(ctx, number, to);
                    return Used::Yes;
                }
            }
            _ => {}
        }
        Used::No
    }

    pub fn run(&mut self, ctx: &mut Ctx, what: Do) {
        let song = ctx.song().clone();
        match what {
            Do::Add => return self.ask_machine(ctx, &song),
            Do::OctaveUp => return ctx.session.octave = (ctx.session.octave + 1).min(Session::MAX_OCTAVE),
            Do::OctaveDown => return ctx.session.octave = ctx.session.octave.saturating_sub(1),
            _ => {}
        }
        let Some((row, instrument)) = Self::row(ctx).map(|row| (row, &song.instruments[row])) else {
            return ctx.say("The song has no instrument yet. Insert adds one for a machine");
        };
        let number = instrument.number;
        match what {
            Do::Window => open_window(ctx, instrument),
            Do::Machine => {
                ctx.session.machine = Some(instrument.machine);
                ctx.show(Which::Machines);
            }
            Do::Rename => {
                let prompt = TextPrompt::new("Rename", &format!("Name of instrument {number:02X}"), &instrument.name);
                self.asking = Some(Asking::Name(number, prompt));
            }
            Do::Number => {
                let message = format!("New number for {}, 01 to FF", instrument.name);
                self.asking = Some(Asking::Number(number, TextPrompt::new("Renumber", &message, &format!("{number:02X}"))));
            }
            Do::Remove => {
                let name = instrument.name.clone();
                let label = format!("Remove instrument {number:02X}");
                if ctx.edit(&label, |song| song.remove_instrument(number).map_err(|e| e.to_string())).is_some() {
                    let left = if edit::is_named(&song, number) { "; notes that name it are silent" } else { "" };
                    ctx.say(format!("Removed {number:02X} {name}{left}"));
                    // On to the one that took its row.
                    self.select(ctx, row);
                }
            }
            Do::Up if row > 0 => self.move_to(ctx, number, row - 1),
            Do::Down if row + 1 < song.instruments.len() => self.move_to(ctx, number, row + 1),
            Do::Higher | Do::Lower => {
                let to = (instrument.transpose + if what == Do::Higher { 1 } else { -1 }).clamp(-60, 60);
                ctx.edit_more("Transpose instrument", |song| {
                    song.instrument_mut(number).ok_or("it is gone")?.transpose = to;
                    Ok(())
                });
            }
            Do::Up | Do::Down | Do::Add | Do::OctaveUp | Do::OctaveDown => {}
        }
    }

    fn move_to(&mut self, ctx: &mut Ctx, number: u8, row: usize) {
        if ctx.song().instruments.iter().position(|i| i.number == number).is_none_or(|at| at == row) {
            return;
        }
        if let Some(number) = ctx.edit("Move instrument", |song| edit::move_to(song, number, row).map_err(|e| e.to_string())) {
            choose(ctx, number);
        }
    }

    fn ask_machine(&mut self, ctx: &mut Ctx, song: &Song) {
        let players = edit::players(song);
        if players.is_empty() {
            return ctx.say("No machine of the song plays notes. F4 shows the machines, to add one");
        }
        let item = |(machine, number): &(&hum_song::Machine, Option<u8>)| {
            let detail = number.map_or(machine.kind.word().to_owned(), |number| format!("has {number:02X}"));
            ListItem::new(machine.name.clone(), detail)
        };
        let list = List::new(players.iter().map(item).collect::<Vec<_>>());
        self.asking = Some(Asking::Machine(players.iter().map(|(machine, _)| machine.id).collect(), list));
    }

    fn answered(&mut self, ctx: &mut Ctx, answer: Answer) {
        if answer == Answer::None {
            return;
        }
        match (self.asking.take(), answer) {
            (Some(Asking::Name(number, _)), Answer::Text(name)) => {
                let name = name.trim();
                ctx.edit("Rename instrument", |song| song.rename_instrument(number, name).map_err(|e| e.to_string()));
            }
            (Some(Asking::Number(from, _)), Answer::Text(text)) => match u8::from_str_radix(text.trim(), 16) {
                Ok(to @ 1..) => self.ask_follow(ctx, from, to),
                _ => ctx.say(format!("\"{}\" is no number from 01 to FF", text.trim())),
            },
            (Some(Asking::Follow(from, to, _)), Answer::Index(button @ (0 | 1))) => renumber(ctx, from, to, button == 0),
            (Some(Asking::Machine(machines, _)), Answer::Index(at)) => {
                let Some(machine) = machines.get(at).copied() else { return };
                let add = |song: &mut Song| song.add_instrument(machine, None, "").map_err(|e| e.to_string());
                if let Some(number) = ctx.edit("Add instrument", add) {
                    choose(ctx, number);
                }
            }
            _ => {}
        }
    }

    /// Notes name instruments by number: whether they follow is asked if there are any.
    fn ask_follow(&mut self, ctx: &mut Ctx, from: u8, to: u8) {
        let song = ctx.song().clone();
        let other = song.instrument(to).filter(|_| from != to);
        if from == to || !(edit::is_named(&song, from) || other.is_some() && edit::is_named(&song, to)) {
            return renumber(ctx, from, to, true);
        }
        let swap = other.map_or(String::new(), |other| format!(" {} becomes {from:02X} in return.", other.name));
        let message = format!("Notes in the patterns name instrument {from:02X}.{swap} Shall the notes follow?");
        self.asking = Some(Asking::Follow(from, to, Prompt::new("Renumber", &message, &["Follow", "Leave them", "Cancel"])));
    }
}

/// Sets the instrument for everything: typed notes, the piano keys, notes from outside.
fn choose(ctx: &mut Ctx, number: u8) {
    if ctx.session.instrument != number {
        ctx.session.instrument = number;
        ctx.link().follow(number);
    }
}

fn renumber(ctx: &mut Ctx, from: u8, to: u8, rewrite: bool) {
    let change = |song: &mut Song| edit::give_number(song, from, to, rewrite).map_err(|e| e.to_string());
    if from != to && ctx.edit("Renumber instrument", change).is_some() {
        choose(ctx, to);
    }
}

fn open_window(ctx: &mut Ctx, instrument: &Instrument) {
    if !ctx.link().has_editor(instrument.machine) {
        return ctx.say(format!("The machine of {} has no window of its own", instrument.name));
    }
    if let Err(why) = ctx.link().open_editor(instrument.machine) {
        ctx.say(why);
    }
}

/// There is something to show: a level, or the peak of a moment ago.
pub fn sounds(meter: &Meter) -> bool {
    meter.peak_db() > -60.0
}

/// The level at a machine's first output, for its mark.
pub fn feed(roster: &mut Roster, ctx: &mut Ctx) {
    let seconds = (ctx.now - roster.fed).clamp(0.0, 1.0) as f32;
    roster.fed = ctx.now;
    roster.playing = ctx.link().status().playing;
    let song = ctx.song().clone();
    let silenced = song.silenced_by_solo();
    roster.meters.retain(|id, _| song.machine(*id).is_some());
    for (i, instrument) in song.instruments.iter().enumerate() {
        // Several instruments may share a machine, and a level can be asked for only once.
        let first = song.instruments[..i].iter().all(|other| other.machine != instrument.machine);
        if first && song.machine(instrument.machine).is_some() {
            let (left, right) = ctx.link().level(Point::Machine { machine: instrument.machine, port: 0 });
            // It runs on, but nothing of it is heard.
            let level = if silenced.contains(&instrument.machine) { 0.0 } else { left.max(right) };
            let meter = roster.meters.entry(instrument.machine).or_default();
            meter.feed(level, seconds);
            if !sounds(meter) {
                meter.reset();
            }
        }
    }
}
