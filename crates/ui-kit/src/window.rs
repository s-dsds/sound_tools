//! Opens a window and runs an [`App`] in it.
//!
//! The window can be embedded in a host-provided parent or stand on its own. On Linux it runs on
//! its own thread, so an [`App`] must only share thread-safe state with the rest of the plugin.

use crate::closing::{Ending, Window};
use crate::geom::{Pos, Rect};
use crate::input::{Input, Key};
use crate::kept::Kept;
use crate::keyboard::{Keys, Shortcut};
use crate::paint::{Canvas, Fonts, Painter};
use crate::pointer::{Pointer, Pointing};
use crate::theme::Theme;
use crate::ui::{Ui, UiState};
use baseview::dpi::LogicalSize;
use baseview::gl::{GlConfig, GlContext, Profile};
use baseview::host::Host;
use baseview::{
    DropData, DropEffect, Event, EventStatus, HandlerError, MouseButton, MouseCursor, MouseEvent, ParentWindowHandle,
    ScrollDelta, TimerHandle, WindowContext, WindowHandler, WindowSettings, WindowSize, WindowWaker,
};
use femtovg::renderer::OpenGl;
use keyboard_types::{KeyState, Modifiers, NamedKey};
use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

const REGULAR_FONT: &[u8] = include_bytes!("../assets/Inter-Regular.ttf");
const BOLD_FONT: &[u8] = include_bytes!("../assets/Inter-SemiBold.ttf");
/// How often [`App::poll`] runs.
const POLL_INTERVAL: Duration = Duration::from_millis(33);

/// An editor. It describes its whole interface every frame.
pub trait App: 'static {
    fn frame(&mut self, ui: &mut Ui);

    /// Called about 30 times a second. Return true when something the window shows has changed
    /// outside of user input, to get a new frame.
    fn poll(&mut self) -> bool {
        false
    }

    /// The keys this app needs even while the host has the keyboard, that is while no text field and
    /// no menu is open. The host does not get them as long as the pointer is over the window. Asked
    /// once, when the window opens; for what only a page uses there are [`Ui::own_keys`] and
    /// [`Ui::own_shortcuts`].
    fn own_keys(&self) -> &'static [Shortcut] {
        &[]
    }
}

/// Requests a new frame from any thread.
#[derive(Clone)]
pub struct Waker {
    window: WindowWaker,
    /// Set when the first frame begins.
    ///
    /// Nobody may ask for a redraw before that, and nobody needs to: the first frame comes by
    /// itself. baseview (0.4.2, X11) sends such an early request while the window is not mapped
    /// yet and does not listen for the answer; it then waits for it forever and the window stays
    /// blank.
    drawing: Arc<AtomicBool>,
    /// Asks the next frame to begin with empty hands: see [`Waker::let_go`].
    let_go: Arc<AtomicBool>,
}

impl Waker {
    pub fn wake(&self) {
        if self.drawing.load(Ordering::SeqCst) {
            self.window.request_redraw();
        }
    }

    /// Takes everything out of the user's hand: from the next frame on no button is down until
    /// one is pressed anew, and what was being dragged ends without counting as a click.
    ///
    /// For a window that has just been hidden. It goes on drawing, but the release of the button
    /// never reaches it.
    pub fn let_go(&self) {
        self.let_go.store(true, Ordering::SeqCst);
        self.wake();
    }
}

/// What a pretend user does before the snapshot is taken, one thing per frame.
#[cfg(feature = "snapshot")]
#[derive(Clone, Debug, PartialEq)]
pub enum Act {
    /// Moves the pointer there, in logical pixels.
    Move(Pos),
    Press,
    Release,
    /// Both at once: the second press of a double click.
    Double,
    RightPress,
    Wheel(f32),
    Shift(bool),
    Alt(bool),
    Ctrl(bool),
    /// The middle button, down or up.
    Middle(bool),
    Type(String),
    Key(Key),
    /// Does nothing for a frame.
    Wait,
}

