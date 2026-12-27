//! The app itself: what it holds, how it is driven, and how it draws.

use crate::act::Job;
use crate::guard::guard;
use crate::keys;
use crate::meter::Meter;
use crate::news::News;
use crate::question::{Intent, Question};
use crate::views::Views;
use hum_link::{Link, Point, Status};
use hum_ops::{Deed, Workspace};
use hum_screen::input::{KeyEvent, MouseButton, MouseEvent, MouseKind, Mods, Physical};
use hum_screen::{Align, Cells, Color, Font, Screen, Theme};
use hum_song::Song;
use hum_ui::{Action, Ctx, Look, Session, View, Which};
use hum_view_misc::{status_line, top_line, Settings, Top, TopSpot};
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::Arc;

/// Something that works on the open song beside the screens: the remote control for assistants is one.
///
/// Its turn comes once in each tick, on the thread the app runs on: at least some twenty times a second in a
/// window, also while nothing happens. What comes in on another thread waits for that in a channel or a socket. Write one of
/// the two functions. Both return whether they changed anything that the screen may show; a change of the song or the
/// session is noticed by itself.
pub trait Pump {
    fn pump(&mut self, ws: &mut Workspace, session: &mut Session) -> bool {
        let _ = (ws, session);
        false
    }

    /// For one that needs more than the song: a [picture](App::picture) of a screen, say, or the settings.
    fn turn(&mut self, app: &mut App) -> bool {
        let (ws, session) = app.parts();
        self.pump(ws, session)
    }
}

/// Carries out deeds: [`hum_ops::perform`], unless a test puts something else there.
pub type Perform = Box<dyn FnMut(&mut Workspace, Deed, &mut dyn FnMut(f32) -> bool) -> Result<String, String>>;

/// The status line dims a message between these ages, in seconds.
const DIMS: std::ops::Range<f64> = 4.0..5.5;
/// After so many seconds a message leaves the status line: what it says may not be true any more. The log keeps it.
const GONE: f64 = 15.0;
/// The load of the sound thread always moves a little; it is not worth more than a picture in this many seconds.
const LOAD_EVERY: f64 = 1.0;
const HINT: &str = "F1 Help  F2 Pattern  F3 Samples  F4 Machines  F5 Play  F8 Stop  F9 Open  F10 Save  F11 Arrange  F12 Song";
const SHORT_HINT: &str = "F1 Help";

/// Hum without its window. See the [crate] for how it is driven.
pub struct App {
    pub(crate) ws: Workspace,
    pub(crate) session: Session,
    pub(crate) views: Views,
    pub(crate) front: Which,
    /// The screens one came from, the latest last. None of them twice.
    pub(crate) behind: Vec<Which>,
    look: Look,
    theme: Theme,
    /// What the views asked for and is not done yet.
    pub(crate) queue: VecDeque<Action>,
    /// A long deed that waits for one frame to be drawn before it.
    pub(crate) job: Option<Job>,
    pub(crate) question: Option<Question>,
    /// What to go on with once the files screen has said where to save the song.
    pub(crate) then: Option<Intent>,
    pub(crate) perform: Perform,
    pub(crate) news: News,
    pumps: Vec<Box<dyn Pump>>,
    /// The latest message, and when it was said.
    pub(crate) message: Option<(String, f64)>,
    /// It was said since the last tick.
    said: bool,
    /// Keys and buttons that went down in the screen in front: it hears when they come up, and no other does.
    held: Vec<KeyEvent>,
    pressed: Vec<MouseButton>,
    meter: Meter,
    pub(crate) now: f64,
    pub(crate) quit: bool,
    /// Something happened since the last frame that may show.
    pub(crate) stale: bool,
    shown: Shown,
    /// Where the pieces of the top line stand that the mouse can change.
    spots: Vec<(Cells, TopSpot)>,
    /// How often in a row the screen in front failed to draw, and why, once it is no longer tried.
    strikes: u8,
    broken: Option<String>,
}

/// What the last frame was drawn from.
struct Shown {
    /// All cells of the screen.
    cells: Cells,
    song: Arc<Song>,
    session: Session,
    status: Status,
    steps: (i32, i32),
    at: f64,
}

/// The cells a view gets on a screen: all but the first and the last row.
pub fn view_area(all: Cells) -> Cells {
    Cells::new(all.col, all.row + 1, all.cols, (all.rows - 2).max(0))
}

