//! A plugin's sounds (presets, kits), for hosts that list and load them without the plugin's window.
//!
//! A plugin implements [`Sounds`] on its main-thread type, registers [`PluginSounds`], and calls [`refresh`] when its
//! list may have changed. docs/sounds-extension.md is the contract with the host. [`SoundsAsPresets`] offers the
//! factory sounds through CLAP's own `clap.preset-load` as well.
//!
//! ```ignore
//! builder.register::<PluginSounds>().register::<SoundsAsPresets>();
//!
//! impl Sounds for MainThread<'_> {
//!     type Id = usize;
//!     fn shelf(&self) -> &Shelf<usize> { &self.shelf }            // a field, `Shelf::default()` at first
//!     fn host(&self) -> HostMainThreadHandle<'_> { self.host }
//!     fn list(&self) -> Vec<Sound<usize>> {
//!         KITS.iter().enumerate().map(|(id, kit)| Sound { id, name: kit.name.into(), group: "Kits".into(), user: false }).collect()
//!     }
//!     fn current(&self) -> Option<usize> { self.core.kit() }
//!     fn load(&self, id: &usize) -> Result<(), PluginError> { self.core.take_kit(*id); Ok(()) }   // as a click does
//! }
//! ```

use clack_extensions::preset_discovery::preset_data::Location;
use clack_extensions::preset_discovery::HostPresetLoad;
use clack_plugin::extensions::prelude::*;
use clack_plugin::prelude::HostMainThreadHandle;
use clap_sys::ext::preset_load::{clap_plugin_preset_load, CLAP_EXT_PRESET_LOAD, CLAP_EXT_PRESET_LOAD_COMPAT};
use clap_sys::host::clap_host;
use clap_sys::string_sizes::CLAP_NAME_SIZE;
use std::cell::RefCell;
use std::ffi::{c_char, CStr, CString};
use std::rc::Rc;

/// The extension's id. A layout that does not fit this one gets another number.
pub const ID: &CStr = c"dsds.sounds/1";

/// One sound of the list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sound<Id> {
    /// What the plugin knows it by. The host sees only its place in the list.
    pub id: Id,
    pub name: String,
    /// The heading it stands under, or nothing.
    pub group: String,
    /// The user's own, not one that came with the plugin.
    pub user: bool,
}

/// What a plugin has to say about its sounds. Everything is called on the main thread.
pub trait Sounds {
    /// Has to mean the same sound for as long as that sound exists, wherever it stands in the list.
    type Id: Clone + PartialEq;

    fn shelf(&self) -> &Shelf<Self::Id>;

    fn host(&self) -> HostMainThreadHandle<'_>;

    /// All sounds as they are now, in the order in which the plugin's own window shows them.
    fn list(&self) -> Vec<Sound<Self::Id>>;

    /// The sound that was loaded last, even if it was edited since. None if what plays did not come from the list.
    fn current(&self) -> Option<Self::Id>;

    /// Does what a click on the sound in the plugin's window does. On an error nothing has changed.
    fn load(&self, id: &Self::Id) -> Result<(), PluginError>;
}

/// The list as the host knows it: places in it keep their meaning until the host has been told of a new one.
pub struct Shelf<Id>(RefCell<Option<Rc<[Sound<Id>]>>>);

impl<Id> Default for Shelf<Id> {
    fn default() -> Self {
        Self(RefCell::new(None))
    }
}

/// The list the host knows. Read when it first asks.
fn shown<T: Sounds>(plugin: &T) -> Rc<[Sound<T::Id>]> {
    let known = plugin.shelf().0.borrow().clone();
    known.unwrap_or_else(|| {
        let list: Rc<[Sound<T::Id>]> = plugin.list().into();
        *plugin.shelf().0.borrow_mut() = Some(Rc::clone(&list));
        list
    })
}

/// Tells the host if the list is no longer the one it knows. Main thread; call it whenever that may be so.
pub fn refresh<T: Sounds>(plugin: &T) {
    let Some(known) = plugin.shelf().0.borrow().clone() else { return };
    let list = plugin.list();
    if *known == *list {
        return;
    }
    // Nothing is borrowed any more when the host is told: it may ask for the new list at once.
    *plugin.shelf().0.borrow_mut() = Some(list.into());
    let host = plugin.host();
    if let Some(sounds) = host.get_extension::<HostSounds>() {
        sounds.changed(&host);
    }
}

// ---- the extension ------------------------------------------------------------------------

/// What `current` says when there is none.
const NONE: u32 = u32::MAX;
const USER: u32 = 1;

