# Listing and loading a plugin's sounds: `dsds.sounds/1`

A small extension for CLAP plugins and hosts. With it a host can show the sounds a plugin offers (its presets, its
kits) and load one of them, without opening the plugin's window: from a list of its own, from a script, or on the
request of an assistant.

CLAP has two extensions nearby. Preset discovery describes files on disk to a host that indexes them, without an
instance of the plugin. Preset load loads one preset of which the host already knows the address. This one asks the
running instance "what have you got, and which one is it now?", which is what a list next to the plugin needs.

It uses CLAP's own way of adding extensions: the host asks `clap_plugin.get_extension` for the id, the plugin asks
`clap_host.get_extension` for the same id, and either may get NULL. Nothing else is needed to take part.

## The two structs

```c
#include <clap/clap.h>

#define DSDS_EXT_SOUNDS "dsds.sounds/1"
#define DSDS_SOUND_NAME_SIZE 256
#define DSDS_NO_SOUND UINT32_MAX

enum {
   // The user's own sound. Without this flag it came with the plugin.
   DSDS_SOUND_IS_USER = 1 << 0,
};

typedef struct dsds_sound {
   char     name[DSDS_SOUND_NAME_SIZE];
   char     group[DSDS_SOUND_NAME_SIZE]; // the heading it stands under, or ""
   uint32_t flags;
} dsds_sound_t;

typedef struct dsds_plugin_sounds {
   // How many sounds there are.
   // [main-thread]
   uint32_t(CLAP_ABI *count)(const clap_plugin_t *plugin);

   // Describes the sound at a place of the list. False if there is no such place.
   // [main-thread]
   bool(CLAP_ABI *get)(const clap_plugin_t *plugin, uint32_t index, dsds_sound_t *sound);

   // The place of the sound that was loaded last, or DSDS_NO_SOUND.
   // [main-thread]
   uint32_t(CLAP_ABI *current)(const clap_plugin_t *plugin);

   // Loads the sound at a place of the list. False if there is no such place, or if it could not be loaded.
   // [main-thread]
   bool(CLAP_ABI *load)(const clap_plugin_t *plugin, uint32_t index);
} dsds_plugin_sounds_t;

typedef struct dsds_host_sounds {
   // The list is another one: count, order, a name, a group or a flag.
   // [main-thread]
   void(CLAP_ABI *changed)(const clap_host_t *host);
} dsds_host_sounds_t;
```

No function pointer may be NULL.

## The rules

**Threads.** Everything happens on the main thread, whether the plugin is active or not. How a sound that was loaded
reaches the audio thread is the plugin's own business; it must not make the audio thread wait or allocate.

**Texts** are UTF-8 and end with a zero. A name that is too long is cut between two characters. Names need not be
unique, but it helps everybody if those of the plugin's own sounds are.

**The list** has the order of the plugin's own window, and sounds of one group stand together where they do there. Its
places count from 0. The list stays as it is until the plugin calls `changed`: until then a place means the same sound
in every call. So a plugin whose list changes in the background keeps the old one for the host, and exchanges it on the
main thread just before it calls `changed`. If the host has not asked for the list yet, there is nothing to tell.

**`changed`** may be called from any function the plugin runs on the main thread, and the host may ask for the new list
from inside it. It is only about the list. Another current sound is no reason for it.

**`load`** does what a click on this sound in the plugin's window does: the same step in the plugin's undo history, the
same "the project needs saving" (`clap_host_state.mark_dirty`), the same news of parameters that have new values or
names, and a window that is open shows it. If it returns false, nothing has changed. The values of the parameters after
it are those of the sound; a host that still has older ones on their way to the plugin throws them away, as it does
when it loads a state.

**`current`** is the sound the user would name: the one that was loaded last, also if it was edited since. After
loading a state it may be a sound too, if the plugin keeps that in its state. It may change at any time without a call
to the host, for instance through undo, so a host asks when it wants to know.

**A sound with variants** (takes, versions) is a sound for each variant, next to each other, the variant being part of
the name: "One Drop (Bright)", "One Drop (Worn)".

**A plugin without sounds** does not offer the extension.

**Saving a project.** The host saves the plugin's state as always. It does not save a place in this list, which means
nothing on another day.

## An example

A host that loads the sound called "Round Roots":

```c
const dsds_plugin_sounds_t *sounds = plugin->get_extension(plugin, DSDS_EXT_SOUNDS);
if (sounds) {
   dsds_sound_t sound;
   for (uint32_t i = 0; i < sounds->count(plugin); ++i) {
      if (sounds->get(plugin, i, &sound) && strcmp(sound.name, "Round Roots") == 0) {
         sounds->load(plugin, i);
         break;
      }
   }
}
```

A plugin with two kits:

```c
static const char *const KITS[] = {"Dry", "Hall"};

static uint32_t kits_count(const clap_plugin_t *plugin) { return 2; }

static bool kits_get(const clap_plugin_t *plugin, uint32_t index, dsds_sound_t *sound) {
   if (index >= 2) return false;
   memset(sound, 0, sizeof *sound);
   snprintf(sound->name, sizeof sound->name, "%s", KITS[index]);
   snprintf(sound->group, sizeof sound->group, "Kits");
   return true;
}

static uint32_t kits_current(const clap_plugin_t *plugin) { return self(plugin)->kit; }

static bool kits_load(const clap_plugin_t *plugin, uint32_t index) {
   if (index >= 2) return false;
   take_kit(self(plugin), index); // what the button in the window calls
   return true;
}

static const dsds_plugin_sounds_t KIT_SOUNDS = {kits_count, kits_get, kits_current, kits_load};
```

