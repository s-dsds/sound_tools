//! The sample pool and the sample editor (F3).
//!
//! The pool is on the left, the chosen sample on the right. The view changes nothing by itself: a change of the
//! record (loop, slices, name) is an edit of the song, and a change of the sound is worked out here with sample-ops
//! and handed to the program as a [`hum_ui::Deed::StoreSound`], which writes the file.
//!
//! * [`commands`]: every command with its key; the menu, the help and the keyboard read that table.
//! * `run`: what each command does; `work`: edits of the sound, on a thread if they take long.
//! * `process`: the edits as values; `record`: between the pool's record and a sound to edit.
//! * `tools`: choosing among hits, stepping through clicks. `ask`: prompts. `play`: listening.
//! * `scale` and `place`: pixels and frames, the cursor and the selection.
//! * `layout`, `draw`, `draw_wave`, `mouse`: the screen.

mod ask;
pub mod commands;
mod draw;
mod draw_wave;
mod job;
mod layout;
mod mouse;
mod place;
mod play;
mod process;
mod record;
mod run;
mod scale;
#[cfg(test)]
mod tests;
mod tools;
mod wave;
mod work;

use ask::{as_number_key, Ask};
use commands::{command_items, group_items, Cmd, Entry, Keys};
use hum_link::Happened;
use hum_screen::input::{Key, KeyEvent, Mods, MouseEvent, Physical};
use hum_screen::widgets::{List, Menu, Prompt, Reply, TextPrompt};
use hum_screen::{Cells, Font, Screen};
use hum_song::{MachineId, Sample, SampleId};
use hum_ui::{Ctx, HelpLine, View};
use layout::Layout;
use mouse::Drag;
use place::Place;
use play::Playing;
use process::{Process, Way};
use sample_ops::Sound;
use scale::Scale;
use std::sync::Arc;
use tools::Tool;
use wave::{Measured, Wave};
use work::Working;

/// Work on this many frames is done at once, without a thread.
const SMALL: usize = 1 << 20;

/// What lies over the view and gets every key.
#[derive(Default)]
enum Over {
    #[default]
    Nothing,
    /// `inside` a group of commands, or before their groups.
    Menu { menu: Menu<Entry>, at: (i32, i32), inside: bool },
    Ask { ask: Ask, prompt: TextPrompt },
    Confirm { prompt: Prompt, id: SampleId },
    Machines { list: List, ids: Vec<MachineId>, tail: f64 },
}

/// The sample pool and editor.
pub struct SamplesView {
    keys: Keys,
    /// The sample on screen, and its record as it was at the last look.
    shown: Option<SampleId>,
    sample: Option<Sample>,
    frames: usize,
    wave: Wave,
    measured: Measured,
    /// Why the engine could not load a sample.
    failed: Option<(SampleId, String)>,
    place: Place,
    layout: Layout,
    pool: List,
    /// The list has the arrow keys, not the wave.
    in_pool: bool,
    /// Left and right apart.
    both: bool,
    beats: bool,
    /// How many times taller than full level the wave is drawn.
    tall: f64,
    curve: usize,
    way: Way,
    clip: Option<Arc<Sound>>,
    /// For the text fields of prompts.
    text_clip: String,
    over: Over,
    tool: Option<Tool>,
    working: Option<Working>,
    last: Option<Process>,
    ends: Option<run::Ends>,
    playing: Option<Playing>,
    /// The piano key that holds a looped note.
    note: Option<Physical>,
    drag: Option<Drag>,
    small: usize,
}

impl Default for SamplesView {
    fn default() -> Self {
        Self {
            keys: Keys::default(),
            shown: None,
            sample: None,
            frames: 0,
            wave: Wave::default(),
            measured: Measured::default(),
            failed: None,
            place: Place::default(),
            layout: Layout::default(),
            pool: List::new(Vec::<String>::new()),
            in_pool: false,
            both: true,
            beats: false,
            tall: 1.0,
            curve: 0,
            way: Way::ALL[0],
            clip: None,
            text_clip: String::new(),
            over: Over::Nothing,
            tool: None,
            working: None,
            last: None,
            ends: None,
            playing: None,
            note: None,
            drag: None,
            small: SMALL,
        }
    }
}

impl SamplesView {
    pub fn new() -> Self {
        Self::default()
    }