impl App {
    /// An empty song on this engine. The settings are taken as they are; changes of them are written to `settings_file`.
    pub fn new(link: Box<dyn Link>, settings: Settings, settings_file: PathBuf) -> Self {
        let theme = Theme::by_name(&settings.theme).unwrap_or_default();
        let font = if settings.tall_font { Font::Tall } else { Font::Dense };
        let look = Look { theme: theme.name, scale: settings.scale.clamp(1, 4), font };
        let ws = Workspace::new(link);
        let mut session = Session::default();
        session.settle(ws.song());
        let shown = Shown {
            cells: Cells::default(),
            song: ws.song().clone(),
            session: session.clone(),
            status: Status::default(),
            steps: (0, 0),
            at: 0.0,
        };
        let mut app = Self {
            ws,
            session,
            views: Views::new(settings, settings_file),
            front: Which::Pattern,
            behind: Vec::new(),
            look,
            theme,
            queue: VecDeque::new(),
            job: None,
            question: None,
            then: None,
            perform: Box::new(hum_ops::perform),
            news: News::default(),
            pumps: Vec::new(),
            message: None,
            said: false,
            held: Vec::new(),
            pressed: Vec::new(),
            meter: Meter::default(),
            now: 0.0,
            quit: false,
            stale: true,
            shown,
            spots: Vec::new(),
            strikes: 0,
            broken: None,
        };
        app.front(|view, ctx| view.enter(ctx));
        app
    }

    // For the program that sets it up.

    pub fn add_pump(&mut self, pump: Box<dyn Pump>) {
        self.pumps.push(pump);
    }

    /// Another screen in the place of one of Hum's own. `make` is called again if the screen ever fails.
    pub fn put_view(&mut self, which: Which, make: impl Fn() -> Box<dyn View> + 'static) {
        self.views.put(which, Box::new(make));
        if self.front == which {
            self.front(|view, ctx| view.enter(ctx));
        }
        self.stale = true;
    }

    /// Does what a view could ask for: opens the song named on the command line, shows a screen, says something. It
    /// asks about unsaved changes where a view's wish would. What takes long waits for the next ticks.
    pub fn act(&mut self, action: Action) {
        self.stale = true;
        self.queue.push_back(action);
        self.carry_out();
    }

    /// The program was told to do without sound: the setup screen then says why no card is open.
    pub fn set_without_audio(&mut self) {
        self.views.setup.set_without_audio(true);
        self.stale = true;
    }

    /// Something else than [`hum_ops::perform`] to carry out deeds.
    pub fn set_perform(&mut self, perform: Perform) {
        self.perform = perform;
    }

    // For those who look at it.

    pub fn workspace(&mut self) -> &mut Workspace {
        &mut self.ws
    }

    pub fn session(&mut self) -> &mut Session {
        &mut self.session
    }

    /// Both at once.
    pub fn parts(&mut self) -> (&mut Workspace, &mut Session) {
        (&mut self.ws, &mut self.session)
    }

    /// The settings as they are now.
    pub fn settings(&self) -> &Settings {
        self.views.setup.settings()
    }

    /// Puts a song first among those opened lately, which is the one that the next start opens.
    pub fn comes_first(&mut self, song: PathBuf) -> std::io::Result<()> {
        self.views.used(Some(song))
    }

    pub fn look(&self) -> Look {
        self.look
    }

    /// The screen in front.
    pub fn in_front(&self) -> Which {
        self.front
    }

    /// The box about unsaved changes is open, for this.
    pub fn asks(&self) -> Option<&Intent> {
        self.question.as_ref().map(|question| &question.intent)
    }

    /// What the status line says.
    pub fn message(&self) -> Option<&str> {
        self.message.as_ref().map(|(text, _)| text.as_str())
    }

    /// A deed that takes long waits for its turn.
    pub fn is_working(&self) -> bool {
        self.job.is_some()
    }

    /// For the title bar: the song's name, or its file's, and a mark if it has changes that no file holds.
    pub fn title(&self) -> String {
        format!("Hum - {}{}", self.song_name(), if self.ws.is_dirty() { " *" } else { "" })
    }

    pub(crate) fn song_name(&self) -> String {
        let title = self.ws.song().title.trim();
        if !title.is_empty() {
            return title.to_owned();
        }
        let file = self.ws.path.as_deref().and_then(|path| path.file_stem());
        file.map_or_else(|| "Untitled".to_owned(), |name| name.to_string_lossy().into_owned())
    }

    /// The user has left, and the song is saved or given up. The driver ends the program.
    pub fn wants_quit(&self) -> bool {
        self.quit
    }

    // For the driver.

