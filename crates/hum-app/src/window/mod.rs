//! The window: shows an [`App`] and gives it the keys and the mouse, until it is closed.
//!
//! The app stays on the thread that calls [`run`]. The window lives on a thread of baseview's; it gets each frame as
//! a picture and sends back what the user does. So a slow graphics driver never holds up the song, and a window that
//! dies takes nothing with it.

mod inner;
mod keyboard;
mod layout;
mod outer;
mod paint;
mod picture;
mod pointer;

use crate::App;
use hum_screen::Screen;
use inner::{Inner, Message};
use keyboard::Keyboard;
use outer::{Notice, Outer};
use picture::Picture;
use pointer::Pointer;
use std::sync::mpsc::RecvTimeoutError;
use std::time::{Duration, Instant};

pub use inner::Frame;
pub use keyboard::key_event;

/// How the window is to be.
#[derive(Default)]
pub struct Options {
    /// Its first size in window pixels. None: 1600 by 1000 times the scale, less on a smaller screen.
    pub size: Option<(u32, u32)>,
    /// Is given each frame as OpenGL drew it, on the window's thread. For tests: reading it back takes time.
    pub spy: Option<Box<dyn FnMut(Frame) + Send>>,
    /// Is given the numbers of the window and of the one inside it that has the keys, each time it is opened. The first
    /// one is the owner of the plugins' windows, which stay above it.
    pub opened: Option<Box<dyn FnMut(u32, u32)>>,
}

const WANTED: (u32, u32) = (1600, 1000);
const LEAST: (u32, u32) = (640, 400);
/// Sixty frames a second while something moves; half as many looks around while nothing does.
const FRAME: Duration = Duration::from_millis(16);
const IDLE: Duration = Duration::from_millis(33);
/// After so many frames in a row that all looked the same, a view that wants one after the other gets fewer: a meter
/// in silence. The first one that differs brings them back.
const ALIKE: u32 = 30;
const CALM: Duration = Duration::from_millis(50);
/// A window that keeps dying is given up after so many times in a row.
const TRIES: u32 = 3;

/// Opens a window and runs the app in it until the user leaves. An error means that there is no window (any more);
/// the app and its song are as they were, and unsaved changes are still unsaved.
pub fn run(app: &mut App, mut options: Options) -> Result<(), String> {
    let start = Instant::now();
    let mut failures = 0;
    loop {
        let opened = Instant::now();
        let ended = Run::open(app, start, &mut options).and_then(|mut run| run.until_closed(app));
        // Whatever was held down in a window that is gone will not come up there.
        app.let_go();
        let Err(why) = ended else { return Ok(()) };
        if opened.elapsed() > Duration::from_secs(60) {
            failures = 0;
        }
        failures += 1;
        if failures >= TRIES {
            return Err(why);
        }
        std::thread::sleep(Duration::from_millis(200));
    }
}

/// One open window.
struct Run {
    // The one inside goes first.
    inner: Inner,
    outer: Outer,
    screen: Screen,
    scale: u32,
    keyboard: Keyboard,
    pointer: Pointer,
    start: Instant,
    drawn: Option<Instant>,
    /// Frames since the last one that looked different.
    alike: u32,
    /// What came in while a long deed was going on, for later.
    waiting: Vec<Message>,
}

fn times(size: (u32, u32), scale: u32) -> (u32, u32) {
    (size.0 * scale, size.1 * scale)
}

impl Run {
    fn open(app: &mut App, start: Instant, options: &mut Options) -> Result<Self, String> {
        let look = app.look();
        let scale = look.scale.max(1) as u32;
        let cell = (look.font.width() as u32, look.font.height() as u32);
        let mut outer = Outer::open(options.size, times(WANTED, scale), times(LEAST, scale), times(cell, scale))?;
        outer.set_title(&app.title());
        let keyboard = Keyboard::new(outer.layout());
        let mut screen = fitting(outer.size(), scale);
        app.tick(start.elapsed().as_secs_f64());
        app.draw(&mut screen);
        let mut first = Picture::default();
        first.take(&screen, scale);
        let inner = Inner::open(&outer, outer.size(), first, options.spy.take())?;
        outer.show()?;
        if let Some(opened) = &mut options.opened {
            opened(outer.id.get(), inner.id);
        }
        let (pointer, drawn, waiting) = (Pointer::default(), Some(Instant::now()), Vec::new());
        Ok(Self { inner, outer, screen, scale, keyboard, pointer, start, drawn, alike: 0, waiting })
    }

