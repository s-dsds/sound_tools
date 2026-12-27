//! A plugin with nothing but an editor: a plain window that can be resized, and that behaves as the test says.

use clack_extensions::gui::*;
use clack_extensions::params::*;
use clack_plugin::events::event_types::ParamValueEvent;
use clack_plugin::prelude::*;
use std::cell::{Cell, RefCell};
use std::ffi::CStr;
use std::fmt::Write as _;
use std::sync::Mutex;
use x11rb::connection::Connection;
use x11rb::protocol::xproto::{ConfigureWindowAux, ConnectionExt as _, CreateWindowAux, EventMask, GrabMode, ModMask, WindowClass};
use x11rb::rust_connection::RustConnection;

pub const ID: &str = "test.panel";
/// Setting this to one of the values in [`command`] makes the plugin ask the host for something.
pub const COMMAND: u32 = 1;

pub mod command {
    /// 640 by 480.
    pub const RESIZE: u32 = 1;
    pub const HIDE: u32 = 2;
    pub const SHOW: u32 = 3;
    /// The window is gone, says the plugin.
    pub const CLOSED: u32 = 4;
    /// The hints about resizing are others.
    pub const HINTS: u32 = 5;
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Fails {
    Never,
    AtCreate,
    /// After it has made its window.
    AtParent,
    AtShow,
}

#[derive(Clone, Copy, Debug)]
pub struct Manners {
    pub resizable: bool,
    /// It comes only in multiples of this, and no smaller than that.
    pub step: u32,
    /// It listens for all keys, needed or not, as many editors do.
    pub takes_keys: bool,
    /// It has Ctrl+Z to itself, as our own editors do it.
    pub reserves_undo: bool,
    pub fails: Fails,
}

pub const GOOD: Manners = Manners { resizable: true, step: 1, takes_keys: false, reserves_undo: false, fails: Fails::Never };

static MANNERS: Mutex<Manners> = Mutex::new(GOOD);
static HEARD: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// How the panels are from now on. Forgets what was heard.
pub fn behave(manners: Manners) {
    *MANNERS.lock().unwrap() = manners;
    HEARD.lock().unwrap().clear();
}

/// What the host said since the last time.
pub fn heard() -> Vec<String> {
    std::mem::take(&mut HEARD.lock().unwrap())
}

fn hear(what: String) {
    HEARD.lock().unwrap().push(what);
}

fn manners() -> Manners {
    *MANNERS.lock().unwrap()
}

pub struct Panel;

impl Plugin for Panel {
    type AudioProcessor<'a> = Silent;
    type Shared<'a> = Shared<'a>;
    type MainThread<'a> = Main<'a>;

    fn declare_extensions(builder: &mut PluginExtensions<Self>, _: Option<&Shared<'_>>) {
        builder.register::<PluginGui>().register::<PluginParams>();
    }
}

impl DefaultPluginFactory for Panel {
    fn get_descriptor() -> PluginDescriptor {
        PluginDescriptor::new(ID, "Panel")
    }

    fn new_shared(host: HostSharedHandle<'_>) -> Result<Shared<'_>, PluginError> {
        Ok(Shared { host })
    }

    fn new_main_thread<'a>(_: HostMainThreadHandle<'a>, shared: &'a Shared<'a>) -> Result<Main<'a>, PluginError> {
        Ok(Main { shared, size: Cell::new((400, 300)), window: RefCell::new(None) })
    }
}

pub struct Shared<'a> {
    host: HostSharedHandle<'a>,
}

impl<'a> PluginShared<'a> for Shared<'a> {}

pub struct Main<'a> {
    shared: &'a Shared<'a>,
    size: Cell<(u32, u32)>,
    window: RefCell<Option<(RustConnection, u32)>>,
}

impl<'a> PluginMainThread<'a, Shared<'a>> for Main<'a> {}

impl Main<'_> {
    fn make_window(&self, parent: u32) -> Result<(), Box<dyn std::error::Error>> {
        let (x, screen) = x11rb::connect(None)?;
        let white = x.setup().roots[screen].white_pixel;
        let mut listens = EventMask::EXPOSURE;
        if manners().takes_keys {
            listens = listens | EventMask::KEY_PRESS | EventMask::KEY_RELEASE;
        }
        let (window, (width, height)) = (x.generate_id()?, self.size.get());
        let look = CreateWindowAux::new().background_pixel(white).event_mask(listens);
        let (depth, visual) = (x11rb::COPY_DEPTH_FROM_PARENT, x11rb::COPY_FROM_PARENT);
        let (width, height) = (width as u16, height as u16);
        x.create_window(depth, window, parent, 0, 0, width, height, 0, WindowClass::INPUT_OUTPUT, visual, &look)?.check()?;
        x.map_window(window)?.check()?;
        if manners().reserves_undo {
            const Z: u8 = 52;
            x.grab_key(false, window, ModMask::CONTROL, Z, GrabMode::ASYNC, GrabMode::ASYNC)?.check()?;
        }
        *self.window.borrow_mut() = Some((x, window));
        Ok(())
    }
}

