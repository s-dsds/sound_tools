use plugin_host::{Notice, Plugin};
pub type Id = u64;
#[derive(Clone, Debug, PartialEq)]
pub enum Event { Closed(Id), Key(Id, Key) }
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Mods { pub ctrl: bool, pub shift: bool, pub alt: bool, pub meta: bool }
impl Mods { pub fn is_none(self) -> bool { self == Self::default() } }
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Key { pub code: u8, pub symbol: u32, pub mods: Mods, pub down: bool, pub repeat: bool }
impl Key { pub fn char(self) -> Option<char> { None } }
#[derive(Clone, Debug, PartialEq)]
pub enum Error { NoDisplay(String), Window(String), Plugin(plugin_host::Error) }
pub trait Plugins { fn plugin(&mut self, id: Id) -> Option<&mut Plugin>; }
impl Plugins for std::collections::HashMap<Id, Plugin> { fn plugin(&mut self, id: Id) -> Option<&mut Plugin> { self.get_mut(&id) } }
pub struct Editors;
impl Editors {
    pub fn connect(_: Option<&str>) -> Result<Self, Error> { Ok(Self) }
    pub fn is_connected(&self) -> bool { true }
    pub fn set_owner(&mut self, _: Option<u32>) {}
    pub fn set_scale(&mut self, _: f64, _: &mut dyn Plugins) {}
    pub fn open(&mut self, _: Id, _: &str, _: &mut Plugin) -> Result<(), Error> { Ok(()) }
    pub fn close(&mut self, _: Id, _: &mut Plugin) {}
    pub fn close_all(&mut self, _: &mut dyn Plugins) {}
    pub fn is_open(&self, _: Id) -> bool { false }
    pub fn hear(&mut self, _: Id, _: &mut Plugin, _: &Notice) {}
    pub fn pump(&mut self, _: &mut dyn Plugins) -> Vec<Event> { Vec::new() }
    pub fn take_errors(&mut self) -> Vec<String> { Vec::new() }
}