#[cfg(feature = "snapshot")]
impl Act {
    fn apply(&self, input: &mut Input) {
        match self {
            Act::Move(to) => {
                input.mouse_delta = input.mouse_delta + (*to - input.mouse);
                input.mouse = *to;
                input.mouse_in = true;
            }
            Act::Press | Act::Double => {
                input.pressed = true;
                input.down = true;
                input.double = *self == Act::Double;
            }
            Act::Release => {
                input.released = true;
                input.down = false;
            }
            Act::RightPress => input.right_pressed = true,
            Act::Wheel(y) => input.wheel.y += y,
            Act::Shift(on) => input.shift = *on,
            Act::Alt(on) => input.alt = *on,
            Act::Ctrl(on) => input.ctrl = *on,
            Act::Middle(on) => input.middle_down = *on,
            Act::Type(text) => input.text.push_str(text),
            Act::Key(key) => input.keys.push(*key),
            Act::Wait => {}
        }
    }
}

/// Save the window's contents to a PNG after a few frames, then close it.
#[cfg(feature = "snapshot")]
#[derive(Clone, Debug)]
pub struct Snapshot {
    pub path: std::path::PathBuf,
    /// Frame (starting at 1) to capture.
    pub frame: u64,
}

pub struct WindowOptions {
    pub title: String,
    /// Initial size in logical pixels.
    pub width: f32,
    pub height: f32,
    pub min_size: Option<(f32, f32)>,
    pub resizable: bool,
    /// Window to embed into. `None` opens a standalone window.
    pub parent: Option<ParentWindowHandle>,
    /// Create the window only once a parent is given with `Window::set_parent`.
    pub wait_for_parent: bool,
    /// Scale to use when the platform does not report one.
    pub fallback_scale: Option<f64>,
    pub theme: Theme,
    #[cfg(feature = "snapshot")]
    pub snapshot: Option<Snapshot>,
    /// Played before the snapshot, from the third frame on; the real pointer is then ignored.
    #[cfg(feature = "snapshot")]
    pub script: Vec<Act>,
}

impl Default for WindowOptions {
    fn default() -> Self {
        Self {
            title: String::new(),
            width: 800.0,
            height: 600.0,
            min_size: None,
            resizable: false,
            parent: None,
            wait_for_parent: false,
            fallback_scale: None,
            theme: Theme::default(),
            #[cfg(feature = "snapshot")]
            snapshot: None,
            #[cfg(feature = "snapshot")]
            script: Vec::new(),
        }
    }
}

