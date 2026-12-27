//! The program around the views of Hum.
//!
//! * [`App`]: the open song, the screens and the keys that work on all of them. It needs no window: whoever drives
//!   it hands it keys, mouse events and the time, and has it draw into a [`hum_screen::Screen`]. The window does so,
//!   and so do tests, a tool that makes pictures, and a remote control.
//! * [`window::run`] (Linux): opens a window and runs an app in it.
//!
//! ```
//! use hum_app::App;
//! use hum_screen::{input::{Key, KeyEvent}, Screen};
//! use hum_view_misc::Settings;
//!
//! let link = Box::new(hum_link::Fake::with_plugins());
//! let mut app = App::new(link, Settings::default(), "/tmp/none/settings".into());
//! let mut screen = Screen::new(1600, 1000);
//! app.key(&KeyEvent::press(Key::F4));
//! if app.tick(0.0) {
//!     app.draw(&mut screen);
//! }
//! assert!(screen.find("Machines").is_some());
//! ```

mod act;
mod app;
mod guard;
mod keys;
mod meter;
mod news;
mod question;
mod views;
#[cfg(target_os = "linux")]
pub mod window;

pub use app::{view_area, App, Perform, Pump};
pub use question::{Answer, Intent};
