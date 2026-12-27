//! What the program does: its own commands, and what the views ask for.

use crate::app::App;
use crate::guard::guard;
use crate::keys::{self, Global};
use crate::question::{Answer, Intent, Question};
use hum_link::Play;
use hum_ops::{Deed, RenderTo};
use hum_screen::input::{MouseButton, MouseKind};
use hum_song::Song;
use hum_ui::{Action, FileRequest, Session, Which};
use hum_view_misc::TopSpot;
use std::path::PathBuf;

/// Actions carried out in one go. Two screens that show each other for ever are cut short here.
const AT_ONCE: usize = 100;
/// Frames of new sound (over all channels) that take long enough to say so first.
const LONG_SOUND: usize = 10_000_000;
/// The most rows that the cursor goes down by itself.
const MAX_STEP: u8 = 64;
const WORKING: &str = "Working...";

/// A long deed, put off until a frame that says so is drawn.
pub struct Job {
    deed: Deed,
    /// What to do when the song is saved, if this saves it.
    then: Option<Intent>,
    pub drawn: bool,
    /// Ticks it has waited: nobody may be drawing.
    ticks: u8,
}

/// What has to happen when a deed is done, by what it was.
enum After {
    New,
    Opened(PathBuf),
    Saved,
    Nothing,
}

impl App {
    /// A key that works everywhere.
    pub(crate) fn command(&mut self, command: Global) {
        match command {
            Global::Help => match self.front {
                Which::Help => self.show(Which::Messages),
                Which::Messages => self.leave_help(),
                _ => self.show(Which::Help),
            },
            Global::Pattern => self.show(Which::Pattern),
            Global::Samples => self.show(Which::Samples),
            Global::Machines => self.show(if self.front == Which::Machines { Which::Instruments } else { Which::Machines }),
            Global::Arrange if self.front == Which::Arrange => self.session.horizontal ^= true,
            Global::Arrange => self.show(Which::Arrange),
            Global::Song => self.show(if self.front == Which::Song { Which::Setup } else { Which::Song }),
            Global::PlaySong => self.play_song(),
            Global::PlayPattern => match self.session.pattern {
                Some(pattern) => self.ws.link().play(Play::Pattern { pattern, from_row: 0, looped: true }),
                None => self.say("There is no pattern to play.".into()),
            },
            Global::PlayHere => {
                let from = self.ws.link().status().beat;
                let play = self.front(|view, ctx| view.play_from_cursor(ctx)).flatten();
                self.ws.link().play(play.unwrap_or(Play::Song { from }));
            }
            Global::Stop => {
                if self.ws.link().status().playing {
                    self.ws.link().stop();
                } else {
                    self.ws.link().hush();
                    self.ws.link().seek(0.0);
                }
            }
            Global::Undo => {
                let label = self.ws.undo();
                self.say(label.map_or("Nothing to take back.".into(), |label| format!("Taken back: {label}")));
            }
            Global::Redo => {
                let label = self.ws.redo();
                self.say(label.map_or("Nothing to bring again.".into(), |label| format!("Done again: {label}")));
            }
            // By the same way as what the views ask for, so that all of it stays in order.
            Global::Open => self.queue.push_back(Action::Ask(FileRequest::OpenSong)),
            Global::SaveAs => self.queue.push_back(Action::Ask(FileRequest::SaveSong)),
            Global::Save => self.queue.push_back(Action::Do(Deed::SaveSong(None))),
            Global::New => self.queue.push_back(Action::Do(Deed::NewSong)),
            Global::Quit => self.queue.push_back(Action::Quit),
        }
        self.session.settle(self.ws.song());
    }