/// Opens a window running the app built by `make_app`. Dropping the returned handle closes it and waits for its thread.
pub fn open<A: App>(
    options: WindowOptions,
    host: Option<Host>,
    make_app: impl FnOnce(Waker) -> A + Send + 'static,
) -> Result<Window, baseview::Error> {
    // femtovg anti-aliases in the shader, so no multisampling; it needs a stencil buffer.
    let gl_config = GlConfig { version: (3, 2), profile: Profile::Core, stencil_bits: 8, samples: None, srgb: false, ..GlConfig::default() };
    let mut settings = WindowSettings::new()
        .with_title(options.title.clone())
        .with_size(LogicalSize::new(f64::from(options.width), f64::from(options.height)))
        .with_resizable(options.resizable)
        .with_wait_for_parent(options.wait_for_parent)
        .with_fallback_scale_factor(options.fallback_scale)
        .with_gl_config(gl_config);
    if let Some((w, h)) = options.min_size {
        settings = settings.with_min_size(LogicalSize::new(f64::from(w), f64::from(h)));
    }
    settings.parent = options.parent.clone();
    let embedded = options.parent.is_some();

    let theme = options.theme.clone();
    #[cfg(feature = "snapshot")]
    let snapshot = options.snapshot.clone();
    #[cfg(feature = "snapshot")]
    let script: std::collections::VecDeque<Act> = options.script.iter().cloned().collect();
    let (alive, ending) = Ending::new();
    let window = baseview::Window::create_with_host(
        settings,
        move |ctx: WindowContext| -> Result<Handler<A>, HandlerError> {
            // Elsewhere the window has no thread of its own: this one goes on after it.
            #[cfg(target_os = "linux")]
            alive.stay();
            #[cfg(not(target_os = "linux"))]
            drop(alive);
            let gl = ctx.gl_context().ok_or_else(|| HandlerError::from(SetupError("no OpenGL context")))?;
            // SAFETY: the context belongs to this window and is only ever used on the thread
            // running this handler; it is released again at the end of every use.
            unsafe { gl.make_current() }.map_err(|e| HandlerError::from_boxed(Box::new(e)))?;
            // SAFETY: the loader returns pointers from the context made current just above.
            let renderer = unsafe { OpenGl::new_from_function(|name| gl.get_proc_address_from_str(name)) };
            let built = renderer.and_then(Canvas::new).and_then(|mut canvas| {
                let fonts = Fonts { regular: canvas.add_font_mem(REGULAR_FONT)?, bold: canvas.add_font_mem(BOLD_FONT)? };
                Ok((canvas, fonts))
            });
            // SAFETY: see above.
            let _ = unsafe { gl.make_not_current() };
            let (canvas, fonts) = built.map_err(|e| HandlerError::from_boxed(Box::new(e)))?;

            let (drawing, let_go) = (Arc::new(AtomicBool::new(false)), Arc::new(AtomicBool::new(false)));
            let app = make_app(Waker { window: ctx.waker(), drawing: Arc::clone(&drawing), let_go: Arc::clone(&let_go) });
            let keys = Keys::new(&ctx, embedded, app.own_keys());
            let timer = ctx.create_timer(POLL_INTERVAL).ok();
            let now = Instant::now();
            Ok(Handler {
                state: RefCell::new(State {
                    canvas,
                    fonts,
                    kept: Kept::default(),
                    app,
                    ui: UiState::default(),
                    input: Input::default(),
                    theme,
                    size: ctx.size(),
                    started: now,
                    last_frame: now,
                    pointer: Pointer::default(),
                    keys,
                    cursor: MouseCursor::Default,
                    drawing,
                    let_go,
                    frame: 0,
                    #[cfg(feature = "snapshot")]
                    snapshot,
                    #[cfg(feature = "snapshot")]
                    scripted: !script.is_empty(),
                    #[cfg(feature = "snapshot")]
                    script,
                    #[cfg(feature = "snapshot")]
                    settle: 0,
                    #[cfg(feature = "snapshot")]
                    closing: false,
                }),
                gl,
                ctx,
                _timer: timer,
            })
        },
        host,
    )?;
    Ok(Window::new(window, ending))
}

#[derive(Debug)]
struct SetupError(&'static str);

impl std::fmt::Display for SetupError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.0)
    }
}

impl std::error::Error for SetupError {}

struct State<A> {
    canvas: Canvas,
    fonts: Fonts,
    /// What is on the screen.
    kept: Kept,
    app: A,
    ui: UiState,
    input: Input,
    theme: Theme,
    size: WindowSize,
    started: Instant,
    last_frame: Instant,
    /// Where the pointer and its button come in: a frame gets no more than one press or release.
    pointer: Pointer,
    /// Whether we have the keyboard or the host.
    keys: Keys,
    drawing: Arc<AtomicBool>,
    let_go: Arc<AtomicBool>,
    cursor: MouseCursor,
    frame: u64,
    #[cfg(feature = "snapshot")]
    snapshot: Option<Snapshot>,
    #[cfg(feature = "snapshot")]
    script: std::collections::VecDeque<Act>,
    /// There was a script: real pointer and keyboard events are ignored.
    #[cfg(feature = "snapshot")]
    scripted: bool,
    /// Frames drawn since the script ended.
    #[cfg(feature = "snapshot")]
    settle: u32,
    /// The snapshot is taken and the window asked to close; stop scheduling frames.
    #[cfg(feature = "snapshot")]
    closing: bool,
}

