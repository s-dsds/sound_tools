//! The open windows, and what happens to them.

use crate::fit::{possible, Fit};
use crate::keys::{Held, Key, Layout};
use crate::server::Server;
use crate::{Error, Event, Id, Plugins};
use plugin_host::{EditorSize, Notice, Plugin};
use std::time::Instant;
use x11rb::protocol::xproto::{Mapping, NotifyDetail, NotifyMode, Window};
use x11rb::protocol::{ErrorKind, Event as XEvent};
use x11rb::x11_utils::X11Error;

/// Complaints of the X server that nobody asks for are not kept for ever.
const MOST_ERRORS: usize = 50;

struct Open {
    id: Id,
    window: Window,
    fit: Fit,
    held: Held,
}

/// The windows of the plugins' editors. For the main thread; there is no thread behind it. [`pump`](Self::pump) waits
/// for nothing but a short answer of the X server now and then. Opening and closing, also after a click on the close
/// button, take as long as the plugin needs for that, which may be a moment one can see.
///
/// The program calls [`close`](Self::close) before it drops a plugin. If it forgets that, the next
/// [`pump`](Self::pump) takes the window away. When this is dropped all windows go.
pub struct Editors {
    /// None once the connection is lost.
    server: Option<Server>,
    /// Why, for whoever tries to open a window after that.
    lost: String,
    open: Vec<Open>,
    /// The next `pump` tells these.
    events: Vec<Event>,
    errors: Vec<String>,
    layout: Layout,
    /// It changed. The news comes in a crowd, so it is read again when the next key wants it.
    old_layout: bool,
    owner: Option<Window>,
    scale: f64,
}

impl Editors {
    /// None stands for the display that the environment names. Without one there is an error, and the program goes on
    /// without plugin windows.
    pub fn connect(display: Option<&str>) -> Result<Self, Error> {
        let server = Server::connect(display)?;
        let layout = server.layout().unwrap_or_default();
        Ok(Self {
            server: Some(server),
            lost: String::new(),
            open: Vec::new(),
            events: Vec::new(),
            errors: Vec::new(),
            layout,
            old_layout: false,
            owner: None,
            scale: 1.0,
        })
    }

    /// False once the X server is gone. All windows are closed then, and a new `Editors` is needed for others.
    pub fn is_connected(&self) -> bool {
        self.server.is_some()
    }

    /// The program's main window, by its X11 number: the editors' windows stay above it. Also for those open already.
    pub fn set_owner(&mut self, owner: Option<Window>) {
        self.owner = owner;
        if let Some(server) = &self.server {
            self.open.iter().for_each(|open| server.owner(open.window, owner));
            server.flush();
        }
    }

    /// 2 for twice as many pixels as usual, in all editors. What is no possible scale is ignored.
    pub fn set_scale(&mut self, scale: f64, plugins: &mut dyn Plugins) {
        if !(scale.is_finite() && scale > 0.0) || scale == self.scale {
            return;
        }
        self.scale = scale;
        for at in 0..self.open.len() {
            let Some(plugin) = plugins.plugin(self.open[at].id) else { continue };
            // One that refuses finds out the scale by itself, or has only one.
            if plugin.set_editor_scale(scale).is_ok() {
                if let Some(size) = plugin.editor_size() {
                    self.give_size(at, plugin, size);
                }
            }
        }
        self.server.iter().for_each(Server::flush);
    }

    /// Opens the plugin's editor in a window with this name, or brings the one it has to the front.
    ///
    /// If this fails there is no window, and the plugin's editor is closed.
    pub fn open(&mut self, id: Id, name: &str, plugin: &mut Plugin) -> Result<(), Error> {
        let title = format!("{name} - Hum");
        if let (Some(at), Some(server)) = (self.place(id), &self.server) {
            let window = self.open[at].window;
            // It may have been destroyed a moment ago, or belong to a plugin that had this id before.
            if plugin.is_editor_open() && server.exists(window) {
                server.title(window, &title);
                server.raise(window);
                server.flush();
                return Ok(());
            }
            self.close(id, plugin);
        }
        // Opened by somebody else, somewhere else.
        plugin.close_editor();
        let Some(server) = &self.server else { return Err(Error::NoDisplay(self.lost.clone())) };
        let window = server.create().map_err(|error| Error::Window(error.to_string()))?;
        let size = match plugin.open_editor(window, self.scale) {
            Ok(size) => size,
            Err(error) => {
                server.destroy(window);
                return Err(Error::Plugin(error));
            }
        };
        let size = possible(size);
        server.introduce(window);
        server.title(window, &title);
        server.owner(window, self.owner);
        server.limits(window, size, plugin.editor_can_resize());
        server.resize(window, size);
        server.show(window);
        server.sync();
        self.open.push(Open { id, window, fit: Fit::new(size), held: Held::new() });
        // Old news, if the program was not told yet: it would take it for this window.
        self.events.retain(|event| *event != Event::Closed(id));
        Ok(())
    }