    /// The mouse on a piece of the top line. False if that event does nothing there.
    pub(crate) fn point_at_top(&mut self, spot: TopSpot, event: MouseKind) -> bool {
        let clicked = event == MouseKind::Down(MouseButton::Left);
        let turned = match event {
            MouseKind::Wheel { y, .. } if y != 0.0 => y.signum() as i8,
            _ => 0,
        };
        let session = &mut self.session;
        match spot {
            TopSpot::Record if clicked => session.record ^= true,
            TopSpot::Follow if clicked => session.follow ^= true,
            TopSpot::Instrument if clicked => self.show(Which::Instruments),
            TopSpot::Octave if turned != 0 => session.octave = session.octave.saturating_add_signed(turned).min(Session::MAX_OCTAVE),
            TopSpot::Step if turned != 0 => session.step = session.step.saturating_add_signed(turned).min(MAX_STEP),
            _ => return false,
        }
        true
    }

    /// A song with nothing arranged would play silence: one hears the pattern one is writing instead.
    fn play_song(&mut self) {
        let arranged = self.ws.song().lanes.iter().any(|lane| !lane.clips.is_empty());
        match self.session.pattern.filter(|_| !arranged) {
            Some(pattern) => {
                self.ws.link().play(Play::Pattern { pattern, from_row: 0, looped: true });
                self.say("Nothing is arranged yet (F11): this is the pattern.".into());
            }
            None => self.ws.link().play(Play::Song { from: 0.0 }),
        }
    }

    /// Carries out what the views asked for, in order. What comes after a long deed or a question waits for it.
    pub(crate) fn carry_out(&mut self) {
        for _ in 0..AT_ONCE {
            if self.job.is_some() || self.question.is_some() {
                return;
            }
            let Some(action) = self.queue.pop_front() else { return };
            self.stale = true;
            self.answer_wish(action);
            self.session.settle(self.ws.song());
        }
    }

    fn answer_wish(&mut self, action: Action) {
        match action {
            Action::Say(text) => self.say(text),
            Action::Show(which) => self.show(which),
            Action::Back => self.back(),
            Action::Ask(request) => {
                self.then = None;
                self.ask(request);
            }
            Action::Chosen { request, path, raw } => {
                let then = self.then.take();
                if self.front == Which::Files {
                    self.back();
                }
                self.remember(None);
                let deed = match request {
                    FileRequest::OpenSong => Deed::OpenSong(path),
                    FileRequest::SaveSong => Deed::SaveSong(Some(path)),
                    FileRequest::ImportSound { replace, place, .. } => Deed::ImportSound { path, raw, replace, place },
                    FileRequest::ExportSound { sample, frames } => Deed::ExportSound { sample, frames, path },
                    FileRequest::RenderFile { what, point, tail } => Deed::Render { what, point, to: RenderTo::File(path), tail },
                };
                self.do_or_ask(deed, then);
            }
            Action::Do(deed) => self.do_or_ask(deed, None),
            Action::SetLook(look) => self.set_look(look),
            Action::Quit => self.want(Intent::Quit),
        }
    }

    /// Three deeds need a word with the user first; all others are begun.
    fn do_or_ask(&mut self, deed: Deed, then: Option<Intent>) {
        match deed {
            Deed::NewSong => self.want(Intent::New),
            Deed::OpenSong(path) => self.want(Intent::Open(path)),
            Deed::SaveSong(None) if self.ws.path.is_none() => {
                self.then = then;
                self.ask(FileRequest::SaveSong);
            }
            deed => self.begin(deed, then),
        }
    }

    // Unsaved changes.

    fn want(&mut self, intent: Intent) {
        if self.lost_take() {
            // That has to be read. The next time there is no recording any more, and nothing holds anybody up.
            self.queue.clear();
            return;
        }
        if self.ws.is_dirty() {
            self.question = Some(Question { intent, song: self.song_name() });
            // The box gets the keys from here on: the view would never hear of them coming up. Only once the box is
            // there, or what the view asked for next would be done before the answer.
            self.let_go();
        } else {
            self.go(intent);
        }
    }

