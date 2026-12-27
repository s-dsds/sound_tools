//! The size of a window and the size of the editor in it, which both sides may change.

use plugin_host::EditorSize;
use std::time::{Duration, Instant};

/// So long the border must rest before the window jumps to the editor's size. During a drag that would be a tug of
/// war with the window manager.
const REST: Duration = Duration::from_millis(150);
/// A window that comes back to its old size so soon after we changed it was not dragged: somebody insists.
const REFUSAL: Duration = Duration::from_secs(1);

pub(crate) struct Fit {
    /// As the X server says.
    window: EditorSize,
    /// As the plugin says.
    editor: EditorSize,
    /// When the window was given its present size by somebody else, if that is not dealt with.
    moved: Option<Instant>,
    /// Which size we did not leave the window in, and when that was.
    refused: Option<(EditorSize, Instant)>,
}

impl Fit {
    pub fn new(size: EditorSize) -> Self {
        Self { window: size, editor: size, moved: None, refused: None }
    }

    pub fn editor(&self) -> EditorSize {
        self.editor
    }

    /// The plugin has settled for this size.
    pub fn editor_is(&mut self, size: EditorSize) {
        self.editor = size;
    }

    /// The X server says the window has this size. True if the editor should be asked to follow.
    pub fn window_is(&mut self, size: EditorSize, now: Instant) -> bool {
        if size == self.window {
            return false;
        }
        self.window = size;
        self.moved = None;
        // A window manager that lays out all windows itself. It wins, or this would go on for ever.
        let insisted = self.refused.is_some_and(|(from, when)| from == size && now.saturating_duration_since(when) < REFUSAL);
        if size == self.editor || insisted {
            return false;
        }
        self.moved = Some(now);
        true
    }

    /// The size to give the window, once, when the border rests and the editor did not take the size it was given.
    pub fn settle(&mut self, now: Instant) -> Option<EditorSize> {
        self.moved.filter(|since| now.saturating_duration_since(*since) >= REST)?;
        self.moved = None;
        if self.window == self.editor {
            return None;
        }
        self.refused = Some((self.window, now));
        Some(self.editor)
    }
}

/// The X server knows no windows without any pixels, and none larger than this.
pub(crate) fn possible(size: EditorSize) -> EditorSize {
    EditorSize { width: size.width.clamp(1, 32_767), height: size.height.clamp(1, 32_767) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn size(width: u32, height: u32) -> EditorSize {
        EditorSize { width, height }
    }

    #[test]
    fn a_window_waits_until_the_border_rests() {
        let (mut fit, begin) = (Fit::new(size(400, 300)), Instant::now());
        let at = |ms| begin + Duration::from_millis(ms);
        assert!(!fit.window_is(size(400, 300), at(0)) && fit.settle(at(1000)).is_none(), "nothing happened");
        assert!(fit.window_is(size(455, 300), at(1000)));
        assert_eq!(fit.settle(at(1140)), None);
        assert!(fit.window_is(size(477, 300), at(1140)), "it goes on");
        assert_eq!(fit.settle(at(1280)), None);
        assert_eq!(fit.settle(at(1300)), Some(size(400, 300)));
        assert_eq!(fit.settle(at(9000)), None, "once is enough");
        assert!(!fit.window_is(size(400, 300), at(1310)));
    }

    #[test]
    fn a_window_manager_that_insists_on_a_size_wins() {
        let (mut fit, begin) = (Fit::new(size(400, 300)), Instant::now());
        let at = |ms| begin + Duration::from_millis(ms);
        assert!(fit.window_is(size(800, 1000), at(0)));
        assert_eq!(fit.settle(at(200)), Some(size(400, 300)));
        assert!(!fit.window_is(size(400, 300), at(201)));
        assert!(!fit.window_is(size(800, 1000), at(202)), "it is told, and that is all");
        assert_eq!(fit.settle(at(5000)), None);
        // Much later it is the user again, who may drag to the same place.
        assert!(!fit.window_is(size(400, 300), at(5001)) && fit.window_is(size(800, 1000), at(5002)));
        assert_eq!(fit.settle(at(6000)), Some(size(400, 300)));
    }

    #[test]
    fn a_size_the_editor_took_is_left_alone() {
        let (mut fit, now) = (Fit::new(size(400, 300)), Instant::now());
        assert!(fit.window_is(size(455, 300), now));
        fit.editor_is(size(455, 300));
        assert_eq!(fit.settle(now + REST), None);
        assert_eq!(fit.editor(), size(455, 300));
    }

    #[test]
    fn a_size_is_made_possible() {
        assert_eq!(possible(size(0, u32::MAX)), size(1, 32_767));
    }
}