impl PluginGuiImpl for Main<'_> {
    fn is_api_supported(&self, configuration: GuiConfiguration) -> bool {
        configuration.api_type == GuiApiType::X11 && !configuration.is_floating
    }

    fn get_preferred_api(&self) -> Option<GuiConfiguration<'_>> {
        Some(GuiConfiguration { api_type: GuiApiType::X11, is_floating: false })
    }

    fn create(&self, _: GuiConfiguration) -> Result<(), PluginError> {
        if manners().fails == Fails::AtCreate { Err(PluginError::Message("not today")) } else { Ok(()) }
    }

    fn destroy(&self) {
        let Some((x, window)) = self.window.borrow_mut().take() else { return };
        let gone = x.destroy_window(window).map(|asked| asked.check().is_err()).unwrap_or(true);
        hear(if gone { "closed too late" } else { "closed" }.to_owned());
    }

    fn set_scale(&self, scale: f64) -> Result<(), PluginError> {
        self.size.set(((400.0 * scale) as u32, (300.0 * scale) as u32));
        Ok(())
    }

    fn get_size(&self) -> Option<GuiSize> {
        let (width, height) = self.size.get();
        Some(GuiSize { width, height })
    }

    fn can_resize(&self) -> bool {
        manners().resizable
    }

    fn adjust_size(&self, size: GuiSize) -> Option<GuiSize> {
        let step = manners().step;
        let fit = |length: u32| (length / step * step).max(step);
        Some(GuiSize { width: fit(size.width), height: fit(size.height) })
    }

    fn set_size(&self, size: GuiSize) -> Result<(), PluginError> {
        hear(format!("size {} {}", size.width, size.height));
        self.size.set((size.width, size.height));
        if let Some((x, window)) = &*self.window.borrow() {
            let _ = x.configure_window(*window, &ConfigureWindowAux::new().width(size.width).height(size.height))?.check();
        }
        Ok(())
    }

    fn set_parent(&self, parent: Window) -> Result<(), PluginError> {
        let parent = parent.as_x11_handle().ok_or(PluginError::Message("no window"))?;
        self.make_window(parent as u32).map_err(|_| PluginError::Message("no window"))?;
        if manners().fails == Fails::AtParent { Err(PluginError::Message("not in there")) } else { Ok(()) }
    }

    fn set_transient(&self, _: Window) -> Result<(), PluginError> {
        Ok(())
    }

    fn suggest_title(&self, _: &str) {}

    fn show(&self) -> Result<(), PluginError> {
        if manners().fails == Fails::AtShow { Err(PluginError::Message("shy")) } else { Ok(()) }
    }

    fn hide(&self) -> Result<(), PluginError> {
        Ok(())
    }
}

impl PluginMainThreadParams for Main<'_> {
    fn count(&self) -> u32 {
        1
    }

    fn get_info(&self, _: u32, writer: &mut ParamInfoWriter) {
        writer.set(&ParamInfo {
            id: ClapId::new(COMMAND), flags: ParamInfoFlags::IS_STEPPED, cookie: Default::default(), name: b"Command",
            module: b"", min_value: 0.0, max_value: 63.0, default_value: 0.0,
        });
    }

    fn get_value(&self, _: ClapId) -> Option<f64> {
        Some(0.0)
    }

    fn value_to_text(&self, _: ClapId, value: f64, writer: &mut ParamDisplayWriter) -> std::fmt::Result {
        write!(writer, "{value}")
    }

    fn text_to_value(&self, _: ClapId, _: &CStr) -> Option<f64> {
        None
    }

    fn flush(&self, input: &InputEvents, _: &mut OutputEvents) {
        let host = &self.shared.host;
        let Some(gui) = host.get_extension::<HostGui>() else { return };
        for event in input.iter().filter_map(|event| event.as_event::<ParamValueEvent>()) {
            match event.value() as u32 {
                command::RESIZE => drop(gui.request_resize(host, 640, 480)),
                command::HIDE => drop(gui.request_hide(host)),
                command::SHOW => drop(gui.request_show(host)),
                command::CLOSED => gui.closed(host, true),
                command::HINTS => gui.resize_hints_changed(host),
                _ => {}
            }
        }
    }
}

/// Never heard, never played.
pub struct Silent;

impl<'a> PluginAudioProcessor<'a, Shared<'a>, Main<'a>> for Silent {
    fn activate(
        _: HostAudioProcessorHandle<'a>, _: &Main<'a>, _: &'a Shared<'a>, _: PluginAudioConfiguration,
    ) -> Result<Self, PluginError> {
        Ok(Self)
    }

    fn process(&mut self, _: Process, _: Audio, _: Events) -> Result<ProcessStatus, PluginError> {
        Ok(ProcessStatus::Sleep)
    }
}

impl PluginAudioProcessorParams for Silent {
    fn flush(&mut self, _: &InputEvents, _: &mut OutputEvents) {}
}