    /// A recording that runs is in no song yet, and its file goes with the session. So it ends here and becomes a sample:
    /// a change like any other. True if that failed although something was recorded.
    fn lost_take(&mut self) -> bool {
        let Some((_, frames)) = self.ws.link().status().recording else { return false };
        let before = self.ws.revision();
        self.finish(Deed::RecordStop, None, &mut |_| true);
        let has_ended = self.ws.link().status().recording.is_none();
        frames > 0 && has_ended && self.ws.revision() == before
    }

    pub(crate) fn answer(&mut self, answer: Answer) {
        let Some(Question { intent, .. }) = self.question.take() else { return };
        match answer {
            Answer::Save => {
                if self.ws.path.is_none() {
                    // What was asked for besides goes on from the screen that is there now, not from the files.
                    self.queue.clear();
                }
                self.do_or_ask(Deed::SaveSong(None), Some(intent));
            }
            Answer::Discard => self.go(intent),
            Answer::Cancel => self.queue.clear(),
        }
    }

    /// The song may go now.
    fn go(&mut self, intent: Intent) {
        match intent {
            Intent::New => self.begin(Deed::NewSong, None),
            Intent::Open(path) => self.begin(Deed::OpenSong(path), None),
            Intent::Quit => self.quit = true,
        }
    }

    // Deeds.

    fn begin(&mut self, deed: Deed, then: Option<Intent>) {
        if takes_long(&deed) {
            // Not for the log: it says what became of it.
            self.message = Some((WORKING.into(), self.now));
            self.stale = true;
            self.job = Some(Job { deed, then, drawn: false, ticks: 0 });
        } else {
            self.finish(deed, then, &mut |_| true);
        }
    }

    /// Carries out the deed that waits, if the frame before it was drawn or nobody draws.
    pub(crate) fn work(&mut self, progress: &mut dyn FnMut(f32) -> bool) {
        match self.job.take() {
            Some(job) if job.drawn || job.ticks > 0 => self.finish(job.deed, job.then, progress),
            Some(job) => self.job = Some(Job { ticks: 1, ..job }),
            None => {}
        }
    }

    fn finish(&mut self, deed: Deed, then: Option<Intent>, progress: &mut dyn FnMut(f32) -> bool) {
        self.stale = true;
        let after = match &deed {
            Deed::NewSong => After::New,
            Deed::OpenSong(path) => After::Opened(path.clone()),
            Deed::SaveSong(_) => After::Saved,
            _ => After::Nothing,
        };
        let before = self.ws.song().clone();
        let (perform, ws) = (&mut self.perform, &mut self.ws);
        let done = guard(|| perform(ws, deed, progress)).unwrap_or_else(|why| Err(format!("That went wrong: {why}")));
        self.session.settle(self.ws.song());
        match done {
            Ok(line) => {
                if self.message() == Some(WORKING) {
                    self.message = None;
                }
                self.say(line);
                match after {
                    After::New => self.begin_song(None),
                    After::Opened(path) => self.begin_song(Some(path)),
                    After::Saved => self.saved(then),
                    After::Nothing => self.take_up(&before),
                }
            }
            Err(why) => self.say(if why.trim().is_empty() { "That did not work.".into() } else { why }),
        }
    }

    /// What a deed added to the song is what one goes on with: the screens show it, and the keys play it.
    fn take_up(&mut self, before: &Song) {
        let (song, session) = (self.ws.song(), &mut self.session);
        if let Some(sample) = song.samples.iter().find(|sample| before.sample(sample.id).is_none()) {
            session.sample = Some(sample.id);
        }
        if let Some(made) = song.instruments.iter().find(|made| before.instrument(made.number).is_none()) {
            (session.instrument, session.machine, session.cable) = (made.number, Some(made.machine), None);
        }
        if let Some(pattern) = song.patterns.iter().find(|pattern| before.pattern(pattern.id).is_none()) {
            session.pattern = Some(pattern.id);
        }
    }