    /// Closes the editor and its window. Does nothing if it is not open. There is no [`Event::Closed`].
    pub fn close(&mut self, id: Id, plugin: &mut Plugin) {
        if let Some(at) = self.place(id) {
            // The editor first: it lives in the window.
            plugin.close_editor();
            self.forget(at);
        }
    }

    pub fn close_all(&mut self, plugins: &mut dyn Plugins) {
        while let Some(open) = self.open.last() {
            if let Some(plugin) = plugins.plugin(open.id) {
                plugin.close_editor();
            }
            self.forget(self.open.len() - 1);
        }
    }

    pub fn is_open(&self, id: Id) -> bool {
        self.place(id).is_some()
    }

    /// What the plugin with this id said. For all its notices, whether they are about its editor or not.
    pub fn hear(&mut self, id: Id, plugin: &mut Plugin, notice: &Notice) {
        let Some(at) = self.place(id) else { return };
        match notice {
            Notice::EditorResize(size) => self.give_size(at, plugin, *size),
            Notice::EditorResizeHintsChanged => self.set_limits(at, plugin),
            Notice::EditorShow(true) => self.server.iter().for_each(|server| server.raise(self.open[at].window)),
            Notice::EditorShow(false) | Notice::EditorClosed => self.lose(at, Some(plugin)),
            _ => {}
        }
    }

    /// Does what there is to do since the last time, and tells what the program should know. To be called once per
    /// frame; with nothing to do it takes a few microseconds.
    pub fn pump(&mut self, plugins: &mut dyn Plugins) -> Vec<Event> {
        for at in (0..self.open.len()).rev() {
            let plugin = plugins.plugin(self.open[at].id);
            if !plugin.as_ref().is_some_and(|plugin| plugin.is_editor_open()) {
                self.lose(at, plugin);
            }
        }
        // While the user drags a border there are many sizes in one frame, and only the last one counts.
        let mut sizes: Vec<(Window, EditorSize)> = Vec::new();
        while let Some(event) = self.next_event() {
            if let XEvent::ConfigureNotify(event) = event {
                sizes.retain(|(window, _)| *window != event.window);
                sizes.push((event.window, EditorSize { width: event.width.into(), height: event.height.into() }));
            } else {
                self.handle(event, plugins);
            }
        }
        if self.server.is_none() {
            (0..self.open.len()).rev().for_each(|at| self.lose(at, plugins.plugin(self.open[at].id)));
        }
        let now = Instant::now();
        for (window, size) in sizes {
            self.follow(window, size, now, plugins);
        }
        self.look_after(now);
        self.server.iter().for_each(Server::flush);
        std::mem::take(&mut self.events)
    }

    /// What the X server refused, for a log. There should be nothing.
    pub fn take_errors(&mut self) -> Vec<String> {
        std::mem::take(&mut self.errors)
    }

    fn place(&self, id: Id) -> Option<usize> {
        self.open.iter().position(|open| open.id == id)
    }

    fn next_event(&mut self) -> Option<XEvent> {
        match self.server.as_ref()?.event() {
            Ok(event) => event,
            Err(error) => {
                self.lost = error.to_string();
                self.server = None;
                None
            }
        }
    }

