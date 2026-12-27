//! A window of its own for each plugin's own editor, on X11.
//!
//! [`Editors`] belongs to the main thread, next to the plugins. Once per frame the program lets every plugin speak
//! ([`Plugin::poll`]), hands what it says to [`Editors::hear`], and calls [`Editors::pump`]:
//!
//! ```no_run
//! # use std::collections::HashMap;
//! # use hum_editors::{Editors, Event, Id};
//! # fn frame(editors: &mut Editors, plugins: &mut HashMap<Id, plugin_host::Plugin>) {
//! for (id, plugin) in plugins.iter_mut() {
//!     for notice in plugin.poll() {
//!         editors.hear(*id, plugin, &notice);
//!         // ... and whatever else the program does with it.
//!     }
//! }
//! for event in editors.pump(plugins) {
//!     match event {
//!         Event::Closed(id) => println!("the user closed the window of {id}"),
//!         Event::Key(id, key) => println!("{:?} in the window of {id}", key.char()),
//!     }
//! }
//! # }
//! ```
//!
//! # Which keys arrive
//!
//! X11 gives a key to the window under the pointer if that lies inside the window that has the keyboard, else to
//! the one that has it. If nobody listens there, the window around it gets it, and so on. Therefore:
//!
//! * While the pointer is not over the editor (beside the window, or on its title), every key arrives.
//! * While it is over one of our own editors, all arrive but those the editor has reserved (Ctrl+Z and the like), and
//!   none while a text field or a menu is open in it: then it takes the keyboard as a whole.
//! * While it is over an editor that listens for keys all the time, as many of other makers do, none arrive, and
//!   nobody tells whether they were of any use. Some of those editors send on what they do not need; that counts.
//!
//! A key that went down here always comes up again, even if its window closes or the keyboard goes elsewhere.

mod editors;
mod fit;
mod keys;
mod server;

pub use editors::Editors;
pub use keys::{Key, Mods};

use plugin_host::Plugin;
use std::collections::HashMap;
use std::fmt::{Display, Formatter};

/// The program's own number for a plugin, such as that of its machine.
pub type Id = u64;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    /// The window is gone, and not because the program closed it: the user did, or the plugin, or the X server.
    Closed(Id),
    /// A key that the editor in this window left for the program.
    Key(Id, Key),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    /// There is no X server, or it is gone.
    NoDisplay(String),
    /// The X server gave us no window.
    Window(String),
    Plugin(plugin_host::Error),
}

impl Display for Error {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::NoDisplay(why) => write!(f, "there is no display for plugin windows: {why}"),
            Error::Window(why) => write!(f, "no window could be made for the editor: {why}"),
            Error::Plugin(why) => why.fmt(f),
        }
    }
}

impl std::error::Error for Error {}

/// Where [`Editors`] finds the plugins while it needs them.
pub trait Plugins {
    /// None if it is gone. Its window then goes as well.
    fn plugin(&mut self, id: Id) -> Option<&mut Plugin>;
}

impl Plugins for HashMap<Id, Plugin> {
    fn plugin(&mut self, id: Id) -> Option<&mut Plugin> {
        self.get_mut(&id)
    }
}