    /// Another song is open: what the session pointed at belongs to the one before.
    fn begin_song(&mut self, path: Option<PathBuf>) {
        if self.ws.link().status().playing {
            self.ws.link().stop();
        }
        self.ws.link().seek(0.0);
        let Session { octave, step, velocity, follow, horizontal, .. } = self.session;
        self.session = Session { octave, step, velocity, follow, horizontal, ..Session::default() };
        self.session.settle(self.ws.song());
        // The machine view would go on looking at the place where the boxes of the other song were.
        let watching = self.front == Which::Machines;
        if watching {
            self.front(|view, ctx| view.leave(ctx));
        }
        self.views.renew(Which::Machines);
        if watching {
            self.front(|view, ctx| view.enter(ctx));
        }
        self.remember(path);
    }

    fn saved(&mut self, then: Option<Intent>) {
        self.remember(self.ws.path.clone());
        match then {
            Some(_) if self.ws.is_dirty() => self.say("The song still has changes that are not saved.".into()),
            Some(intent) => self.go(intent),
            None => {}
        }
    }

    /// The song's file goes to the top of the list of recent ones; the folders of the files screen are kept as well.
    fn remember(&mut self, song: Option<PathBuf>) {
        let song = song.map(|path| std::path::absolute(&path).unwrap_or(path));
        if let Err(why) = self.views.used(song) {
            self.say(format!("The settings could not be written: {why}"));
        }
    }

    // Which screen is in front.

    pub(crate) fn show(&mut self, which: Which) {
        if which == self.front {
            return;
        }
        if which == Which::Help {
            self.fill_help();
        }
        self.move_to(which, |_| {});
    }

    fn move_to(&mut self, which: Which, between: impl FnOnce(&mut Self)) {
        // One comes back to a screen, not to a list of files whose question is answered. The help is but a glance:
        // from there the way leads back to anything.
        let glance = matches!(which, Which::Help | Which::Messages);
        let passing = matches!(self.front, Which::Files | Which::Help | Which::Messages);
        let from = self.front;
        self.behind.retain(|behind| *behind != which && *behind != from);
        if which != from && (glance || !passing) {
            self.behind.push(from);
        }
        self.switch(which, false, between);
        self.forget_then();
    }

    fn back(&mut self) {
        let to = self.behind.pop().unwrap_or(Which::Pattern);
        if to != self.front {
            self.switch(to, true, |_| {});
        }
        self.forget_then();
    }

    /// From the help and the messages to the screen one came from.
    fn leave_help(&mut self) {
        while matches!(self.behind.last(), Some(Which::Help | Which::Messages)) {
            self.behind.pop();
        }
        self.back();
    }

    /// Whoever leaves the files screen without a choice does not save, and so does not go on either.
    fn forget_then(&mut self) {
        if !matches!(self.front, Which::Files | Which::Help | Which::Messages) {
            self.then = None;
        }
    }

    pub(crate) fn fill_help(&mut self) {
        let about = self.front(|view, _| (view.title(), view.help()));
        let (title, lines) = about.unwrap_or(("", Vec::new()));
        let (help, everywhere) = (&mut self.views.help, keys::help(&lines));
        if guard(|| help.set(title, lines, everywhere)).is_err() {
            self.views.renew(Which::Help);
        }
    }

    fn ask(&mut self, request: FileRequest) {
        // Songs are looked for beside the one that is open or was open last; everything else where one was last.
        let song = matches!(request, FileRequest::OpenSong | FileRequest::SaveSong);
        let last = || self.settings().recent.first().and_then(|path| path.parent()).filter(|folder| folder.is_dir());
        let start = song.then(|| self.ws.folder().or_else(last).map(PathBuf::from)).flatten();
        let then = self.then.take();
        self.move_to(Which::Files, |app| app.views.ask(request, start));
        self.then = then;
    }
}

/// Whether a deed can keep the program busy for longer than a moment. A recording begins and ends at once.
fn takes_long(deed: &Deed) -> bool {
    match deed {
        Deed::NewSong | Deed::RecordStart(_) | Deed::RecordStop | Deed::Tidy => false,
        Deed::StoreSound { sound, .. } => sound.frames() * sound.channels().len() > LONG_SOUND,
        _ => true,
    }
}