    /// The user wants to leave: by the window's own button, say. Asks first if there is something to save.
    pub fn leave(&mut self) {
        self.stale = true;
        if self.question.is_none() {
            self.queue.push_back(Action::Quit);
            self.carry_out();
        }
    }

    /// A key went down, repeats, or came up.
    pub fn key(&mut self, event: &KeyEvent) {
        if !event.down {
            return self.key_up(event);
        }
        self.stale = true;
        if let Some(question) = &self.question {
            if let Some(answer) = question.key(event) {
                self.answer(answer);
            }
            return self.carry_out();
        }
        let mut ours = keys::is_global(event) && (!self.captures_keys() || self.front(|view, _| view.close_menu()) == Some(true));
        if !ours || keys::is_offered(event) {
            self.broken = None;
            if !self.held.iter().any(|held| same_key(held, event)) {
                self.held.push(event.clone());
            }
            ours &= self.front(|view, ctx| view.key(ctx, event)) == Some(false);
        }
        if let Some(command) = keys::global(event).filter(|_| ours) {
            self.command(command);
        }
        self.carry_out();
    }

    fn key_up(&mut self, event: &KeyEvent) {
        if let Some(at) = self.held.iter().position(|held| same_key(held, event)) {
            self.held.remove(at);
            self.stale = true;
            self.front(|view, ctx| view.key(ctx, event));
            self.carry_out();
        }
    }

    /// The keyboard went elsewhere: every key that is down comes up, so that no note hangs.
    pub fn let_go(&mut self) {
        while let Some(held) = self.held.pop() {
            self.stale = true;
            let up = KeyEvent { down: false, repeat: false, text: None, mods: Mods::NONE, ..held };
            self.front(|view, ctx| view.key(ctx, &up));
        }
        self.carry_out();
    }

    /// A mouse event, in pixels of the screen that was drawn last.
    pub fn mouse(&mut self, event: &MouseEvent) {
        let all = self.shown.cells;
        if all.is_empty() {
            return;
        }
        let mine = match event.kind {
            MouseKind::Up(button) => {
                let before = self.pressed.len();
                self.pressed.retain(|down| *down != button);
                before != self.pressed.len()
            }
            _ => self.question.is_none(),
        };
        let cell = (event.x.div_euclid(self.look.font.width()), event.y.div_euclid(self.look.font.height()));
        if let Some(question) = &self.question {
            if let Some(answer) = question.mouse(event, all, cell) {
                self.stale = true;
                self.answer(answer);
            }
        }
        let spot = self.spots.iter().find(|(cells, _)| cells.contains(cell.0, cell.1)).map(|(_, spot)| *spot);
        let taken = mine && self.pressed.is_empty() && spot.is_some_and(|spot| self.point_at_top(spot, event.kind));
        self.stale |= taken;
        if mine && !taken {
            self.stale = true;
            if let MouseKind::Down(button) = event.kind {
                self.broken = None;
                self.pressed.push(button);
            }
            self.front(|view, ctx| view.mouse(ctx, event, view_area(all)));
        }
        self.carry_out();
    }

    /// Lets time pass: hears what the engine noticed, carries out what waits, gives the pumps their turn. `now` is
    /// in seconds since the program started. True if the screen has to be drawn again.
    pub fn tick(&mut self, now: f64) -> bool {
        self.tick_with(now, &mut |_| true)
    }

    /// Like [`tick`](Self::tick). `progress` gets 0 to 1 while a long deed runs, and gives it up by returning false.
    pub fn tick_with(&mut self, now: f64, progress: &mut dyn FnMut(f32) -> bool) -> bool {
        self.now = now;
        // The turn that said it may have taken minutes. Its age counts from when one can read it.
        if let Some((_, at)) = self.message.as_mut().filter(|_| std::mem::take(&mut self.said)) {
            *at = now;
        }
        self.hear();
        self.work(progress);
        self.carry_out();
        self.run_pumps();
        self.session.settle(self.ws.song());
        self.needs_draw()
    }

    fn run_pumps(&mut self) {
        let mut pumps = std::mem::take(&mut self.pumps);
        let mut failures = Vec::new();
        pumps.retain_mut(|pump| match guard(|| pump.turn(self)) {
            Ok(changed) => {
                self.stale |= changed;
                true
            }
            Err(why) => {
                failures.push(why);
                false
            }
        });
        // One of them may have brought another.
        pumps.append(&mut self.pumps);
        self.pumps = pumps;
        for why in failures {
            self.say(format!("A helper beside the screens failed and was stopped: {why}"));
        }
    }

