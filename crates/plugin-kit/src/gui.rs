//! Hosts a ui-kit editor through the CLAP GUI extension.
//!
//! A plugin keeps one [`Gui`] in its main-thread state and forwards the methods of
//! `PluginGuiImpl` (and `on_main_thread`) to it, by hand or with
//! [`impl_plugin_gui!`](crate::impl_plugin_gui).

use clack_extensions::gui::{GuiApiType, GuiConfiguration, GuiSize, HostGui, Window as ClapWindow};
use clack_plugin::prelude::*;
use std::cell::RefCell;
use std::sync::{Arc, Mutex};
use ui_kit::baseview::host::{Host, HostCallbacks, HostMainThreadCaller};
use ui_kit::baseview::{HandlerError, ParentWindowHandle, Window, WindowSize};
use ui_kit::{App, Waker, WindowOptions};

#[doc(hidden)]
pub mod __private {
    pub use clack_extensions::gui::{GuiConfiguration, GuiSize, PluginGuiImpl, Window};
    pub use clack_plugin::prelude::PluginError;
}

/// Implements `PluginGuiImpl` for a plugin's main-thread type by forwarding every call to a
/// [`Gui`] it owns.
///
/// ```ignore
/// plugin_kit::impl_plugin_gui!(MainThread<'_>, |this| {
///     gui: this.gui,
///     host: this.shared.host,
///     // Optional: runs when the host hides the window.
///     on_hide: this.shared.core.release_pointer(),
///     // Optional: runs after the window is gone.
///     on_destroy: this.shared.core.set_waker(None),
/// });
/// ```
///
/// `this` stands for `self` in the expressions (a macro cannot hand `self` to its caller's code).
#[macro_export]
macro_rules! impl_plugin_gui {
    ($ty:ty, |$this:ident| { gui: $gui:expr, host: $host:expr $(, on_hide: $on_hide:expr)? $(, on_destroy: $on_destroy:expr)? $(,)? }) => {
        impl $crate::gui::__private::PluginGuiImpl for $ty {
            fn is_api_supported(&self, configuration: $crate::gui::__private::GuiConfiguration) -> bool {
                let $this = self;
                $gui.is_api_supported(configuration)
            }

            fn get_preferred_api(&self) -> Option<$crate::gui::__private::GuiConfiguration<'_>> {
                let $this = self;
                $gui.get_preferred_api()
            }

            fn create(&self, configuration: $crate::gui::__private::GuiConfiguration) -> Result<(), $crate::gui::__private::PluginError> {
                let $this = self;
                $gui.create(configuration, $host)
            }

            fn destroy(&self) {
                let $this = self;
                $gui.destroy();
                $($on_destroy;)?
            }

            fn set_scale(&self, scale: f64) -> Result<(), $crate::gui::__private::PluginError> {
                let $this = self;
                $gui.set_scale(scale)
            }

            fn get_size(&self) -> Option<$crate::gui::__private::GuiSize> {
                let $this = self;
                $gui.get_size()
            }

            fn set_size(&self, size: $crate::gui::__private::GuiSize) -> Result<(), $crate::gui::__private::PluginError> {
                let $this = self;
                $gui.set_size(size)
            }

            fn set_parent(&self, window: $crate::gui::__private::Window) -> Result<(), $crate::gui::__private::PluginError> {
                let $this = self;
                $gui.set_parent(window)
            }

            fn set_transient(&self, window: $crate::gui::__private::Window) -> Result<(), $crate::gui::__private::PluginError> {
                let $this = self;
                $gui.set_transient(window)
            }

            fn suggest_title(&self, title: &str) {
                let $this = self;
                $gui.suggest_title(title);
            }

            fn show(&self) -> Result<(), $crate::gui::__private::PluginError> {
                let $this = self;
                $gui.show()
            }

            fn hide(&self) -> Result<(), $crate::gui::__private::PluginError> {
                let $this = self;
                let result = $gui.hide();
                $($on_hide;)?
                result
            }
        }
    };
}

