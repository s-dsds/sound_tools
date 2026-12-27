//! A small plugin with sounds, and a host that knows of the extension only what docs/sounds-extension.md says.

use clack_extensions::preset_discovery::preset_data::Location;
use clack_extensions::preset_discovery::{HostPresetLoad, HostPresetLoadImpl, PluginPresetLoad};
use clack_host::prelude::*;
use clack_plugin::plugin::PluginError;
use clap_sys::host::clap_host;
use clap_sys::plugin::clap_plugin;
use plugin_kit::sounds::{self, PluginSounds, Shelf, Sound, Sounds, SoundsAsPresets};
use std::ffi::{c_char, c_void, CStr, CString};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst};
use std::sync::Mutex;

// ---- the plugin ---------------------------------------------------------------------------

mod plugin {
    use super::*;
    use clack_plugin::prelude::*;

    pub struct Bells;

    #[derive(Default)]
    pub struct Shared {
        pub loaded: Mutex<Option<&'static str>>,
        /// The user has saved a sound, called "Mine".
        pub saved: AtomicBool,
    }

    impl PluginShared<'_> for Shared {}

    pub struct Main<'a> {
        shared: &'a Shared,
        host: HostMainThreadHandle<'a>,
        shelf: Shelf<&'static str>,
    }

    impl<'a> PluginMainThread<'a, Shared> for Main<'a> {
        /// The host's way to say here that the user saves a sound in the window.
        fn on_main_thread(&self) {
            self.shared.saved.store(true, SeqCst);
            sounds::refresh(self);
            sounds::refresh(self);
        }
    }

    impl Plugin for Bells {
        type AudioProcessor<'a> = ();
        type Shared<'a> = Shared;
        type MainThread<'a> = Main<'a>;

        fn declare_extensions(builder: &mut PluginExtensions<Self>, _: Option<&Shared>) {
            builder.register::<PluginSounds>().register::<SoundsAsPresets>();
        }
    }

    impl DefaultPluginFactory for Bells {
        fn get_descriptor() -> PluginDescriptor {
            PluginDescriptor::new("test.bells", "Bells")
        }

        fn new_shared(_: HostSharedHandle<'_>) -> Result<Shared, PluginError> {
            Ok(Shared::default())
        }

        fn new_main_thread<'a>(host: HostMainThreadHandle<'a>, shared: &'a Shared) -> Result<Main<'a>, PluginError> {
            Ok(Main { shared, host, shelf: Shelf::default() })
        }
    }

    impl Sounds for Main<'_> {
        type Id = &'static str;

        fn shelf(&self) -> &Shelf<&'static str> {
            &self.shelf
        }

        fn host(&self) -> HostMainThreadHandle<'_> {
            self.host
        }

        fn list(&self) -> Vec<Sound<&'static str>> {
            let sound = |id, name: &str, group: &str, user| Sound { id, name: name.into(), group: group.into(), user };
            // The user's come first here, so that all others move along.
            let mut all: Vec<_> = self.shared.saved.load(SeqCst).then(|| sound("mine", "Mine", "Own", true)).into_iter().collect();
            all.extend([sound("low", "Low\0!", "Church", false), sound("high", &"é".repeat(200), "Hand", false), sound("gone", "Gone", "", false)]);
            all
        }

        fn current(&self) -> Option<&'static str> {
            *self.shared.loaded.lock().unwrap()
        }

        fn load(&self, id: &&'static str) -> Result<(), PluginError> {
            if *id == "gone" {
                return Err(PluginError::Message("its file is gone"));
            }
            *self.shared.loaded.lock().unwrap() = Some(id);
            Ok(())
        }
    }
}

static ENTRY: clap_sys::entry::clap_plugin_entry =
    clack_plugin::clack_entry!(clack_plugin::prelude::SinglePluginEntry<plugin::Bells>);

// ---- the C side, written down from the specification --------------------------------------

#[repr(C)]
struct CSound {
    name: [c_char; 256],
    group: [c_char; 256],
    flags: u32,
}