struct Handler<A> {
    state: RefCell<State<A>>,
    gl: GlContext,
    ctx: WindowContext,
    _timer: Option<TimerHandle>,
}

impl<A: App> WindowHandler for Handler<A> {
    fn draw(&self) -> Result<(), HandlerError> {
        let Ok(mut guard) = self.state.try_borrow_mut() else { return Ok(()) };
        let s = &mut *guard;
        let (width, height) = (s.size.physical.width.max(1), s.size.physical.height.max(1));
        let scale = s.size.scale_factor as f32;

        let now = Instant::now();
        s.input.dt = now.duration_since(s.last_frame).as_secs_f32().min(0.25);
        s.input.time = now.duration_since(s.started).as_secs_f64();
        s.last_frame = now;
        s.frame += 1;
        // Before the app looks at anything, so a change it misses asks for the next frame.
        s.drawing.store(true, Ordering::SeqCst);
        if s.let_go.swap(false, Ordering::SeqCst) {
            s.input.let_go();
            s.pointer.let_go(&mut s.input);
        }
        #[cfg(feature = "snapshot")]
        if s.scripted && s.frame >= 3 {
            match s.script.pop_front() {
                Some(act) => act.apply(&mut s.input),
                None => s.settle += 1,
            }
        }

        // SAFETY: only this thread uses the context; it is released below.
        unsafe { self.gl.make_current() }.map_err(|e| HandlerError::from_boxed(Box::new(e)))?;
        s.canvas.set_size(width, height, 1.0);
        s.canvas.reset();
        s.canvas.scale(scale, scale);
        s.kept.begin(scale);
        {
            let bounds = Rect::new(0.0, 0.0, width as f32 / scale, height as f32 / scale);
            let painter = Painter { canvas: &s.canvas, fonts: s.fonts, kept: &mut s.kept, clip: None };
            let mut ui = Ui::new(painter, &s.input, &s.theme, bounds, &mut s.ui);
            s.app.frame(&mut ui);
            ui.finish();
        }
        s.kept.show(&mut s.canvas, s.fonts, width, height, s.theme.bg);
        s.canvas.flush();

        #[cfg(feature = "snapshot")]
        if s.snapshot.as_ref().is_some_and(|snap| snap.frame <= s.frame) && (!s.scripted || s.settle >= 2) {
            if let Some(snap) = s.snapshot.take() {
                match s.canvas.screenshot() {
                    Ok(image) => {
                        if let Err(e) = write_png(&snap.path, &image) {
                            eprintln!("snapshot failed: {e}");
                        }
                        // The same frame painted whole must look the same.
                        s.kept.forget();
                        s.kept.show(&mut s.canvas, s.fonts, width, height, s.theme.bg);
                        s.canvas.flush();
                        if let Ok(whole) = s.canvas.screenshot() {
                            // See-through edges round a little differently when painted in parts.
                            let far = |a: u8, b: u8| a.abs_diff(b) > 4;
                            let off: Vec<usize> = image.pixels().zip(whole.pixels()).enumerate().filter(|(_, (a, b))| far(a.r, b.r) || far(a.g, b.g) || far(a.b, b.b)).map(|(i, _)| i).collect();
                            if let Some(first) = off.first() {
                                let (x, y) = (first % image.width(), first / image.width());
                                eprintln!("snapshot: {} pixels were not repainted when they changed, the first at {x},{y}", off.len());
                            }
                        }
                    }
                    Err(e) => eprintln!("snapshot failed: {e:?}"),
                }
                s.closing = true;
                self.ctx.request_close();
            }
        }

        let swapped = self.gl.swap_buffers();
        // SAFETY: see above.
        let _ = unsafe { self.gl.make_not_current() };
        swapped.map_err(|e| HandlerError::from_boxed(Box::new(e)))?;

        s.keys.after_frame(&self.ctx, &s.ui, s.input.pressed);
        s.input.end_frame();
        let more = s.pointer.next(&mut s.input);
        if s.ui.cursor != s.cursor {
            s.cursor = s.ui.cursor;
            let _ = self.ctx.set_mouse_cursor(s.cursor);
        }
        #[cfg(feature = "snapshot")]
        let animate = (s.ui.redraw || more || s.snapshot.is_some()) && !s.closing;
        #[cfg(not(feature = "snapshot"))]
        let animate = s.ui.redraw || more;
        if animate {
            self.ctx.request_redraw();
        }
        Ok(())
    }

