//! The part of the window that is drawn on and that gets the keys and the mouse: baseview's.
//!
//! baseview runs it on a thread of its own. That thread knows nothing of the app: it shows the picture that is
//! handed to it and passes on what the user does.

use super::paint::Painter;
use super::picture::Picture;
use crate::guard::guard;
use baseview::dpi::PhysicalSize;
use baseview::gl::{GlConfig, GlContext, Profile};
use baseview::{
    DamageArea, Event, EventStatus, HandlerError, MouseEvent, ParentWindowHandle, PlatformHandle, Window, WindowContext, WindowEvent,
    WindowHandler, WindowSettings, WindowSize, WindowWaker,
};
use keyboard_types::KeyboardEvent;
use raw_window_handle::{HasDisplayHandle, HasWindowHandle, RawDisplayHandle, RawWindowHandle};
use std::cell::{Cell, RefCell};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};
use x11rb::protocol::xkb::{BoolCtrl, ConnectionExt as _, PerClientFlag, ID};
use x11rb::xcb_ffi::XCBConnection;

/// What the user does in the window.
pub enum Message {
    Key(KeyboardEvent),
    Mouse(MouseEvent, Instant),
    /// The keyboard went elsewhere.
    Unfocused,
}

/// One frame as it went to the window, read back from OpenGL: for tests.
pub struct Frame {
    /// In window pixels.
    pub width: u32,
    pub height: u32,
    /// Red, green, blue, alpha, row by row from the top.
    pub pixels: Vec<u8>,
}

pub type Spy = Box<dyn FnMut(Frame) + Send>;

/// What both threads hold.
#[derive(Default)]
struct Shared {
    picture: Mutex<Picture>,
    /// Set when the first frame begins. baseview (0.4.2, X11) answers a request for a frame that comes before it by
    /// never drawing at all.
    drawing: AtomicBool,
}

impl Shared {
    fn picture(&self) -> MutexGuard<'_, Picture> {
        // A thread that panicked with it in hand left at worst a picture that is half new.
        self.picture.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

pub struct Inner {
    window: Option<Window>,
    waker: WindowWaker,
    shared: Arc<Shared>,
    pub messages: mpsc::Receiver<Message>,
    /// The window's number on the X server.
    pub id: u32,
    /// Nothing ever comes; it is cut off when the window's thread is at its end.
    thread: mpsc::Receiver<()>,
}

/// How long to wait for that. It takes some milliseconds.
const ENDING: Duration = Duration::from_secs(3);

thread_local! {
    /// Goes with the window's thread, after all that belongs to the window.
    static ALIVE: RefCell<Option<mpsc::Sender<()>>> = const { RefCell::new(None) };
}

impl Inner {
    /// Opens it inside a window of ours, showing this picture.
    pub fn open(parent: &impl HasWindowHandle, size: (u32, u32), first: Picture, spy: Option<Spy>) -> Result<Self, String> {
        let gl = GlConfig { version: (3, 2), profile: Profile::Core, depth_bits: 0, stencil_bits: 0, srgb: false, ..GlConfig::default() };
        let mut settings = WindowSettings::new()
            .with_title("Hum")
            .with_size(PhysicalSize::new(size.0, size.1))
            .with_resizable(true)
            .with_gl_config(gl);
        settings.parent = Some(ParentWindowHandle::from_window(parent));

        let shared = Arc::new(Shared { picture: Mutex::new(first), ..Shared::default() });
        let (sender, messages) = mpsc::channel();
        let (tell_id, id) = mpsc::channel();
        let theirs = Arc::clone(&shared);
        let (alive, thread) = mpsc::channel();
        let make = move |ctx: WindowContext| {
            ALIVE.set(Some(alive));
            let _ = tell_id.send(window_number(&ctx.platform_handle()));
            one_release(&ctx.platform_handle());
            Handler::new(ctx, theirs, sender, spy)
        };
        let window = guard(|| Window::create(settings, make)).and_then(|made| made.map_err(|why| why.to_string()));
        let window = window.map_err(|why| format!("The window could not be opened: {why}"))?;
        let id = id.try_recv().ok().flatten().ok_or("The window has no number.")?;
        let inner = Self { waker: window.waker(), window: Some(window), shared, messages, id, thread };
        inner.with(|window| window.show())?;
        Ok(inner)
    }

    /// Hands a frame over. Nothing is shown again if it is the same as the last one: then this gives false.
    pub fn show(&self, screen: &hum_screen::Screen, scale: u32) -> bool {
        let new = self.shared.picture().take(screen, scale);
        if new && self.shared.drawing.load(Ordering::SeqCst) {
            self.waker.request_redraw();
        }
        new
    }

    pub fn resize(&self, size: (u32, u32)) -> Result<(), String> {
        self.with(|window| window.resize(PhysicalSize::new(size.0, size.1)))
    }