    /// Looks at the song and the engine again: anything may have changed since the last call.
    fn settle(&mut self, ctx: &mut Ctx) {
        let id = ctx.session.sample.filter(|id| ctx.song().sample(*id).is_some());
        let other = id != self.shown;
        self.sample = id.and_then(|id| ctx.song().sample(id).cloned());
        self.wave.refresh(ctx.link(), id, self.small);
        let record = self.sample.as_ref().map_or(0, |sample| sample.frames as usize);
        let frames = self.wave.data.as_ref().map_or(record, |data| data.frames());
        let width = self.layout.wave.w.max(1);
        if other {
            self.hush(ctx);
            self.shown = id;
            self.place = Place::new(frames, width);
            (self.tool, self.ends, self.drag) = (None, None, None);
        } else {
            let whole = self.place.scale.is_whole(self.frames);
            self.place.settle(frames);
            let scale = self.place.scale.resized(width, self.frames.max(frames));
            self.place.scale = if whole { Scale::whole(frames, width) } else { scale.settled(frames) };
            let moved = matches!(self.tool, Some(Tool::Clicks { frames: of, .. }) if of != frames) || frames != self.frames;
            if moved {
                self.tool = None;
            }
        }
        self.frames = frames;
        if self.playing.as_ref().is_some_and(|playing| playing.at(ctx.now).is_none()) {
            self.playing = None;
        }
    }

    fn open_menu(&mut self, at: (i32, i32)) {
        self.over = Over::Menu { menu: Menu::new(group_items()), at, inside: false };
    }

    fn chosen(&mut self, ctx: &mut Ctx, entry: Entry) {
        let Over::Menu { at, .. } = self.over else { return };
        match entry {
            Entry::Group(group) => {
                let menu = Menu::new(command_items(group, |need| self.has(need)));
                self.over = Over::Menu { menu, at, inside: true };
            }
            Entry::Run(cmd) => {
                self.over = Over::Nothing;
                self.run(ctx, cmd);
            }
        }
    }

    fn menu_reply(&mut self, ctx: &mut Ctx, reply: Reply<Entry>) {
        match (reply, &self.over) {
            (Reply::Chosen(entry), _) => self.chosen(ctx, entry),
            // Out of a group, back to the groups.
            (Reply::Cancelled, Over::Menu { at, inside: true, .. }) => self.open_menu(*at),
            (Reply::Cancelled, _) => self.over = Over::Nothing,
            _ => {}
        }
    }

    fn answered(&mut self, ctx: &mut Ctx, ask: Ask, reply: Reply<String>) {
        match reply {
            Reply::Chosen(text) => {
                self.over = Over::Nothing;
                if let Err(why) = self.answer(ctx, ask, &text) {
                    let message = format!("{}\n\n{why}", ask.message());
                    self.over = Over::Ask { ask, prompt: TextPrompt::new(ask.title(), &message, &text) };
                }
            }
            Reply::Cancelled => self.over = Over::Nothing,
            _ => {}
        }
    }

    fn confirmed(&mut self, ctx: &mut Ctx, id: SampleId, reply: Reply<usize>) {
        match reply {
            Reply::Chosen(0) => {
                self.over = Over::Nothing;
                self.remove_sample(ctx, id);
            }
            Reply::Chosen(_) | Reply::Cancelled => self.over = Over::Nothing,
            _ => {}
        }
    }

    fn machine_reply(&mut self, ctx: &mut Ctx, reply: Reply<usize>) {
        let Over::Machines { ids, tail, .. } = &self.over else { return };
        let (id, tail) = (reply.chosen().and_then(|index| ids.get(index)).copied(), *tail);
        if id.is_some() || reply == Reply::Cancelled {
            self.over = Over::Nothing;
        }
        if let Some(id) = id {
            self.through(ctx, id, tail);
        }
    }

    /// Keys for whatever lies over the view.
    fn over_key(&mut self, ctx: &mut Ctx, event: &KeyEvent) {
        match &mut self.over {
            Over::Nothing => {}
            Over::Menu { menu, .. } => {
                // The keys of all commands work, not only of those that are listed.
                let reply = match self.keys.command(event).filter(|cmd| !matches!(cmd, Cmd::Go(_) | Cmd::ZoomIn | Cmd::ZoomOut | Cmd::PlayAll)) {
                    Some(cmd) => Reply::Chosen(Entry::Run(cmd)),
                    None => menu.key(event),
                };
                self.menu_reply(ctx, reply);
            }
            Over::Ask { ask, prompt } => {
                let ask = *ask;
                let event = if ask.is_number() { as_number_key(event) } else { event.clone() };
                let reply = prompt.key(&event, &mut self.text_clip);
                self.answered(ctx, ask, reply);
            }
            Over::Confirm { prompt, id } => {
                let (id, reply) = (*id, prompt.key(event));
                self.confirmed(ctx, id, reply);
            }
            Over::Machines { list, tail, .. } => {
                let step = match event.key {
                    Key::Right if event.down => 0.5,
                    Key::Left if event.down => -0.5,
                    _ => 0.0,
                };
                *tail = (*tail + step).clamp(0.0, 30.0);
                let reply = list.key(event);
                self.machine_reply(ctx, reply);
            }
        }
    }

