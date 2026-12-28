//! A small immediate-mode UI toolkit for plugin editors.
//!
//! * [`window`]: opens a window (embedded in a host or standalone) and runs an [`App`] in it.
//! * [`paint`]: vector drawing in logical pixels.
//! * [`ui`]: per-frame context with input, interaction and the standard widgets.
//! * [`theme`]: the look.
//!
//! Every frame the [`App`] describes the whole interface from scratch; widgets return what the
//! user did to them. There is no retained widget tree to keep in sync with the plugin state.

mod closing;
pub mod geom;
pub mod input;
mod kept;
mod keyboard;
#[cfg(target_os = "linux")]
mod keyboard_x11;
pub mod paint;
mod pointer;
pub mod theme;
pub mod ui;
pub mod window;

pub use baseview;
pub use baseview::MouseCursor;
pub use closing::Window;
pub use geom::{Pos, Rect};
pub use input::{Input, Key};
pub use keyboard::Shortcut;
pub use paint::{Align, Color, Painter, Shade, Text};
pub use theme::Theme;
pub use ui::{DropState, Interaction, KnobStyle, MenuItem, Slide, Ui};
pub use window::{open, App, Waker, WindowOptions};
