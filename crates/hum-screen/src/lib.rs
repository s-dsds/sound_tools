//! The screen of Hum: text cells and plain graphics, drawn on the CPU into memory.
//!
//! * [`Screen`]: the pixels, the clip rectangles and the drawing: lines, rectangles, polygons, images.
//! * [`Font`]: two bitmap fonts, 8 by 16 and 8 by 8 pixels. With one chosen the screen is a grid of cells too.
//! * [`Cells`]: a rectangle of cells, and ways to cut it up. Views lay themselves out with it.
//! * [`Theme`]: the named colours everything is drawn in.
//! * [`input`]: keys, mouse and shortcuts, without any windowing crate.
//! * [`widgets`]: text field, list, menu, prompt and the like: state, `draw`, `key`, `mouse`.
//!
//! No window is needed for any of it. A view is drawn into a [`Screen`] and looked at as a PNG
//! ([`Screen::save_png`]) or read as text: the screen remembers what was printed on it
//! ([`Screen::dump_text`], [`Screen::find`], [`Screen::runs`]).

mod cells;
mod color;
mod draw;
mod font;
mod geom;
mod image;
pub mod input;
mod screen;
mod shapes;
mod text;
mod theme;
pub mod widgets;

pub use cells::{Cell, TextRun};
pub use color::Color;
pub use font::Font;
pub use geom::{Cells, Rect};
pub use image::Image;
pub use screen::Screen;
pub use text::{Align, Border};
pub use theme::Theme;