    fn resized(&self, new_size: WindowSize) -> Result<(), HandlerError> {
        let drawn = self.state.try_borrow_mut().is_ok_and(|mut s| {
            s.size = new_size;
            s.drawing.load(Ordering::SeqCst)
        });
        if drawn {
            self.ctx.request_redraw();
        }
        Ok(())
    }

    fn on_timer(&self, _timer: &TimerHandle) {
        #[cfg(feature = "snapshot")]
        if self.state.try_borrow().is_ok_and(|s| s.closing) {
            return;
        }
        let changed = self.state.try_borrow_mut().is_ok_and(|mut s| {
            s.keys.tick();
            // Not before the first frame: see `Waker::drawing`.
            s.drawing.load(Ordering::SeqCst) && s.app.poll()
        });
        if changed {
            self.ctx.request_redraw();
        }
    }

    fn on_event(&self, event: Event) -> EventStatus {
        let Ok(mut guard) = self.state.try_borrow_mut() else { return EventStatus::Ignored };
        let s = &mut *guard;
        #[cfg(feature = "snapshot")]
        if s.scripted {
            return EventStatus::Ignored;
        }
        let scale = s.size.scale_factor as f32;
        let input = &mut s.input;
        let status = match event {
            Event::Mouse(mouse) => match mouse {
                MouseEvent::CursorMoved { position, modifiers } => {
                    set_modifiers(input, modifiers);
                    input.mouse_in = true;
                    s.pointer.take(input, Pointing::Move(logical(scale, position.x, position.y)));
                    EventStatus::Captured
                }
                MouseEvent::ButtonPressed { button, modifiers } => {
                    set_modifiers(input, modifiers);
                    match button {
                        MouseButton::Left => {
                            s.pointer.take(input, Pointing::Press(Instant::now()));
                            s.keys.pressed(&self.ctx);
                        }
                        MouseButton::Right => input.right_pressed = true,
                        MouseButton::Middle => input.middle_down = true,
                        _ => {}
                    }
                    EventStatus::Captured
                }
                MouseEvent::ButtonReleased { button, modifiers } => {
                    set_modifiers(input, modifiers);
                    if button == MouseButton::Left {
                        s.pointer.take(input, Pointing::Release);
                    }
                    if button == MouseButton::Middle {
                        input.middle_down = false;
                    }
                    EventStatus::Captured
                }
                MouseEvent::WheelScrolled { delta, modifiers } => {
                    set_modifiers(input, modifiers);
                    let (x, y) = match delta {
                        ScrollDelta::Lines { x, y } => (x, y),
                        ScrollDelta::Pixels { x, y } => (x / 40.0, y / 40.0),
                    };
                    input.wheel = input.wheel + Pos::new(x, y);
                    EventStatus::Captured
                }
                MouseEvent::CursorEntered => {
                    input.mouse_in = true;
                    EventStatus::Captured
                }
                MouseEvent::CursorLeft => {
                    input.mouse_in = false;
                    EventStatus::Captured
                }
                drag @ (MouseEvent::DragEntered { .. }
                | MouseEvent::DragMoved { .. }
                | MouseEvent::DragLeft
                | MouseEvent::DragDropped { .. }) => fold_drag(input, scale, drag),
                _ => EventStatus::Ignored,
            },
            Event::Keyboard(key) => {
                set_modifiers(input, key.modifiers);
                if key.state == KeyState::Down {
                    let shortcut = key.modifiers.intersects(Modifiers::CONTROL | Modifiers::META | Modifiers::ALT);
                    match &key.key {
                        keyboard_types::Key::Character(text) => {
                            if text == " " {
                                input.keys.push(Key::Space);
                            }
                            let typed = text.chars().next().filter(|_| text.chars().count() == 1);
                            if let Some(c) = s.keys.letter(key.code).filter(|_| shortcut).or(typed) {
                                input.keys.push(Key::Char(c.to_ascii_lowercase()));
                            }
                            if !shortcut {
                                input.text.push_str(&s.keys.typed(text, key.modifiers));
                            }
                        }
                        keyboard_types::Key::Named(named) => {
                            let mapped = match named {
                                NamedKey::Enter => Some(Key::Enter),
                                NamedKey::Escape => Some(Key::Escape),
                                NamedKey::Backspace => Some(Key::Backspace),
                                NamedKey::Delete => Some(Key::Delete),
                                NamedKey::ArrowLeft => Some(Key::Left),
                                NamedKey::ArrowRight => Some(Key::Right),
                                NamedKey::ArrowUp => Some(Key::Up),
                                NamedKey::ArrowDown => Some(Key::Down),
                                NamedKey::Tab => Some(Key::Tab),
                                NamedKey::Home => Some(Key::Home),
                                NamedKey::End => Some(Key::End),
                                _ => None,
                            };
                            input.keys.extend(mapped);
                        }
                    }
                }
                // Leave keys to the host (transport, shortcuts) unless a text box is using them.
                if s.ui.wants_keyboard() {
                    EventStatus::Captured
                } else {
                    EventStatus::Ignored
                }
            }
            // Losing keyboard focus says nothing about the mouse button: window managers and
            // hosts move focus around during a click, and the platform still delivers the
            // release to the window that got the press. Ending the drag here made every knob,
            // slider and point undraggable in hosts that do that.
            Event::Window(_) => EventStatus::Ignored,
            _ => EventStatus::Ignored,
        };
        self.ctx.request_redraw();
        status
    }
}