    fn handle(&mut self, event: XEvent, plugins: &mut dyn Plugins) {
        let of = |window: Window| self.open.iter().position(|open| open.window == window);
        match event {
            XEvent::KeyPress(event) => {
                let Some(at) = of(event.event) else { return };
                if std::mem::take(&mut self.old_layout) {
                    self.layout = self.server.as_ref().and_then(Server::layout).unwrap_or_default();
                }
                let (state, code) = (event.state.into(), event.detail);
                let (symbol, mods) = (self.layout.symbol(code, state), self.layout.mods(state));
                let key = self.open[at].held.press(Key { code, symbol, mods, down: true, repeat: false });
                self.events.push(Event::Key(self.open[at].id, key));
            }
            XEvent::KeyRelease(event) => {
                let Some(at) = of(event.event) else { return };
                let mods = self.layout.mods(event.state.into());
                let key = self.open[at].held.release(event.detail, mods);
                self.events.extend(key.map(|key| Event::Key(self.open[at].id, key)));
            }
            // Not if somebody takes the keyboard for a moment, as for a shortcut, or if the editor in here has it now:
            // the keys are still down then, and `look_after` sees when they come up.
            XEvent::FocusOut(event) if event.mode != NotifyMode::GRAB && event.detail != NotifyDetail::INFERIOR => {
                let Some(at) = of(event.event) else { return };
                self.let_go(at);
            }
            XEvent::ClientMessage(message) => {
                let Some(at) = of(message.window) else { return };
                if self.server.as_ref().is_some_and(|server| server.is_delete(&message)) {
                    self.lose(at, plugins.plugin(self.open[at].id));
                }
            }
            XEvent::DestroyNotify(event) => {
                let Some(at) = of(event.window) else { return };
                self.lose(at, plugins.plugin(self.open[at].id));
            }
            XEvent::XkbMapNotify(_) | XEvent::XkbNewKeyboardNotify(_) => self.old_layout = true,
            XEvent::MappingNotify(event) if event.request != Mapping::POINTER => self.old_layout = true,
            XEvent::Error(error) => self.refused(&error),
            _ => {}
        }
    }

    /// The X server says that this window has this size.
    fn follow(&mut self, window: Window, size: EditorSize, now: Instant, plugins: &mut dyn Plugins) {
        let Some(open) = self.open.iter_mut().find(|open| open.window == window) else { return };
        if !open.fit.window_is(size, now) {
            return;
        }
        if let Some(plugin) = plugins.plugin(open.id).filter(|plugin| plugin.editor_can_resize()) {
            let got = plugin.resize_editor(size).ok().or_else(|| plugin.editor_size());
            open.fit.editor_is(got.map_or(open.fit.editor(), possible));
        }
    }

    /// What is due by the clock.
    fn look_after(&mut self, now: Instant) {
        let Some(server) = &self.server else { return };
        for open in &mut self.open {
            if let Some(size) = open.fit.settle(now) {
                server.resize(open.window, size);
            }
            if open.held.wants_a_look(now) {
                let up = server.keys_down().map(|down| open.held.look(&down)).unwrap_or_default();
                self.events.extend(up.into_iter().map(|key| Event::Key(open.id, key)));
            }
        }
    }

    /// The editor gets this size, or the nearest it can have, and the window fits itself to it.
    fn give_size(&mut self, at: usize, plugin: &mut Plugin, size: EditorSize) {
        let got = plugin.resize_editor(size).ok().or_else(|| plugin.editor_size());
        let Some(size) = got.map(possible) else { return };
        self.open[at].fit.editor_is(size);
        // First what is allowed, or the window manager may hold the window to the old size.
        self.set_limits(at, plugin);
        self.server.iter().for_each(|server| server.resize(self.open[at].window, size));
    }

    fn set_limits(&self, at: usize, plugin: &Plugin) {
        let (window, size) = (self.open[at].window, self.open[at].fit.editor());
        self.server.iter().for_each(|server| server.limits(window, size, plugin.editor_can_resize()));
    }

    /// The window goes, and the program did not ask for it.
    fn lose(&mut self, at: usize, plugin: Option<&mut Plugin>) {
        if let Some(plugin) = plugin {
            plugin.close_editor();
        }
        let id = self.forget(at);
        self.events.push(Event::Closed(id));
    }

    fn forget(&mut self, at: usize) -> Id {
        self.let_go(at);
        let open = self.open.remove(at);
        if let Some(server) = &self.server {
            server.destroy(open.window);
            server.sync();
        }
        open.id
    }

    fn let_go(&mut self, at: usize) {
        let open = &mut self.open[at];
        self.events.extend(open.held.release_all().map(|key| Event::Key(open.id, key)));
    }

    fn refused(&mut self, error: &X11Error) {
        // Whatever we asked of a window before we knew that it was gone.
        let late = error.error_kind == ErrorKind::Window && !self.open.iter().any(|open| open.window == error.bad_value);
        if !late && self.errors.len() < MOST_ERRORS {
            self.errors.push(format!("{error:?}"));
        }
    }
}

impl Drop for Editors {
    fn drop(&mut self) {
        while !self.open.is_empty() {
            self.forget(0);
        }
    }
}
