//! The window: shows an [`App`] and gives it the keys and the mouse, until it is closed.
//!
//! The app stays on the thread that calls [`run`]. The window lives on a thread of baseview's; it gets each frame as
//! a picture and sends back what the user does. So a slow graphics driver never holds up the song, and a window that
//! dies takes nothing with it.

mod face;
mod inner;
mod keyboard;
mod layout;
mod outer;
mod paint;
mod picture;
mod pointer;

use crate::App;
use face::{fitting, Face, Whose};
use inner::{Inner, Message};
use keyboard::Keyboard;
use outer::{Notice, Outer};
use picture::Picture;
use pointer::Pointer;
use std::cell::RefCell;
use std::rc::Rc;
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
/// How often one looks around while nothing moves: half as often as there are frames while something does.
const IDLE: Duration = Duration::from_millis(33);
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
    /// Lent to who tells how far long work is, which may happen in the middle of a turn of the app.
    face: Rc<RefCell<Face>>,
    keyboard: Keyboard,
    pointer: Pointer,
    start: Instant,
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
        let face = Rc::new(RefCell::new(Face::new(inner, outer, screen, scale)));
        let tools = Rc::downgrade(&face);
        app.workspace().watch = Some(Box::new(move |done| {
            // Without a window nobody waits before it.
            let Some(face) = tools.upgrade() else { return true };
            let go_on = face.try_borrow_mut().map_or(true, |mut face| face.working(done, Whose::Tool));
            go_on
        }));
        Ok(Self { face, keyboard, pointer: Pointer::default(), start })
    }

    fn until_closed(&mut self, app: &mut App) -> Result<(), String> {
        let mut wait = Duration::ZERO;
        loop {
            let (messages, notices) = self.face.borrow_mut().news(wait)?;
            for message in messages {
                self.pass_on(app, message);
            }
            for notice in notices {
                self.heed(app, notice)?;
            }
            let draw = self.tick(app);
            if app.wants_quit() {
                return Ok(());
            }
            let mut face = self.face.borrow_mut();
            face.follow_look(app);
            wait = if app.is_working() {
                // It begins with the next turn, and nothing is drawn while it goes on: the frame has to be there.
                face.redraw(app);
                Duration::ZERO
            } else if draw {
                face.draw(app)
            } else {
                IDLE
            };
        }
    }

    fn pass_on(&mut self, app: &mut App, message: Message) {
        match message {
            Message::Key(event) => {
                let group = if self.keyboard.has_groups() { self.face.borrow().outer.group() } else { 0 };
                app.key(&self.keyboard.event(&event, group));
            }
            Message::Mouse(event, when) => {
                let scale = self.face.borrow().scale;
                if let Some(event) = self.pointer.event(&event, when, scale as i32) {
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
        let mut face = self.face.borrow_mut();
        match notice {
            Notice::Close => app.leave(),
            Notice::Focused => face.outer.focus(face.inner.id),
            Notice::Keyboard => {
                if let Some(layout) = face.outer.layout() {
                    self.keyboard.set_layout(layout);
                }
            }
            Notice::Resized => {
                // The frame first and then the size, so that the window never shows an old frame at a new size.
                face.redraw(app);
                face.inner.resize(face.outer.size())?;
            }
        }
        Ok(())
    }

    fn tick(&mut self, app: &mut App) -> bool {
        self.face.borrow_mut().begin(app.look());
        let now = self.start.elapsed().as_secs_f64();
        let draw = app.tick_with(now, &mut |done| self.face.borrow_mut().working(done, Whose::Deed));
        self.face.borrow_mut().outer.set_title(&app.title());
        draw
    }
}