fn logical(scale: f32, x: f64, y: f64) -> Pos {
    Pos::new(x as f32 / scale, y as f32 / scale)
}

fn move_to(input: &mut Input, scale: f32, x: f64, y: f64, modifiers: Modifiers) {
    let pos = logical(scale, x, y);
    input.mouse_delta = input.mouse_delta + (pos - input.mouse);
    input.mouse = pos;
    input.mouse_in = true;
    set_modifiers(input, modifiers);
}

/// Folds a drag-and-drop event into `input` and says whether the window takes the drop. Only
/// files count; anything else is refused.
fn fold_drag(input: &mut Input, scale: f32, event: MouseEvent) -> EventStatus {
    match event {
        MouseEvent::DragEntered { position, modifiers, data } | MouseEvent::DragMoved { position, modifiers, data } => {
            move_to(input, scale, position.x, position.y, modifiers);
            if matches!(data, DropData::Files(_)) {
                input.drag = Some(input.mouse);
                EventStatus::AcceptDrop(DropEffect::Copy)
            } else {
                input.drag = None;
                EventStatus::Ignored
            }
        }
        MouseEvent::DragLeft => {
            input.drag = None;
            EventStatus::Captured
        }
        MouseEvent::DragDropped { position, modifiers, data } => {
            move_to(input, scale, position.x, position.y, modifiers);
            input.drag = None;
            match data {
                DropData::Files(files) => {
                    input.dropped.extend(files);
                    input.drop_pos = input.mouse;
                    EventStatus::AcceptDrop(DropEffect::Copy)
                }
                _ => EventStatus::Ignored,
            }
        }
        _ => EventStatus::Ignored,
    }
}