/// The host handle with its lifetime erased, so window callbacks can hold it.
///
/// Only ever stored inside the [`Window`] created by [`Gui`], which `Gui` destroys in
/// [`Gui::destroy`] and on drop: both happen before the host destroys the plugin instance, so
/// the handle never outlives the host it points to.
#[derive(Clone, Copy)]
struct ErasedHost(HostSharedHandle<'static>);

impl ErasedHost {
    /// # Safety
    /// The returned value must be dropped before the plugin instance is destroyed.
    unsafe fn new(host: HostSharedHandle<'_>) -> Self {
        // SAFETY: only the lifetime changes; the caller upholds the contract above.
        Self(unsafe { std::mem::transmute::<HostSharedHandle<'_>, HostSharedHandle<'static>>(host) })
    }
}

struct MainThreadCaller(ErasedHost);

impl HostMainThreadCaller for MainThreadCaller {
    fn call_main_thread(&mut self) {
        // Answered in `Gui::on_main_thread`.
        self.0 .0.request_callback();
    }
}

struct Callbacks {
    host: ErasedHost,
    gui: Option<HostGui>,
    logical: bool,
}

impl HostCallbacks for Callbacks {
    fn request_resize(&mut self, new_size: WindowSize) -> Result<(), HandlerError> {
        let Some(gui) = &self.gui else { return Ok(()) };
        let (w, h) = native_size(new_size, self.logical);
        gui.request_resize(&self.host.0, w, h).map_err(|e| HandlerError::from_boxed(Box::new(e)))
    }

    fn destroyed(&mut self) {
        if let Some(gui) = &self.gui {
            gui.closed(&self.host.0, true);
        }
    }
}

fn native_size(size: WindowSize, logical: bool) -> (u32, u32) {
    if logical {
        (size.logical.width.round() as u32, size.logical.height.round() as u32)
    } else {
        (size.physical.width, size.physical.height)
    }
}

struct State {
    created: bool,
    floating: bool,
    /// The API measures windows in logical pixels (macOS) rather than physical ones.
    logical: bool,
    scale: f64,
    title: String,
    host: Option<ErasedHost>,
    window: Option<Window>,
    /// The window's waker, once its thread has made the editor.
    waker: Arc<Mutex<Option<Waker>>>,
}

pub struct Gui<A: App> {
    width: f32,
    height: f32,
    make: Arc<dyn Fn(Waker) -> A + Send + Sync>,
    state: RefCell<State>,
}

impl<A: App> Gui<A> {
    /// `make` builds the editor each time the host opens the window. It runs on the window's
    /// thread, which on Linux is not the host's main thread.
    pub fn new(title: &str, width: f32, height: f32, make: impl Fn(Waker) -> A + Send + Sync + 'static) -> Self {
        Self {
            width,
            height,
            make: Arc::new(make),
            state: RefCell::new(State {
                created: false,
                floating: false,
                logical: false,
                scale: 1.0,
                title: title.to_owned(),
                host: None,
                window: None,
                waker: Arc::default(),
            }),
        }
    }

    pub fn is_api_supported(&self, configuration: GuiConfiguration) -> bool {
        GuiApiType::default_for_current_platform().is_some_and(|api| api == configuration.api_type)
    }

    pub fn get_preferred_api(&self) -> Option<GuiConfiguration<'static>> {
        Some(GuiConfiguration { api_type: GuiApiType::default_for_current_platform()?, is_floating: false })
    }

    pub fn create(&self, configuration: GuiConfiguration, host: HostSharedHandle<'_>) -> Result<(), PluginError> {
        if !self.is_api_supported(configuration) {
            return Err(PluginError::Message("unsupported window API"));
        }
        let mut s = self.state.borrow_mut();
        s.window = None;
        s.created = true;
        s.floating = configuration.is_floating;
        s.logical = configuration.api_type.uses_logical_size();
        // SAFETY: the handle is dropped in `destroy` / `Drop`, before the plugin instance goes away.
        s.host = Some(unsafe { ErasedHost::new(host) });
        Ok(())
    }

    pub fn destroy(&self) {
        let mut s = self.state.borrow_mut();
        s.window = None;
        s.waker = Arc::default();
        s.host = None;
        s.created = false;
    }

    pub fn set_scale(&self, scale: f64) -> Result<(), PluginError> {
        let mut s = self.state.borrow_mut();
        if scale.is_finite() && scale > 0.0 {
            s.scale = scale;
            if let Some(window) = &s.window {
                let _ = window.suggest_fallback_scale_factor(scale);
            }
        }
        Ok(())
    }

    pub fn get_size(&self) -> Option<GuiSize> {
        let s = self.state.borrow();
        let (width, height) = match &s.window {
            Some(window) if window.is_open() => native_size(window.size(), s.logical),
            _ => {
                let scale = if s.logical { 1.0 } else { s.scale };
                ((f64::from(self.width) * scale).round() as u32, (f64::from(self.height) * scale).round() as u32)
            }
        };
        Some(GuiSize { width, height })
    }

    /// The editor has a fixed size; the host is told so through `can_resize`.
    pub fn set_size(&self, _size: GuiSize) -> Result<(), PluginError> {
        Ok(())
    }

    pub fn set_parent(&self, parent: ClapWindow) -> Result<(), PluginError> {
        let parent = ParentWindowHandle::from_window(&parent);
        self.open(Some(parent))
    }

    pub fn set_transient(&self, _window: ClapWindow) -> Result<(), PluginError> {
        Ok(())
    }

    pub fn suggest_title(&self, title: &str) {
        self.state.borrow_mut().title = title.to_owned();
    }

    pub fn show(&self) -> Result<(), PluginError> {
        let needs_window = {
            let s = self.state.borrow();
            s.created && s.floating && s.window.is_none()
        };
        if needs_window {
            self.open(None)?;
        }
        match &self.state.borrow().window {
            Some(window) => window.show().map_err(|_| PluginError::Message("cannot show the editor window")),
            None => Err(PluginError::Message("the editor window has no parent yet")),
        }
    }

    /// Hides the window. It goes on drawing, but hears no more of the mouse: whatever that held
    /// is let go of.
    pub fn hide(&self) -> Result<(), PluginError> {
        let s = self.state.borrow();
        if let Some(window) = &s.window {
            let _ = window.hide();
            let waker = s.waker.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            if let Some(waker) = waker.as_ref() {
                waker.let_go();
            }
        }
        Ok(())
    }

    /// Forward the plugin's `on_main_thread` here: the window uses it to reach the main thread.
    pub fn on_main_thread(&self) {
        if let Ok(s) = self.state.try_borrow() {
            if let Some(window) = &s.window {
                window.host_main_thread_callback();
            }
        }
    }

    fn open(&self, parent: Option<ParentWindowHandle>) -> Result<(), PluginError> {
        let (host, options) = {
            let mut s = self.state.borrow_mut();
            let Some(host) = s.host.filter(|_| s.created) else {
                return Err(PluginError::Message("the editor was not created"));
            };
            s.window = None;
            let options = WindowOptions {
                title: s.title.clone(),
                width: self.width,
                height: self.height,
                parent,
                fallback_scale: Some(s.scale),
                ..WindowOptions::default()
            };
            (host, options)
        };
        let callbacks = Callbacks { host, gui: host.0.get_extension::<HostGui>(), logical: self.state.borrow().logical };
        let window_host = Host::new().with_main_thread(MainThreadCaller(host)).with_callbacks(callbacks);
        let make = Arc::clone(&self.make);
        let shared: Arc<Mutex<Option<Waker>>> = Arc::default();
        self.state.borrow_mut().waker = Arc::clone(&shared);
        // The window may call back into `request_resize` while it is being created, so no borrow
        // of `state` is held across this call.
        let window = ui_kit::open(options, Some(window_host), move |waker| {
            *shared.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(waker.clone());
            make(waker)
        })
        .map_err(|e| {
            eprintln!("cannot open the editor window: {e}");
            PluginError::Message("cannot open the editor window")
        })?;
        self.state.borrow_mut().window = Some(window);
        Ok(())
    }
}