## Other versions

The number in the id belongs to the layout above. Anything that changes the layout or the meaning gets another number,
and a plugin may offer several. Bits of `flags` that are not named here are 0, and a host ignores those it does not
know.

## Where it is implemented here

* Plugins: `crates/plugin-kit/src/sounds.rs`. A plugin implements the trait `Sounds` and registers `PluginSounds`; it
  keeps the list still between two calls of `changed`. `SoundsAsPresets`, registered beside it, answers CLAP's own
  `clap.preset-load` for the sounds that came with the plugin: the location is `CLAP_PRESET_DISCOVERY_LOCATION_PLUGIN`,
  the load key the sound's name. There is no preset discovery, so a host has to get the names from here or from the user.
* Hosts: `crates/plugin-host/src/clap/sounds.rs`, as `Plugin::sounds`, `Plugin::current_sound`, `Plugin::load_sound` and
  `Notice::SoundsChanged`.

Which plugins offer what:

* Upright, Offbeat, Wacka, Roots and Dubwise (`crates/string-shell`): their presets, a factory sound once in each of its
  takes, then the user's own.
* Growl: its presets, then the user's own. Pads: the ready-made kits. The user's kits are files that the window opens
  from anywhere, without a list, so they are not in this one either.
* Raver: its sounds, group by group, then the user's own.
* Keys: its presets by category, then the user's own.
* Horns: the presets of its menu, then the user's own.
* Bubble: the sounds of its browser, then the user's own.
* Grit: the presets of its menu, shelf by shelf.
* Layers: the presets of its menu, group by group. The current one is the one the instrument is named after.
* Strip (the mixing strip), Space, Duck, Sway and Finish: the factory presets of the menu, group by group. They keep none
  of the user's own.
* Drummer, Percussion, Piano, Glass, Stomp and Sweep: their sounds, group by group, then the user's own.
* Scratch, Repeater and Glitch have no list of sounds in their windows, and do not offer the extension. Glitch's "Restore
  the factory pads" is a way back, not a choice; Scratch's moves belong to keys and are all there at once.

## Adding it to one of our plugins

Four steps. `plugins/growl` is the example for a plugin that keeps the user's own sounds as well, `plugins/pads` for one
that has only what it came with.

**1. `src/sounds.rs`**, with `mod sounds;` in `lib.rs`. For a plugin whose window lists `core.presets` and loads with
`core.load_preset(index)`:

```rust
//! The presets as a host sees them that lists them itself: those of the window, in its order.

use crate::MainThread;
use clack_plugin::prelude::{HostMainThreadHandle, PluginError};
use plugin_kit::sounds::{Shelf, Sound, Sounds};

impl Sounds for MainThread<'_> {
    /// Place among the factory presets.
    type Id = usize;

    fn shelf(&self) -> &Shelf<usize> {
        &self.shelf
    }

    fn host(&self) -> HostMainThreadHandle<'_> {
        self.host
    }

    fn list(&self) -> Vec<Sound<usize>> {
        let sound = |(id, p): (usize, &Preset)| Sound { id, name: p.name.into(), group: p.group.into(), user: false };
        self.shared.core.presets.iter().enumerate().map(sound).collect()
    }

    fn current(&self) -> Option<usize> {
        self.shared.core.preset().map(|(index, _edited)| index)
    }

    fn load(&self, id: &usize) -> Result<(), PluginError> {
        self.shared.core.load_preset(*id);
        Ok(())
    }
}
```

`load` calls the very function that the click in the window calls. Undo, "needs saving" and the way to the audio thread
are then right by themselves. If that function takes a sound that cannot be loaded, `load` has to pass the error on.
`Id` must not be a place in the list if the list can change: take what the plugin itself knows a sound by.

**2. `src/lib.rs`**, five places:

```rust
use plugin_kit::sounds::{PluginSounds, Shelf, SoundsAsPresets};

    // in declare_extensions
    builder.register::<PluginSounds>().register::<SoundsAsPresets>();

    // in new_main_thread: the handle that it gets is kept
    Ok(MainThread { shared, host, gui, shelf: Shelf::default() })

pub struct MainThread<'a> {
    shared: &'a Shared<'a>,
    host: HostMainThreadHandle<'a>,
    gui: Gui<Editor>,
    shelf: Shelf<usize>, // the same as `Id`
}
```

**3. Only if the list can change** (the user saves sounds, a folder is read in the background): wherever the core
exchanges its list for one that differs, it sets a flag and wakes the main thread, and `on_main_thread` does

```rust
if core.take_presets_changed() {
    plugin_kit::sounds::refresh(self);
}
```

See `shelve` and `tell_presets_changed` in `plugins/growl/src/core/library.rs`. Telling the host once too often is no
harm: `refresh` compares the lists first.

**4. Tests**, with `plugin-host = { path = "../../crates/plugin-host" }` under `[dev-dependencies]`. Copy
`plugins/pads/tests/common/hosted.rs` (change the name of the crate) and take from `plugins/pads/tests/sounds.rs`: the
list is that of the window; every sound loads as the engine has it, and is the current one then; a place behind the end is
refused. Into the test that counts allocations on the audio thread goes a loop that loads every sound while a note plays.

A window that is open has to show a sound that came from the host. It does if it reads the core with every frame. What it
keeps for itself, such as the name to save under, needs a look: see `follow` in `plugins/growl/src/editor/presets.rs`.