fn set_modifiers(input: &mut Input, modifiers: Modifiers) {
    input.shift = modifiers.contains(Modifiers::SHIFT);
    input.ctrl = modifiers.intersects(Modifiers::CONTROL | Modifiers::META);
    input.alt = modifiers.contains(Modifiers::ALT);
}

#[cfg(feature = "snapshot")]
fn write_png(path: &std::path::Path, image: &femtovg::imgref::ImgVec<femtovg::rgb::RGBA8>) -> Result<(), Box<dyn std::error::Error>> {
    let file = std::io::BufWriter::new(std::fs::File::create(path)?);
    let mut encoder = png::Encoder::new(file, image.width() as u32, image.height() as u32);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header()?;
    let mut bytes = Vec::with_capacity(image.width() * image.height() * 4);
    for px in image.pixels() {
        // The window is opaque; ignore whatever alpha the framebuffer holds.
        bytes.extend_from_slice(&[px.r, px.g, px.b, 255]);
    }
    writer.write_image_data(&bytes)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use baseview::dpi::PhysicalPosition;

    fn files(names: &[&str]) -> DropData {
        DropData::Files(names.iter().map(Into::into).collect())
    }

    fn at(x: f64, y: f64) -> PhysicalPosition<f64> {
        PhysicalPosition::new(x, y)
    }

    #[test]
    fn hovering_files_are_followed_in_logical_pixels_and_accepted() {
        let mut input = Input::default();
        let entered = MouseEvent::DragEntered { position: at(200.0, 100.0), modifiers: Modifiers::empty(), data: files(&["a.wav"]) };
        assert_eq!(fold_drag(&mut input, 2.0, entered), EventStatus::AcceptDrop(DropEffect::Copy));
        assert_eq!(input.drag, Some(Pos::new(100.0, 50.0)));
        let moved = MouseEvent::DragMoved { position: at(300.0, 100.0), modifiers: Modifiers::empty(), data: files(&["a.wav"]) };
        fold_drag(&mut input, 2.0, moved);
        assert_eq!(input.drag, Some(Pos::new(150.0, 50.0)));
        fold_drag(&mut input, 2.0, MouseEvent::DragLeft);
        assert_eq!(input.drag, None);
    }

    #[test]
    fn a_drop_hands_over_the_files_once_and_ends_the_drag() {
        let mut input = Input { drag: Some(Pos::new(1.0, 1.0)), ..Input::default() };
        let dropped = MouseEvent::DragDropped { position: at(40.0, 20.0), modifiers: Modifiers::empty(), data: files(&["a.wav", "b.flac"]) };
        assert_eq!(fold_drag(&mut input, 2.0, dropped), EventStatus::AcceptDrop(DropEffect::Copy));
        assert_eq!(input.drag, None);
        assert_eq!(input.dropped.len(), 2);
        assert_eq!(input.drop_pos, Pos::new(20.0, 10.0));
        input.end_frame();
        assert!(input.dropped.is_empty());
    }

    #[test]
    fn dragged_things_that_are_not_files_are_refused() {
        let mut input = Input::default();
        let entered = MouseEvent::DragEntered { position: at(5.0, 5.0), modifiers: Modifiers::empty(), data: DropData::None };
        assert_eq!(fold_drag(&mut input, 1.0, entered), EventStatus::Ignored);
        assert_eq!(input.drag, None);
        let dropped = MouseEvent::DragDropped { position: at(5.0, 5.0), modifiers: Modifiers::empty(), data: DropData::None };
        assert_eq!(fold_drag(&mut input, 1.0, dropped), EventStatus::Ignored);
        assert!(input.dropped.is_empty());
    }
}