    fn needs_draw(&mut self) -> bool {
        let level = self.ws.link().level(Point::Master);
        self.meter.feed(level, self.now);
        let status = self.ws.link().status();
        let (shown, since) = (&self.shown, self.now - self.shown.at);
        // From its first dimming until a frame has shown it at its dimmest.
        let dims = self.message.as_ref().is_some_and(|(_, said)| {
            let (now, then) = (self.now - said, shown.at - said);
            now > DIMS.start && then < DIMS.end || now > GONE && then <= GONE
        });
        let load = (status.load * 100.0).round() != (shown.status.load * 100.0).round() && since >= LOAD_EVERY;
        let moved = Status { load: 0.0, ..status.clone() } != Status { load: 0.0, ..shown.status.clone() };
        let changed = !Arc::ptr_eq(&shown.song, self.ws.song()) || shown.session != self.session || shown.steps != self.meter.steps();
        self.stale |= changed || moved || load || dims;
        self.stale || status.playing || (self.broken.is_none() && self.front(|view, ctx| view.lively(ctx)) == Some(true))
    }

    // Calls into the screen in front.

    /// What the view asks for is queued, and the session settled. A panic costs the view what it remembered, never
    /// the song: it is thrown away and a fresh one takes its place.
    pub(crate) fn front<R>(&mut self, call: impl FnOnce(&mut dyn View, &mut Ctx) -> R) -> Option<R> {
        let mut actions = Vec::new();
        let mut ctx =
            Ctx { ws: &mut self.ws, session: &mut self.session, theme: &self.theme, actions: &mut actions, now: self.now };
        let view = self.views.get(self.front);
        let result = guard(|| call(view, &mut ctx));
        self.session.settle(self.ws.song());
        match result {
            Ok(value) => {
                self.queue.extend(actions);
                Some(value)
            }
            Err(why) => {
                self.view_failed(&why);
                None
            }
        }
    }

    fn view_failed(&mut self, why: &str) {
        self.views.renew(self.front);
        // The notes it was holding are nobody's now.
        if !self.held.is_empty() {
            self.held.clear();
            self.ws.link().hush();
        }
        self.pressed.clear();
        self.say(format!("The {:?} screen failed and was started anew: {why}", self.front));
    }

    pub(crate) fn captures_keys(&mut self) -> bool {
        self.broken.is_none() && self.front(|view, _| view.captures_keys()) == Some(true)
    }

    /// The view goes out of sight and another comes, or comes `back`. `between` runs when the old one has left.
    pub(crate) fn switch(&mut self, which: Which, back: bool, between: impl FnOnce(&mut Self)) {
        // Whatever is held ends in `leave`: the next view must not hear of it.
        self.front(|view, ctx| view.leave(ctx));
        self.held.clear();
        self.pressed.clear();
        (self.strikes, self.broken) = (0, None);
        between(self);
        self.front = which;
        self.front(|view, ctx| if back { view.come_back(ctx) } else { view.enter(ctx) });
        self.stale = true;
    }

    pub(crate) fn set_look(&mut self, look: Look) {
        self.theme = Theme::by_name(look.theme).unwrap_or(self.theme);
        self.look = Look { theme: self.theme.name, scale: look.scale.clamp(1, 4), font: look.font };
    }

    /// A line for the status bar and the message log.
    pub(crate) fn say(&mut self, text: String) {
        if !text.trim().is_empty() {
            self.views.log(self.now, &text);
            self.message = Some((text, self.now));
            self.said = true;
            self.stale = true;
        }
    }

    // Drawing.

    /// Draws everything, at whatever size the screen has.
    pub fn draw(&mut self, screen: &mut Screen) {
        self.stale = false;
        if let Some(job) = &mut self.job {
            job.drawn = true;
        }
        let status = self.ws.link().status();
        screen.set_font(self.look.font);
        let all = screen.cells();
        self.shown = Shown {
            cells: all,
            song: self.ws.song().clone(),
            session: self.session.clone(),
            status: status.clone(),
            steps: self.meter.steps(),
            at: self.now,
        };
        self.compose(screen, &status);
        if let Some(question) = &self.question {
            question.draw(screen, &self.theme);
        }
        // What the view said while it was drawn, unless it says the same in every frame.
        let said = self.message.as_ref().map(|(text, _)| text.clone());
        self.queue.retain(|action| !matches!(action, Action::Say(text) if Some(text) == said.as_ref()));
        self.carry_out();
    }

