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
//!
//! A program with a window is this, with the real engine for the link. A [`Pump`] is how anything else gets at the
//! open song: the server for assistants is polled in its turn, between two frames.
//!
//! ```no_run
//! # #[cfg(target_os = "linux")] {
//! use hum_app::{window, App, Pump};
//! use hum_ui::{Action, Deed, Which};
//! use hum_view_misc::Settings;
//!
//! struct Remote; // a server, its tools
//!
//! impl Pump for Remote {
//!     fn turn(&mut self, app: &mut App) -> bool {
//!         // Calls that came in on a socket work on app.workspace(). One of them wants to see something:
//!         let png: Vec<u8> = app.picture(Some(Which::Machines), 1600, 1000).to_png();
//!         false
//!     }
//! }
//!
//! let link: Box<dyn hum_link::Link> = Box::new(hum_link::Fake::new());
//! let mut app = App::new(link, Settings::load(&Settings::path()), Settings::path());
//! app.add_pump(Box::new(Remote));
//! app.act(Action::Do(Deed::OpenSong("song.hum".into())));
//! // Until the user leaves. An error: there is no window, or it was lost for good; the song is still in `app`.
//! window::run(&mut app, window::Options::default())?;
//! # }
//! # Ok::<(), String>(())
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