    /// The arrow keys while the list has them.
    fn pool_key(&mut self, ctx: &mut Ctx, event: &KeyEvent) -> bool {
        if event.mods != Mods::NONE {
            return false;
        }
        match event.key {
            Key::Up | Key::Down | Key::Home | Key::End | Key::PageUp | Key::PageDown => {
                if let Reply::Changed(index) = self.pool.key(event) {
                    self.choose(ctx, index);
                }
            }
            Key::Enter => self.in_pool = false,
            Key::Delete => self.run(ctx, Cmd::Remove),
            _ => return false,
        }
        true
    }

    fn choose(&mut self, ctx: &mut Ctx, index: usize) {
        if let Some(id) = ctx.song().samples.get(index).map(|sample| sample.id) {
            ctx.session.sample = Some(id);
            self.settle(ctx);
        }
    }
}

impl View for SamplesView {
    fn title(&self) -> &'static str {
        "Samples"
    }

    fn draw(&mut self, ctx: &mut Ctx, screen: &mut Screen, area: Cells) {
        // All of it is in tall letters. Among square ones it gets the tall lines that fit into its place.
        let all = screen.rect_of(area);
        let high = Font::Tall.height();
        let row = (all.y + high - 1) / high;
        let area = Cells { row, rows: (all.bottom() / high - row).max(0), ..area };
        screen.fill_rect(all, ctx.theme.panel);
        self.layout = Layout::new(area, Font::Tall);
        self.settle(ctx);
        self.poll(ctx);
        self.draw_all(ctx, screen, area);
    }

    fn key(&mut self, ctx: &mut Ctx, event: &KeyEvent) -> bool {
        if !event.down {
            if self.note == Some(event.physical) && self.note.is_some() {
                self.hush(ctx);
            }
            return false;
        }
        self.settle(ctx);
        if !matches!(self.over, Over::Nothing) {
            self.over_key(ctx, event);
            return true;
        }
        if event.key == Key::Esc && self.working.take().is_some() {
            ctx.say("Stopped; nothing was changed");
            return true;
        }
        if self.tool.is_some() && self.tool_key(ctx, event) {
            return true;
        }
        if event.key == Key::Tab && event.mods == Mods::NONE {
            self.in_pool = !self.in_pool;
            return true;
        }
        if self.in_pool && self.pool_key(ctx, event) {
            return true;
        }
        if event.key == Key::Esc {
            self.open_menu(self.layout.menu);
            return true;
        }
        if let Some(cmd) = self.keys.command(event) {
            self.run(ctx, cmd);
            return true;
        }
        if let Some(go) = self.keys.move_with_shift(event) {
            if self.has(commands::Need::Sound) {
                self.go(go, true);
            }
            return true;
        }
        let bare = !event.mods.ctrl && !event.mods.alt && !event.mods.meta;
        let sliced = self.sample.as_ref().is_some_and(|sample| !sample.slices.is_empty());
        if let Some(digit) = event.digit().filter(|_| bare && sliced) {
            if !event.repeat {
                let index = (digit as usize + 9) % 10 + if event.mods.shift { 10 } else { 0 };
                self.play_slice(ctx, index);
            }
            return true;
        }
        if event.mods == Mods::NONE && hum_ui::piano::semitone(event.physical).is_some() {
            return event.repeat || self.play_note(ctx, event.physical);
        }
        false
    }

    fn mouse(&mut self, ctx: &mut Ctx, event: &MouseEvent, area: Cells) -> bool {
        let _ = area;
        self.settle(ctx);
        self.on_mouse(ctx, event)
    }

    fn happened(&mut self, ctx: &mut Ctx, what: &Happened) {
        match what {
            Happened::SampleFailed { sample, why } => self.failed = Some((*sample, why.clone())),
            Happened::SampleReady(sample) if self.failed.as_ref().is_some_and(|(failed, _)| failed == sample) => self.failed = None,
            _ => {}
        }
        let _ = ctx;
    }

    fn help(&self) -> Vec<HelpLine> {
        commands::help()
    }

    fn enter(&mut self, ctx: &mut Ctx) {
        self.settle(ctx);
    }

    fn leave(&mut self, ctx: &mut Ctx) {
        self.hush(ctx);
        self.over = Over::Nothing;
        (self.tool, self.drag) = (None, None);
    }

    fn captures_keys(&self) -> bool {
        !matches!(self.over, Over::Nothing)
    }

    fn lively(&self, _ctx: &Ctx) -> bool {
        self.playing.is_some() || self.working.is_some() || self.wave.is_busy() || self.measured.is_busy()
    }
}