    /// A frame of its own beside the one in the window, which does not change: for an assistant that wants to see what
    /// the user sees, and for pictures of any screen (`to_png`, `save_png`) without a window. `None` is what is in
    /// front, with the box about unsaved changes if it is open. Another screen is drawn as it was left.
    pub fn picture(&mut self, which: Option<Which>, width: i32, height: i32) -> Screen {
        let mut screen = Screen::new(width, height);
        screen.set_font(self.look.font);
        let status = self.ws.link().status();
        let which = which.unwrap_or(self.front);
        if which == Which::Help && self.front != Which::Help {
            self.fill_help();
        }
        let front = std::mem::replace(&mut self.front, which);
        let queue = std::mem::take(&mut self.queue);
        // A view that fails here is not one that the user's keys are held in.
        let (held, pressed) = (std::mem::take(&mut self.held), std::mem::take(&mut self.pressed));
        let failing = (self.strikes, self.broken.take());
        let spots = std::mem::take(&mut self.spots);
        self.compose(&mut screen, &status);
        if let Some(question) = self.question.as_ref().filter(|_| front == which) {
            question.draw(&mut screen, &self.theme);
        }
        (self.strikes, self.broken) = failing;
        self.spots = spots;
        (self.held, self.pressed) = (held, pressed);
        (self.queue, self.front) = (queue, front);
        // The view may have taken note of another size than the window's.
        self.stale = true;
        screen
    }

    /// The screen in front between its two lines.
    fn compose(&mut self, screen: &mut Screen, status: &Status) {
        screen.clear(self.theme.background);
        let all = screen.cells();
        self.draw_front(screen, view_area(all));
        self.draw_lines(screen, all, status);
    }

    fn draw_front(&mut self, screen: &mut Screen, area: Cells) {
        if area.is_empty() {
            return;
        }
        let pixels = screen.rect_of(area);
        if self.broken.is_none() {
            let drawn = self.front(|view, ctx| screen.clipped(pixels, |screen| view.draw(ctx, screen, area)));
            screen.set_font(self.look.font);
            if drawn.is_some() {
                self.strikes = 0;
                return;
            }
            // It may have stopped with clips on the screen; this takes them off.
            screen.resize(screen.width(), screen.height());
            screen.clear(self.theme.background);
            self.strikes += 1;
            if self.strikes < 2 {
                return;
            }
            // A fresh one failed as well. Not again until the user does something.
            self.broken = self.message().map(str::to_owned);
        }
        let lines = [self.broken.clone().unwrap_or_default(), "Press a key to try again, or F1 to F12 for another screen.".into()];
        for (row, text) in lines.iter().enumerate() {
            let line = area.line((area.rows / 2 + row as i32).min(area.rows - 1));
            screen.print_in(line, Align::Center, text, self.theme.record, Color::NONE);
        }
    }

    fn draw_lines(&mut self, screen: &mut Screen, all: Cells, status: &Status) {
        if all.is_empty() {
            return;
        }
        let (theme, now) = (self.theme, self.now);
        let view = self.front(|view, _| view.title()).unwrap_or("");
        let name = self.song_name();
        let top = Top {
            view,
            song: self.ws.song(),
            name: &name,
            dirty: self.ws.is_dirty(),
            status,
            session: &self.session,
            level: self.meter.level,
        };
        let message = self.message.as_ref().map(|(text, at)| (text.as_str(), now - at)).filter(|(_, age)| *age <= GONE);
        let length = message.map_or(0, |(text, _)| text.chars().count()) + HINT.len() + 4;
        let hint = if length <= all.cols as usize { HINT } else { SHORT_HINT };
        // Drawn in every frame of every screen: a mistake in here must not end the program.
        let failed = guard(|| {
            let spots = top_line(screen, &theme, all.line(0), &top);
            if all.rows > 1 {
                status_line(screen, &theme, all.line(all.rows - 1), message, hint);
            }
            spots
        });
        let failed = failed.map(|spots| self.spots = spots);
        if failed.is_err() {
            screen.print_in(all.line(0), Align::Left, " HUM", theme.accent, theme.panel);
        }
        // The pixels under the last whole row belong to the status line, for the eye.
        let bottom = screen.rect_of(all).bottom();
        screen.fill_rect(hum_screen::Rect::new(0, bottom, screen.width(), screen.height() - bottom), theme.panel);
    }
}

/// The same key by its place, or by what it does where the place is not known.
fn same_key(a: &KeyEvent, b: &KeyEvent) -> bool {
    if a.physical == Physical::Unknown { b.physical == Physical::Unknown && a.key == b.key } else { a.physical == b.physical }
}
