//! The plugin's own window. X11 only for now.

use super::Plugin;
use crate::{EditorSize, Error, Result};
use clack_extensions::gui::{GuiApiType, GuiConfiguration, GuiSize, PluginGui, Window};
use std::ffi::CString;

fn x11(is_floating: bool) -> GuiConfiguration<'static> {
    GuiConfiguration { api_type: GuiApiType::X11, is_floating }
}

impl Plugin {
    fn gui(&self) -> Result<PluginGui> {
        self.offers.gui.ok_or(Error::NotOffered("an editor"))
    }

    fn open_gui(&self) -> Result<PluginGui> {
        self.gui().and_then(|gui| if self.editor_open { Ok(gui) } else { Err(Error::Refused("since its editor is not open")) })
    }

    /// Whether [`open_editor`](Self::open_editor) can work.
    pub fn has_embedded_editor(&self) -> bool {
        self.gui().is_ok_and(|gui| self.call(|p| gui.is_api_supported(p, x11(false))))
    }

    /// Whether [`open_floating_editor`](Self::open_floating_editor) can work.
    pub fn has_floating_editor(&self) -> bool {
        self.gui().is_ok_and(|gui| self.call(|p| gui.is_api_supported(p, x11(true))))
    }

    /// Opens the editor inside the X11 window with this id. The window should then get the size that is returned,
    /// and must live until the editor is closed.
    pub fn open_editor(&mut self, window: u32, scale: f64) -> Result<EditorSize> {
        self.create_editor(x11(false), scale)?;
        let gui = self.open_gui()?;
        // SAFETY: the caller keeps the window; if it does not, the X server says so, and memory is not at stake.
        let parent = self.call(|p| unsafe { gui.set_parent(p, Window::from_x11_handle(window.into())) });
        self.finish_opening(parent.map_err(|_| Error::Refused("the window for its editor")))
    }

    /// Opens the editor in a window of its own, which stays above `over` if that is given.
    pub fn open_floating_editor(&mut self, title: &str, over: Option<u32>, scale: f64) -> Result<EditorSize> {
        self.create_editor(x11(true), scale)?;
        let gui = self.open_gui()?;
        if let Some(over) = over {
            // SAFETY: as above. Not every plugin does this, and it is no reason to have no editor.
            let _ = self.call(|p| unsafe { gui.set_transient(p, Window::from_x11_handle(over.into())) });
        }
        if let Ok(title) = CString::new(title) {
            self.call(|p| gui.suggest_title(p, &title));
        }
        self.finish_opening(Ok(()))
    }

    fn create_editor(&mut self, configuration: GuiConfiguration, scale: f64) -> Result<()> {
        let gui = self.gui()?;
        if self.editor_open {
            return Err(Error::Refused("since its editor is already open"));
        }
        if !self.call(|p| gui.is_api_supported(p, configuration)) {
            return Err(Error::NotOffered("this kind of editor"));
        }
        self.call(|p| gui.create(p, configuration)).map_err(|_| Error::Refused("to open its editor"))?;
        self.editor_open = true;
        // A plugin that finds out the scale by itself says no here.
        let _ = self.call(|p| gui.set_scale(p, scale));
        Ok(())
    }

    fn finish_opening(&mut self, so_far: Result<()>) -> Result<EditorSize> {
        let shown = so_far.and_then(|()| self.show_editor()).and_then(|()| {
            self.editor_size().ok_or(Error::Refused("to tell the size of its editor"))
        });
        if shown.is_err() {
            self.close_editor();
        }
        shown
    }

    pub fn is_editor_open(&self) -> bool {
        self.editor_open
    }

    pub fn editor_size(&self) -> Option<EditorSize> {
        let gui = self.open_gui().ok()?;
        self.call(|p| gui.get_size(p)).map(|size| EditorSize { width: size.width, height: size.height })
    }

    pub fn editor_can_resize(&self) -> bool {
        self.open_gui().is_ok_and(|gui| self.call(|p| gui.can_resize(p)))
    }

    /// Gives the editor the size it can have that is closest to this one, and returns it. For an answer to
    /// [`Notice::EditorResize`](crate::Notice::EditorResize), or when the user drags the border of the window.
    pub fn resize_editor(&mut self, size: EditorSize) -> Result<EditorSize> {
        let gui = self.open_gui()?;
        let wanted = GuiSize { width: size.width, height: size.height };
        let size = self.call(|p| gui.can_resize(p).then(|| gui.adjust_size(p, wanted)).flatten()).unwrap_or(wanted);
        self.call(|p| gui.set_size(p, size)).map_err(|_| Error::Refused("this size for its editor"))?;
        Ok(EditorSize { width: size.width, height: size.height })
    }

    /// 2 for twice as many pixels as usual. The size may be another afterwards.
    pub fn set_editor_scale(&mut self, scale: f64) -> Result<()> {
        let gui = self.open_gui()?;
        self.call(|p| gui.set_scale(p, scale)).map_err(|_| Error::Refused("this scale for its editor"))
    }

    pub fn show_editor(&mut self) -> Result<()> {
        let gui = self.open_gui()?;
        self.call(|p| gui.show(p)).map_err(|_| Error::Refused("to show its editor"))
    }

    /// Quicker to show again than one that was closed.
    pub fn hide_editor(&mut self) -> Result<()> {
        let gui = self.open_gui()?;
        self.call(|p| gui.hide(p)).map_err(|_| Error::Refused("to hide its editor"))
    }

    /// Does nothing if it is not open. To be called before the window around it goes.
    pub fn close_editor(&mut self) {
        if let Ok(gui) = self.open_gui() {
            self.call(|p| gui.destroy(p));
            self.editor_open = false;
            self.end_gestures = true;
            self.shared.wake();
        }
    }
}