    fn with(&self, call: impl FnOnce(&Window) -> Result<(), baseview::Error>) -> Result<(), String> {
        let window = self.window.as_ref().ok_or("The window is closed.")?;
        call(window).map_err(|why| format!("The window went away: {why}"))
    }
}

impl Drop for Inner {
    fn drop(&mut self) {
        // baseview passes a panic of its thread on to whoever closes the window. The song is worth more.
        let window = self.window.take();
        let _ = guard(|| drop(window));
        // Now and then baseview does not wait for its thread. If the program ends while that thread still puts OpenGL
        // away, the two get in each other's way and the program crashes.
        let _ = self.thread.recv_timeout(ENDING);
    }
}

struct Handler {
    painter: RefCell<Painter>,
    shared: Arc<Shared>,
    sender: mpsc::Sender<Message>,
    spy: RefCell<Option<Spy>>,
    size: Cell<(i32, i32)>,
    /// The window lost its contents or changed its size: the picture has to be shown again though it is not new.
    damaged: Cell<bool>,
    gl: GlContext,
    ctx: WindowContext,
}

impl Handler {
    fn new(ctx: WindowContext, shared: Arc<Shared>, sender: mpsc::Sender<Message>, spy: Option<Spy>) -> Result<Self, HandlerError> {
        let gl = ctx.gl_context().ok_or_else(|| Failed::error("no OpenGL".into()))?;
        let painter = with_context(&gl, || {
            // SAFETY: the context was just made current, the functions are looked up in it, and the painter is only
            // used within `with_context`.
            unsafe { Painter::new(|name| gl.get_proc_address(name)) }
        })?;
        let size = pixels(ctx.size());
        let painter = RefCell::new(painter);
        Ok(Self { painter, shared, sender, spy: RefCell::new(spy), size: Cell::new(size), damaged: Cell::new(true), gl, ctx })
    }

    fn paint(&self) -> Result<(), HandlerError> {
        let mut painter = self.painter.try_borrow_mut().map_err(|_| Failed::error("drawn while drawing".into()))?;
        // Before the picture is looked at, so that a change it misses asks for the next frame.
        self.shared.drawing.store(true, Ordering::SeqCst);
        let mut picture = self.shared.picture();
        let news = picture.news();
        if news == super::picture::News::Nothing && !self.damaged.get() {
            return Ok(());
        }
        with_context(&self.gl, || {
            let scale = picture.scale.max(1) as i32;
            // SAFETY: the context is current within `with_context`.
            unsafe {
                painter.upload(&picture, news);
                // The app may go on with the next frame while this one is shown.
                drop(picture);
                painter.show(self.size.get(), scale);
                if let Some(error) = painter.error() {
                    return Err(format!("OpenGL says {error:#x}"));
                }
            }
            if let Some(spy) = self.spy.borrow_mut().as_mut() {
                let (width, height) = self.size.get();
                // SAFETY: as above.
                let pixels = unsafe { painter.read((width, height)) };
                spy(Frame { width: width as u32, height: height as u32, pixels });
            }
            self.gl.swap_buffers().map_err(|why| why.to_string())
        })?;
        self.damaged.set(false);
        Ok(())
    }
}

/// Runs something with the context current on this thread, and lets go of it again.
fn with_context<R>(gl: &GlContext, call: impl FnOnce() -> Result<R, String>) -> Result<R, HandlerError> {
    // SAFETY: the context belongs to this window, whose one thread this is: nobody else uses it at the same time.
    unsafe { gl.make_current() }.map_err(|why| Failed::error(why.to_string()))?;
    let result = guard(call);
    // SAFETY: as above.
    let _ = unsafe { gl.make_not_current() };
    result.and_then(|result| result).map_err(Failed::error)
}

fn pixels(size: WindowSize) -> (i32, i32) {
    (size.physical.width.min(32_000) as i32, size.physical.height.min(32_000) as i32)
}

impl WindowHandler for Handler {
    fn draw(&self) -> Result<(), HandlerError> {
        self.paint()
    }

    fn damage(&self, _area: DamageArea) {
        self.damaged.set(true);
    }

    fn resized(&self, size: WindowSize) -> Result<(), HandlerError> {
        self.size.set(pixels(size));
        self.damaged.set(true);
        Ok(())
    }

    fn on_event(&self, event: Event) -> EventStatus {
        let message = match event {
            Event::Keyboard(key) => Message::Key(key),
            Event::Mouse(mouse) => {
                if matches!(mouse, MouseEvent::ButtonPressed { .. }) && !self.ctx.has_focus() {
                    let _ = self.ctx.focus();
                }
                Message::Mouse(mouse, Instant::now())
            }
            Event::Window(WindowEvent::Unfocused) => Message::Unfocused,
            _ => return EventStatus::Ignored,
        };
        // Nobody listens any more: the window is about to close.
        let _ = self.sender.send(message);
        EventStatus::Captured
    }
}

fn window_number(handle: &PlatformHandle) -> Option<u32> {
    match handle.window_handle().ok()?.as_raw() {
        RawWindowHandle::Xcb(window) => Some(window.window.get()),
        _ => None,
    }
}

/// Has the server send a key that is held as one press after the other, with a single release when it comes up.
/// Otherwise it sends a release before each repeat, and a note that is held would start over and over.
fn one_release(handle: &PlatformHandle) -> Option<()> {
    let RawDisplayHandle::Xcb(display) = handle.display_handle().ok()?.as_raw() else { return None };
    let raw = display.connection?.as_ptr();
    // SAFETY: baseview gives out the pointer of the open connection its window lives on, and `handle` owns a share of
    // it for longer than `conn` lives, which does not close it (`false`). An XCB connection may have several users.
    let conn = unsafe { XCBConnection::from_raw_xcb_connection(raw, false) }.ok()?;
    conn.xkb_use_extension(1, 0).ok()?.reply().ok()?;
    let (keyboard, repeat, none) = (u16::from(ID::USE_CORE_KBD), PerClientFlag::DETECTABLE_AUTO_REPEAT, BoolCtrl::from(0u32));
    conn.xkb_per_client_flags(keyboard, repeat, repeat, none, none, none).ok()?.reply().ok()?;
    Some(())
}

#[derive(Debug)]
struct Failed(String);

impl Failed {
    fn error(why: String) -> HandlerError {
        HandlerError::from(Failed(why))
    }
}

impl std::fmt::Display for Failed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Failed {}