#[repr(C)]
struct CPluginSounds {
    count: unsafe extern "C" fn(*const clap_plugin) -> u32,
    get: unsafe extern "C" fn(*const clap_plugin, u32, *mut CSound) -> bool,
    current: unsafe extern "C" fn(*const clap_plugin) -> u32,
    load: unsafe extern "C" fn(*const clap_plugin, u32) -> bool,
}

#[repr(C)]
struct CHostSounds {
    changed: unsafe extern "C" fn(*const clap_host),
}

// ---- the host -----------------------------------------------------------------------------

/// How often the plugin said that its list changed.
static CHANGES: AtomicUsize = AtomicUsize::new(0);
static HOST_SOUNDS: CHostSounds = CHostSounds { changed: count_change };

unsafe extern "C" fn count_change(_: *const clap_host) {
    CHANGES.fetch_add(1, SeqCst);
}

/// Something `clack` can hand out for us.
#[derive(Clone, Copy)]
struct RawHostSounds;

// SAFETY: the id and the struct are those of the specification.
unsafe impl clack_host::extensions::Extension for RawHostSounds {
    const IDENTIFIERS: &'static [&'static CStr] = &[c"dsds.sounds/1"];
    type ExtensionSide = clack_host::extensions::HostExtensionSide;

    unsafe fn from_raw(_: clack_host::extensions::RawExtension<Self::ExtensionSide>) -> Self {
        Self
    }
}

// SAFETY: as above.
unsafe impl clack_host::extensions::ExtensionImplementation<TestHost> for RawHostSounds {
    const IMPLEMENTATION: clack_host::extensions::RawExtensionImplementation =
        clack_host::extensions::RawExtensionImplementation::new(&HOST_SOUNDS);
}

struct Quiet;

impl SharedHandler<'_> for Quiet {
    fn request_restart(&self) {}
    fn request_process(&self) {}
    fn request_callback(&self) {}
}

#[derive(Default)]
struct HostMain {
    said: Mutex<Vec<String>>,
}

impl MainThreadHandler<'_> for HostMain {}

impl HostPresetLoadImpl for HostMain {
    fn on_error(&self, _: Location, load_key: Option<&CStr>, _: i32, message: Option<&CStr>) {
        self.said.lock().unwrap().push(format!("no {:?}: {:?}", load_key.unwrap(), message.unwrap()));
    }

    fn loaded(&self, location: Location, load_key: Option<&CStr>) {
        assert_eq!(location, Location::Plugin);
        self.said.lock().unwrap().push(format!("{:?}", load_key.unwrap()));
    }
}

struct TestHost;

impl HostHandlers for TestHost {
    type Shared<'a> = Quiet;
    type MainThread<'a> = HostMain;
    type AudioProcessor<'a> = ();

    fn declare_extensions(builder: &mut HostExtensions<Self>, _: &Quiet) {
        builder.register::<RawHostSounds>().register::<HostPresetLoad>();
    }
}

struct Rig(PluginInstance<TestHost>);

impl Rig {
    fn new() -> Self {
        // SAFETY: made by clack.
        let entry = unsafe { PluginEntry::load_from_raw(&ENTRY, c"/test/bells.clap") }.unwrap();
        let info = HostInfo::new("test host", "dsds", "", "0").unwrap();
        Self(PluginInstance::new(|_| Quiet, |_| HostMain::default(), &entry, c"test.bells", &info).unwrap())
    }

    /// The plugin and its functions, as C has them.
    fn raw(&mut self) -> (*const clap_plugin, &'static CPluginSounds) {
        let plugin: *const clap_plugin = self.0.plugin_handle().as_raw();
        // SAFETY: the plugin lives; its extension is the struct of the specification and static.
        unsafe {
            let found: *const c_void = (*plugin).get_extension.unwrap()(plugin, c"dsds.sounds/1".as_ptr());
            (plugin, &*found.cast())
        }
    }

    fn list(&mut self) -> Vec<(String, String, u32)> {
        let (plugin, sounds) = self.raw();
        // SAFETY: on the main thread, with room for one sound.
        unsafe {
            (0..(sounds.count)(plugin))
                .map(|index| {
                    let mut sound = CSound { name: [1; 256], group: [1; 256], flags: 99 };
                    assert!((sounds.get)(plugin, index, &mut sound));
                    let text = |chars: &[c_char; 256]| CStr::from_ptr(chars.as_ptr()).to_str().unwrap().to_owned();
                    (text(&sound.name), text(&sound.group), sound.flags)
                })
                .collect()
        }
    }