    fn until_closed(&mut self, app: &mut App) -> Result<(), String> {
        let mut wait = Duration::ZERO;
        loop {
            match self.inner.messages.recv_timeout(wait) {
                Ok(message) => self.waiting.push(message),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return Err("The window went away.".into()),
            }
            self.waiting.extend(self.inner.messages.try_iter());
            for message in std::mem::take(&mut self.waiting) {
                self.pass_on(app, message);
            }
            for notice in self.outer.notices()? {
                self.heed(app, notice)?;
            }
            let draw = self.tick(app);
            if app.wants_quit() {
                return Ok(());
            }
            self.follow_look(app)?;
            wait = if draw { self.draw(app) } else { IDLE };
        }
    }

    fn pass_on(&mut self, app: &mut App, message: Message) {
        match message {
            Message::Key(event) => {
                let group = if self.keyboard.has_groups() { self.outer.group() } else { 0 };
                app.key(&self.keyboard.event(&event, group));
            }
            Message::Mouse(event, when) => {
                if let Some(event) = self.pointer.event(&event, when, self.scale as i32) {
                    app.mouse(&event);
                }
            }
            Message::Unfocused => {
                self.keyboard.let_go();
                app.let_go();
            }
        }
    }

    fn heed(&mut self, app: &mut App, notice: Notice) -> Result<(), String> {
        match notice {
            Notice::Close => app.leave(),
            Notice::Focused => self.outer.focus(self.inner.id),
            Notice::Keyboard => {
                if let Some(layout) = self.outer.layout() {
                    self.keyboard.set_layout(layout);
                }
            }
            Notice::Resized => {
                // The frame first and then the size, so that the window never shows an old frame at a new size.
                self.redraw(app);
                self.inner.resize(self.outer.size())?;
            }
        }
        Ok(())
    }

    /// Another scale means another number of pixels in the same window.
    fn follow_look(&mut self, app: &mut App) -> Result<(), String> {
        let scale = app.look().scale.max(1) as u32;
        if scale != self.scale {
            self.scale = scale;
            self.outer.set_least(times(LEAST, scale));
            self.redraw(app);
        }
        Ok(())
    }

    /// While a long deed goes on, the last row tells how far it is, and Esc gives it up.
    fn tick(&mut self, app: &mut App) -> bool {
        let now = self.start.elapsed().as_secs_f64();
        let look = app.look();
        let (inner, screen, waiting, scale) = (&self.inner, &mut self.screen, &mut self.waiting, self.scale);
        let mut shown = Instant::now();
        let mut given_up = false;
        let draw = app.tick_with(now, &mut |done| {
            for message in inner.messages.try_iter() {
                match &message {
                    Message::Key(key) if key.code == keyboard_types::Code::Escape => given_up |= key.state.is_down(),
                    // Presses are for the screen as it will be afterwards, and nobody can see that yet.
                    Message::Key(key) if key.state.is_down() => {}
                    Message::Mouse(baseview::MouseEvent::ButtonPressed { .. }, _) => {}
                    _ => waiting.push(message),
                }
            }
            if shown.elapsed() >= Duration::from_millis(100) {
                shown = Instant::now();
                say_progress(screen, look, done, given_up);
                inner.show(screen, scale);
            }
            !given_up
        });
        self.outer.set_title(&app.title());
        draw
    }

    /// Draws, but not more often than the eye can follow; returns how long to wait for the next turn.
    fn draw(&mut self, app: &mut App) -> Duration {
        let since = self.drawn.map_or(FRAME, |drawn| drawn.elapsed());
        if since < FRAME {
            return FRAME - since;
        }
        self.redraw(app);
        if self.alike < ALIKE { FRAME } else { CALM }
    }

    fn redraw(&mut self, app: &mut App) {
        let (w, h) = self.outer.size();
        let size = ((w / self.scale) as i32, (h / self.scale) as i32);
        if (self.screen.width(), self.screen.height()) != size {
            self.screen = fitting((w, h), self.scale);
        }
        app.draw(&mut self.screen);
        self.alike = if self.inner.show(&self.screen, self.scale) { 0 } else { self.alike.saturating_add(1) };
        self.drawn = Some(Instant::now());
    }
}

fn fitting(window: (u32, u32), scale: u32) -> Screen {
    Screen::new((window.0 / scale) as i32, (window.1 / scale) as i32)
}

fn say_progress(screen: &mut Screen, look: hum_ui::Look, done: f32, given_up: bool) {
    screen.set_font(look.font);
    let theme = hum_screen::Theme::by_name(look.theme).unwrap_or_default();
    let row = hum_screen::Cells::new(0, screen.rows() - 1, screen.cols(), 1);
    let percent = if done.is_finite() { (done.clamp(0.0, 1.0) * 100.0) as i32 } else { 0 };
    let text = if given_up { "Giving up...".into() } else { format!("Working... {percent}%   Esc gives up") };
    screen.fill_cells(row, ' ', theme.text, theme.panel);
    screen.print(1, row.row, &text, theme.text, theme.panel);
}
