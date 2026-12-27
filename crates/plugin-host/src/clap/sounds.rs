//! The sounds of a plugin, by the extension that docs/sounds-extension.md describes.
//!
//! The structs are written down here once more, instead of taken from the crate for plugins: a host does not depend on
//! that. The fixture of the tests has its side from there, so the two are known to agree.

use super::host::ClapHost;
use super::Plugin;
use crate::{Error, Result, Sound};
use clack_host::extensions::prelude::*;
use clap_sys::plugin::clap_plugin;
use std::ffi::{c_char, CStr};
use std::sync::atomic::Ordering::SeqCst;

const ID: &CStr = c"dsds.sounds/1";
const TEXT: usize = 256;
const USER: u32 = 1;

#[repr(C)]
struct RawSound {
    name: [c_char; TEXT],
    group: [c_char; TEXT],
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

#[derive(Clone, Copy)]
pub(super) struct PluginSounds(RawExtension<PluginExtensionSide, RawPluginSounds>);

// SAFETY: the id belongs to `RawPluginSounds`, which is laid out as docs/sounds-extension.md says.
unsafe impl Extension for PluginSounds {
    const IDENTIFIERS: &'static [&'static CStr] = &[ID];
    type ExtensionSide = PluginExtensionSide;

    unsafe fn from_raw(raw: RawExtension<Self::ExtensionSide>) -> Self {
        // SAFETY: the caller got it under the id above.
        Self(unsafe { raw.cast() })
    }
}

impl PluginSounds {
    fn list(&self, plugin: &PluginMainThreadHandle) -> Vec<Sound> {
        let raw = plugin.use_extension(&self.0);
        let (Some(count), Some(get)) = (raw.count, raw.get) else { return Vec::new() };
        // SAFETY: the plugin's own function, on the main thread, as the handle says. The same for all below.
        let count = unsafe { count(plugin.as_raw()) };
        let one = |index| {
            let mut sound = RawSound { name: [0; TEXT], group: [0; TEXT], flags: 0 };
            // SAFETY: as above, with room for one sound.
            let there = unsafe { get(plugin.as_raw(), index, &mut sound) };
            there.then(|| Sound { name: text(&sound.name), group: text(&sound.group), user: sound.flags & USER != 0 })
        };
        // A plugin that counts more than it has breaks the rules; what comes before still keeps its place.
        (0..count).map_while(one).collect()
    }

    fn current(&self, plugin: &PluginMainThreadHandle) -> Option<usize> {
        let current = plugin.use_extension(&self.0).current?;
        // SAFETY: as in `list`.
        usize::try_from(unsafe { current(plugin.as_raw()) }).ok()
    }

    fn load(&self, plugin: &PluginMainThreadHandle, index: usize) -> bool {
        let (Some(load), Ok(index)) = (plugin.use_extension(&self.0).load, u32::try_from(index)) else { return false };
        // SAFETY: as in `list`.
        unsafe { load(plugin.as_raw(), index) }
    }
}

/// Up to the zero, or all of it if the plugin forgot one.
fn text(chars: &[c_char; TEXT]) -> String {
    let bytes: Vec<u8> = chars.iter().map(|c| *c as u8).take_while(|byte| *byte != 0).collect();
    String::from_utf8_lossy(&bytes).into_owned()
}

/// The host side: the plugin says that its list is another one.
#[derive(Clone, Copy)]
pub(super) struct HostSounds;

// SAFETY: as for `PluginSounds`.
unsafe impl Extension for HostSounds {
    const IDENTIFIERS: &'static [&'static CStr] = &[ID];
    type ExtensionSide = HostExtensionSide;

    unsafe fn from_raw(_: RawExtension<Self::ExtensionSide>) -> Self {
        Self
    }
}

// SAFETY: this is the struct that belongs to the id.
unsafe impl ExtensionImplementation<ClapHost> for HostSounds {
    const IMPLEMENTATION: RawExtensionImplementation = RawExtensionImplementation::new(&RawHostSounds { changed: Some(changed) });
}

unsafe extern "C" fn changed(host: *const clap_host) {
    // SAFETY: only plugins that were given a `ClapHost` can have this function, and they call it on the main thread.
    unsafe {
        HostWrapper::<ClapHost>::handle_main_thread(host, |host| {
            host.0.raise(&host.0.sounds);
            Ok(())
        });
    }
}

impl Plugin {
    pub(super) fn read_sounds(&mut self) {
        self.sounds = self.list_sounds();
    }

    fn list_sounds(&self) -> Vec<Sound> {
        self.offers.sounds.map_or_else(Vec::new, |sounds| self.call(|p| sounds.list(p)))
    }

    /// The presets, kits or whatever the plugin calls them, in the order of its own window. Empty if it has none, or
    /// does not know the extension.
    pub fn sounds(&self) -> &[Sound] {
        &self.sounds
    }

    /// Where the sound that was loaded last stands in [`sounds`](Self::sounds), even if it was edited since.
    pub fn current_sound(&self) -> Option<usize> {
        let sounds = self.offers.sounds?;
        let index = self.call(|p| sounds.current(p))?;
        if self.shared.sounds.load(SeqCst) {
            // The plugin has another list already, and the application has not been told.
            let sound = self.list_sounds().into_iter().nth(index)?;
            return self.sounds.iter().position(|known| *known == sound);
        }
        (index < self.sounds.len()).then_some(index)
    }

    /// Does what a click on this sound in the plugin's own window does, also while it plays. `index` is its place in
    /// [`sounds`](Self::sounds). As after [`load_state`](Self::load_state), the lists here are already the new ones.
    pub fn load_sound(&mut self, index: usize) -> Result<()> {
        let sounds = self.offers.sounds.ok_or(Error::NotOffered("sounds"))?;
        let sound = self.sounds.get(index).ok_or(Error::UnknownSound(index))?;
        let place = if self.shared.sounds.load(SeqCst) {
            // As in `current_sound`: it may stand elsewhere by now.
            self.list_sounds().iter().position(|there| there == sound).ok_or(Error::UnknownSound(index))?
        } else {
            index
        };
        let sets = self.take_sets();
        if !self.call(|p| sounds.load(p, place)) {
            self.sets_waiting = sets;
            self.send_sets();
            return Err(Error::Refused("the sound"));
        }
        self.read_params();
        self.read_note_names();
        Ok(())
    }
}