    fn current(&mut self) -> u32 {
        let (plugin, sounds) = self.raw();
        // SAFETY: on the main thread.
        unsafe { (sounds.current)(plugin) }
    }

    fn load(&mut self, index: u32) -> bool {
        let (plugin, sounds) = self.raw();
        // SAFETY: on the main thread.
        unsafe { (sounds.load)(plugin, index) }
    }

    fn preset(&mut self, location: Location, key: &str) -> bool {
        let mut plugin = self.0.plugin_handle();
        let presets = plugin.get_extension::<PluginPresetLoad>().unwrap();
        presets.load_from_location(&mut plugin, location, Some(&CString::new(key).unwrap())).is_ok()
    }

    fn said(&self) -> Vec<String> {
        self.0.access_handler(|host| std::mem::take(&mut *host.said.lock().unwrap()))
    }
}

/// One after the other: they count the changes in the same place.
static ONE: Mutex<()> = Mutex::new(());

#[test]
fn a_host_that_only_read_the_specification_lists_and_loads() {
    let _one = ONE.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let mut rig = Rig::new();
    let list = rig.list();
    assert_eq!(list[0], ("Low".to_owned(), "Church".to_owned(), 0), "a name ends where C would end it");
    assert_eq!(list[1], ("é".repeat(127), "Hand".to_owned(), 0), "a long name is cut between two characters");
    assert_eq!((list.len(), list[2].1.as_str()), (3, ""));
    assert_eq!(rig.current(), u32::MAX, "none yet");
    assert!(rig.load(1));
    assert_eq!(rig.current(), 1);
    assert!(!rig.load(3) && !rig.load(u32::MAX), "there is no such sound");
    assert!(!rig.load(2), "it cannot be loaded");
    assert_eq!(rig.current(), 1, "what was refused changed nothing");
    let (plugin, sounds) = rig.raw();
    let mut sound = CSound { name: [0; 256], group: [0; 256], flags: 0 };
    // SAFETY: on the main thread; it has to cope with no room at all.
    unsafe {
        assert!(!(sounds.get)(plugin, 3, &mut sound));
        assert!(!(sounds.get)(plugin, 0, std::ptr::null_mut()));
    }
}

#[test]
fn a_changed_list_is_announced_once_and_places_mean_the_new_one() {
    let _one = ONE.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let mut rig = Rig::new();
    let before = CHANGES.load(SeqCst);
    rig.list();
    assert!(rig.load(0));
    rig.0.call_on_main_thread_callback();
    assert_eq!(CHANGES.load(SeqCst), before + 1, "and nothing is said of a list that stays as it is");
    assert_eq!(rig.list()[0], ("Mine".to_owned(), "Own".to_owned(), 1));
    assert_eq!(rig.current(), 1, "it moved along");
    assert!(rig.load(0));
    assert_eq!(rig.current(), 0);
    let mut other = Rig::new();
    other.0.call_on_main_thread_callback();
    assert_eq!(CHANGES.load(SeqCst), before + 1, "who never asked is told nothing");
    assert_eq!(other.list().len(), 4);
}

#[test]
fn factory_sounds_are_presets_too_by_their_name() {
    let _one = ONE.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let mut rig = Rig::new();
    rig.0.call_on_main_thread_callback();
    assert!(rig.preset(Location::Plugin, "Low"));
    assert_eq!((rig.current(), rig.said()), (1, vec![r#""Low""#.to_owned()]));
    assert!(!rig.preset(Location::Plugin, "Mine"), "a sound of the user is a file, not a part of the plugin");
    assert!(!rig.preset(Location::Plugin, "Gone"));
    assert_eq!(rig.said(), [r#"no "Mine": "there is no such sound""#, r#"no "Gone": "its file is gone""#]);
    assert!(!rig.preset(Location::File { path: c"/somewhere" }, "Low"));
    assert_eq!(rig.current(), 1);
}