#[repr(C)]
struct RawSound {
    name: [c_char; CLAP_NAME_SIZE],
    group: [c_char; CLAP_NAME_SIZE],
    flags: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct RawPluginSounds {
    count: Option<unsafe extern "C" fn(plugin: *const clap_plugin) -> u32>,
    get: Option<unsafe extern "C" fn(plugin: *const clap_plugin, index: u32, sound: *mut RawSound) -> bool>,
    current: Option<unsafe extern "C" fn(plugin: *const clap_plugin) -> u32>,
    load: Option<unsafe extern "C" fn(plugin: *const clap_plugin, index: u32) -> bool>,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct RawHostSounds {
    changed: Option<unsafe extern "C" fn(host: *const clap_host)>,
}

/// The plugin side. Register it in `declare_extensions`; the main-thread type implements [`Sounds`].
#[derive(Clone, Copy)]
pub struct PluginSounds(#[allow(dead_code)] RawExtension<PluginExtensionSide, RawPluginSounds>);

// SAFETY: the id belongs to `RawPluginSounds`, which is laid out as docs/sounds-extension.md says.
unsafe impl Extension for PluginSounds {
    const IDENTIFIERS: &'static [&'static CStr] = &[ID];
    type ExtensionSide = PluginExtensionSide;

    unsafe fn from_raw(raw: RawExtension<Self::ExtensionSide>) -> Self {
        // SAFETY: the caller got it under the id above.
        Self(unsafe { raw.cast() })
    }
}

// SAFETY: this is the struct that belongs to the id.
unsafe impl<P> ExtensionImplementation<P> for PluginSounds
where
    P: for<'a> Plugin<MainThread<'a>: Sounds>,
{
    const IMPLEMENTATION: RawExtensionImplementation = RawExtensionImplementation::new(&RawPluginSounds {
        count: Some(count::<P>),
        get: Some(get::<P>),
        current: Some(current::<P>),
        load: Some(load::<P>),
    });
}

/// The host side, as [`refresh`] needs it.
#[derive(Clone, Copy)]
struct HostSounds(RawExtension<HostExtensionSide, RawHostSounds>);

// SAFETY: as for `PluginSounds`.
unsafe impl Extension for HostSounds {
    const IDENTIFIERS: &'static [&'static CStr] = &[ID];
    type ExtensionSide = HostExtensionSide;

    unsafe fn from_raw(raw: RawExtension<Self::ExtensionSide>) -> Self {
        // SAFETY: the caller got it under the id above.
        Self(unsafe { raw.cast() })
    }
}

impl HostSounds {
    fn changed(&self, host: &HostMainThreadHandle) {
        if let Some(changed) = host.use_extension(&self.0).changed {
            // SAFETY: the host's own function, on the main thread, as the handle says.
            unsafe { changed(host.as_raw()) }
        }
    }
}

unsafe extern "C" fn count<P>(plugin: *const clap_plugin) -> u32
where
    P: for<'a> Plugin<MainThread<'a>: Sounds>,
{
    // SAFETY: the host calls this on the main thread with the plugin it got the function from.
    unsafe { PluginWrapper::<P>::handle(plugin, |p| Ok(shown(p.main_thread()).len() as u32)) }.unwrap_or(0)
}

unsafe extern "C" fn get<P>(plugin: *const clap_plugin, index: u32, sound: *mut RawSound) -> bool
where
    P: for<'a> Plugin<MainThread<'a>: Sounds>,
{
    let read = |p: &PluginWrapper<P>| {
        if sound.is_null() {
            return Err(PluginWrapperError::NulPtr("sound"));
        }
        // SAFETY: on the main thread.
        let list = shown(unsafe { p.main_thread() });
        let Some(found) = list.get(index as usize) else { return Ok(false) };
        let raw = RawSound { name: chars(&found.name), group: chars(&found.group), flags: if found.user { USER } else { 0 } };
        // SAFETY: the host gives room for one sound; what was there is not looked at.
        unsafe { sound.write(raw) };
        Ok(true)
    };
    // SAFETY: the host calls this on the main thread with the plugin it got the function from.
    unsafe { PluginWrapper::<P>::handle(plugin, read) }.unwrap_or(false)
}

unsafe extern "C" fn current<P>(plugin: *const clap_plugin) -> u32
where
    P: for<'a> Plugin<MainThread<'a>: Sounds>,
{
    let find = |p: &PluginWrapper<P>| {
        // SAFETY: on the main thread.
        let main = unsafe { p.main_thread() };
        let place = main.current().and_then(|id| shown(main).iter().position(|sound| sound.id == id));
        Ok(place.map_or(NONE, |place| place as u32))
    };
    // SAFETY: the host calls this on the main thread with the plugin it got the function from.
    unsafe { PluginWrapper::<P>::handle(plugin, find) }.unwrap_or(NONE)
}

unsafe extern "C" fn load<P>(plugin: *const clap_plugin, index: u32) -> bool
where
    P: for<'a> Plugin<MainThread<'a>: Sounds>,
{
    let load = |p: &PluginWrapper<P>| {
        // SAFETY: on the main thread.
        let main = unsafe { p.main_thread() };
        let list = shown(main);
        let Some(sound) = list.get(index as usize) else { return Ok(false) };
        main.load(&sound.id)?;
        Ok(true)
    };
    // SAFETY: the host calls this on the main thread with the plugin it got the function from.
    unsafe { PluginWrapper::<P>::handle(plugin, load) }.unwrap_or(false)
}

/// What the host gets to see of a text: up to a zero in it, and cut between two characters if it is too long.
fn cut(text: &str) -> &str {
    let mut end = text.find('\0').unwrap_or(text.len()).min(CLAP_NAME_SIZE - 1);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}

fn chars(text: &str) -> [c_char; CLAP_NAME_SIZE] {
    let mut chars = [0; CLAP_NAME_SIZE];
    for (to, from) in chars.iter_mut().zip(cut(text).as_bytes()) {
        *to = *from as c_char;
    }
    chars
}

// ---- clap.preset-load ---------------------------------------------------------------------

/// Offers the factory sounds as CLAP presets: the location is the plugin itself, the load key the sound's name.
#[derive(Clone, Copy)]
pub struct SoundsAsPresets(#[allow(dead_code)] RawExtension<PluginExtensionSide, clap_plugin_preset_load>);

// SAFETY: these ids belong to `clap_plugin_preset_load`.
unsafe impl Extension for SoundsAsPresets {
    const IDENTIFIERS: &'static [&'static CStr] = &[CLAP_EXT_PRESET_LOAD, CLAP_EXT_PRESET_LOAD_COMPAT];
    type ExtensionSide = PluginExtensionSide;

    unsafe fn from_raw(raw: RawExtension<Self::ExtensionSide>) -> Self {
        // SAFETY: the caller got it under one of the ids above.
        Self(unsafe { raw.cast() })
    }
}

// SAFETY: this is the struct that belongs to the ids.
unsafe impl<P> ExtensionImplementation<P> for SoundsAsPresets
where
    P: for<'a> Plugin<MainThread<'a>: Sounds>,
{
    const IMPLEMENTATION: RawExtensionImplementation =
        RawExtensionImplementation::new(&clap_plugin_preset_load { from_location: Some(from_location::<P>) });
}

unsafe extern "C" fn from_location<P>(plugin: *const clap_plugin, kind: u32, path: *const c_char, key: *const c_char) -> bool
where
    P: for<'a> Plugin<MainThread<'a>: Sounds>,
{
    let load = |p: &PluginWrapper<P>| {
        // SAFETY: the host gives C strings or null; a location without a path is not looked at further.
        let location = unsafe { Location::from_raw(kind, path) };
        if location != Some(Location::Plugin) || key.is_null() {
            return Err(PluginWrapperError::InvalidParameter("only the sounds inside the plugin can be loaded, by their name"));
        }
        // SAFETY: not null, so a C string of the host's.
        let key = unsafe { CStr::from_ptr(key) };
        // SAFETY: on the main thread.
        let main = unsafe { p.main_thread() };
        let list = shown(main);
        let found = list.iter().find(|sound| !sound.user && cut(&sound.name).as_bytes() == key.to_bytes());
        let done = found.ok_or(PluginError::Message("there is no such sound")).and_then(|sound| main.load(&sound.id));
        let host = main.host();
        if let Some(presets) = host.get_extension::<HostPresetLoad>() {
            match &done {
                Ok(()) => presets.loaded(&host, Location::Plugin, Some(key)),
                Err(error) => {
                    let message = CString::new(error.to_string()).unwrap_or_default();
                    presets.on_error(&host, Location::Plugin, Some(key), 0, Some(&message));
                }
            }
        }
        Ok(done.is_ok())
    };
    // SAFETY: the host calls this on the main thread with the plugin it got the function from.
    unsafe { PluginWrapper::<P>::handle(plugin, load) }.unwrap_or(false)
}
