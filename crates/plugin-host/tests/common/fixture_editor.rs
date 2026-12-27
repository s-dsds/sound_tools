//! The fixture's editor.

use super::*;

/// No window, only the talk about one.
impl PluginGuiImpl for Main<'_> {
    fn is_api_supported(&self, configuration: GuiConfiguration) -> bool {
        configuration.api_type == GuiApiType::X11
    }

    fn get_preferred_api(&self) -> Option<GuiConfiguration<'_>> {
        Some(GuiConfiguration { api_type: GuiApiType::X11, is_floating: false })
    }

    fn create(&self, configuration: GuiConfiguration) -> Result<(), PluginError> {
        self.shared.say(if configuration.is_floating { "gui floating" } else { "gui embedded" });
        Ok(())
    }

    fn destroy(&self) {
        self.shared.say("gui destroyed");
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
        true
    }

    /// Only in steps of 100.
    fn adjust_size(&self, size: GuiSize) -> Option<GuiSize> {
        Some(GuiSize { width: size.width / 100 * 100, height: size.height / 100 * 100 })
    }

    fn set_size(&self, size: GuiSize) -> Result<(), PluginError> {
        self.size.set((size.width, size.height));
        Ok(())
    }

    fn set_parent(&self, window: Window) -> Result<(), PluginError> {
        match window.as_x11_handle() {
            Some(0) | None => Err(PluginError::Message("no window")),
            Some(window) => {
                self.shared.say(&format!("gui in {window}"));
                Ok(())
            }
        }
    }

    fn set_transient(&self, _window: Window) -> Result<(), PluginError> {
        Ok(())
    }

    fn suggest_title(&self, title: &str) {
        self.shared.say(&format!("gui title {title}"));
    }

    fn show(&self) -> Result<(), PluginError> {
        self.shared.say("gui shown");
        Ok(())
    }

    fn hide(&self) -> Result<(), PluginError> {
        self.shared.say("gui hidden");
        Ok(())
    }
}
