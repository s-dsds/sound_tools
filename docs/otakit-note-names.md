# Showing a plugin's key names in OTAkit's piano roll

**Audience:** an agent (or developer) working in the OTAkit RUST source tree.
**Goal:** when a track hosts a CLAP plugin that names its keys, show those names on the piano
roll, so that on a Scratch track the user sees "Baby", "Chirp", "Cue 2" instead of bare notes.
**Mechanism:** the standard CLAP extension `clap.note-name`.
**Reference plugin:** Scratch (`com.dsds.scratch`), installed at `~/.clap/Scratch.clap`; it
implements the plugin side from commit `fde9a00` onward.

Companion document: [otakit-automation.md](otakit-automation.md) (parameter and MIDI automation,
the transport header fix, and the host trace used for verification below).

I have not seen OTAkit's source. Statements about OTAkit are **measured** on build 89 through its
headless plugin test, and marked as such. The two piano-roll pictures are **mockups**.

> **Status, build 104 (2026-12-26): done.** Names are shown beside the keys and in the notes, and follow
> `changed`. One remark: the roll opens on the highest named keys, which hides where one plays
> ([otakit-playing-view.md](otakit-playing-view.md), part A). The overview is
> [otakit-build104.md](otakit-build104.md). The rest of this page describes build 89.

Contents:

1. [What "done" looks like](#1-what-done-looks-like)
2. [Where OTAkit stands today](#2-where-otakit-stands-today)
3. [What Scratch reports](#3-what-scratch-reports)
4. [What the host has to do](#4-what-the-host-has-to-do)
5. [UI design hints](#5-ui-design-hints)
6. [Pitfalls](#6-pitfalls)
7. [How to verify](#7-how-to-verify)
8. [Appendix: the extension](#8-appendix-the-extension)

---

## 1. What "done" looks like

- The piano roll of a track whose instrument is a CLAP plugin shows, next to each key the plugin
  named, the plugin's text for that key.
- When the names change in the plugin (the user renames a move, adds a cue, moves a key zone,
  loads a preset), the piano roll updates without reopening anything.
- Plugins that do not implement the extension, and OTAkit's own instruments, look exactly as they
  do today.

## 2. Where OTAkit stands today

Measured on `OTAkit-RUST-Manuel-build89-x86_64.AppImage` with
`PLUGIN_KIT_TRACE=1 otakit-rust --test-greffon clap ~/.clap/Scratch.clap`:

```
plugin-kit trace: host extension clap.note-name missing
```

and the line that Scratch prints when a host asks for its names never appears. The string
`clap.note-name` does not occur in the binary. So build 89 neither offers the host half of the
extension nor reads the plugin half. Both are small.

## 3. What Scratch reports

![Scratch editor: move list with keys, cue flags with keys](otakit-note-names/scratch-editor.png)

*Real screenshot. The move list on the left shows each move's key (C4, C#4, …) and each cue flag
on the waveform shows its key (`1 C2`). These are the names the piano roll should carry.*

For a new instance (one cue, ten factory moves, default key zones):

| index | key | name | port | channel |
|---:|---:|---|---:|---:|
| 0 | 36 | `Cue 1` | -1 | -1 |
| 1 | 60 | `Baby` | -1 | -1 |
| 2 | 61 | `Forward` | -1 | -1 |
| 3 | 62 | `Chirp` | -1 | -1 |
| 4 | 63 | `Transform` | -1 | -1 |
| 5 | 64 | `Flare 1` | -1 | -1 |
| 6 | 65 | `Flare 2` | -1 | -1 |
| 7 | 66 | `Tear` | -1 | -1 |
| 8 | 67 | `Scribble` | -1 | -1 |
| 9 | 68 | `Stab` | -1 | -1 |
| 10 | 69 | `Crab` | -1 | -1 |

Rules Scratch follows:

- One entry per key, in ascending key order, each with a specific key (0..127) and `-1` (any) for
  port and channel. Scratch never uses `key = -1`.
- Move keys start at 60 and cue keys at 36 by default; both bases are user settings. Scratch calls
  key 60 "C4".
- Move names are whatever the user typed (UTF-8). A move left without a name is reported as
  `Move N`, with N counted from 1.
- Cue names are `Cue N`, with N counted from 1, or `Cue N: text` once a cue has a label.
- If the two zones overlap, the key carries the move's name, because the move is what plays.
- At most 72 entries (48 moves, 24 cues).
- The list changes when the user renames, adds, copies or deletes a move, adds or removes a cue,
  changes a key zone in Settings, or when a state is loaded. Loading a shorter sample can remove
  cues too.

How Scratch announces a change:

1. From whatever thread made the edit, it calls `clap_host.request_callback(host)`.
2. When the host then calls `clap_plugin.on_main_thread(plugin)`, Scratch calls
   `clap_host_note_name.changed(host)`, on the main thread, once.
3. It announces only real changes: an edit that leaves every name the same is silent.

If the host does not offer `clap.note-name`, step 2 does nothing.

Source: `plugins/scratch/src/lib.rs` (`PluginNoteNameImpl`), `plugins/scratch/src/doc.rs`
(`key_names`), `plugins/scratch/src/core.rs` (`set_key_names`).

## 4. What the host has to do

Everything here happens on the **main thread**. Nothing touches the audio thread.

### 4.1 Read the names

After `clap_plugin.init()` succeeds:

```rust
// pseudo-code
let ext = plugin.get_extension(c"clap.note-name") as *const clap_plugin_note_name;
let mut names: Vec<NoteName> = Vec::new();
if !ext.is_null() {
    let count = ((*ext).count)(plugin);
    for index in 0..count {
        let mut raw: clap_note_name = zeroed();
        if ((*ext).get)(plugin, index, &mut raw) {
            names.push(NoteName {
                text: c_string_lossy(&raw.name),   // NUL-terminated UTF-8, at most 255 bytes
                port: raw.port,                    // -1 = any
                key: raw.key,                      // -1 = any
                channel: raw.channel,              // -1 = any
            });
        }
    }
}
track.note_names = names;
```

Read them again:

- when the plugin calls `changed` (4.2);
- after `clap_plugin_state.load` (a preset or project load usually renames keys);
- after the plugin is re-created (project open, "Recharge le greffon").

### 4.2 Offer the host half

Return a `clap_host_note_name` from `clap_host.get_extension` for the id `"clap.note-name"`:

```rust
static HOST_NOTE_NAME: clap_host_note_name = clap_host_note_name { changed: Some(note_name_changed) };

unsafe extern "C" fn note_name_changed(host: *const clap_host) {
    // [main-thread] Find the instance from host->host_data, re-read its names (4.1), repaint.
}
```

`changed` only says "ask again". Call `count` / `get` from there or schedule it for the next UI
frame; both are fine, as long as it happens on the main thread.

### 4.3 Honour `request_callback`

Scratch can only reach the main thread through `clap_host.request_callback`. The host must answer
each request by calling `clap_plugin.on_main_thread(plugin)` from its main thread, soon (the next
UI frame is fine). `request_callback` itself may be called from any thread: set an atomic flag and
wake the UI loop. Not measured: whether OTAkit build 89 already does this.

### 4.4 Look a name up

For a note on `(port, channel, key)`, an entry matches when each of its three fields equals the
note's value or is `-1`. If several match, prefer the most specific (fewest `-1`). With Scratch
this reduces to a map from key to text.

An entry with `key = -1` names every key of that port or channel (some plugins use it for a whole
articulation channel). Show it as a track-level caption, not on 128 rows.

Treat an empty text as "no name".

### 4.5 Persistence

Do not save the names in the project. They belong to the plugin's state and are read again after
it loads. If the plugin is missing when a project opens, show plain keys.

## 5. UI design hints

The pictures are mockups drawn for this document. They show structure and content; keep OTAkit's
own style. The orange and teal colours are only there to make the picture readable: the extension
gives one text per key and nothing else, so the host cannot tell a "move" key from a "cue" key.

### 5.1 Full view

![Mockup: piano roll with the plugin's names beside the keys](otakit-note-names/mock-piano-roll.png)

```
          │ A#4 70 │           │
          │ A4  69 │ Crab      │
          │ G#4 68 │ Stab      │
          │ G4  67 │ Scribble  │                              ▐Scribble▌
          │ F#4 66 │ Tear      │                     ▐Tear▌
          │ F4  65 │ Flare 2   │
          │ E4  64 │ Flare 1   │
          │ D#4 63 │ Transform │          ▐Transform    ▌
          │ D4  62 │ Chirp     │     ▐▌ ▐▌
          │ C#4 61 │ Forward   │
          │ C4  60 │ Baby      │▐Baby  ▌
          │ B3  59 │           │
              · · ·
          │ D2  38 │ Cue 3     │
          │ C#2 37 │ Cue 2     │▐▌
          │ C2  36 │ Cue 1     │          ▐▌
          │ B1  35 │           │
```

- Put the text in a column beside the keyboard, or on the key itself if the keys are wide enough.
  Keep the key's own note name or number visible as well: the user still plays these from a
  keyboard.
- Give named rows a slightly different background so the two zones stand out when scrolling.
- Truncate long names with an ellipsis and show the full text on hover.
- Print the name inside a note block when the block is long enough.
- When the piano roll opens on a track with names, scroll so that named keys are in view. With
  Scratch the default zones are two octaves apart (36.. and 60..).
- If OTAkit highlights the key under the mouse or the key being played from a MIDI keyboard, show
  the name there too (status line or tooltip).

### 5.2 Folded view (optional)

![Mockup: only the named keys, like a drum map](otakit-note-names/mock-piano-roll-folded.png)

A toggle ("touches nommées seulement") that shows only the keys the plugin named, one row each,
highest key on top. For Scratch this turns 128 rows into about a dozen and reads like a drum
machine's lane list. Rules that keep it safe:

- Notes on keys that are not named stay in the pattern and stay audible; show a marker that hidden
  notes exist, and never delete them when names change.
- If the plugin reports no names, the toggle is disabled.

### 5.3 Beyond the piano roll

The same lookup is useful anywhere OTAkit shows a note for that track: the step grid if a plugin
track has one, MIDI-learn or keyboard-mapping screens, and the on-screen keyboard.

## 6. Pitfalls

1. **Wrong thread.** `count`, `get` and `changed` are main-thread only.
2. **Field order.** The struct is `name, port, key, channel`, in that order. Swapping `key` and
   `channel` shows every name on key -1.
3. **Reading the names once.** They change while the plugin runs; without `changed` and the
   re-read after state load, the roll goes stale the first time the user renames a move.
4. **Ignoring `request_callback`.** Then Scratch can never announce a change.
5. **Assuming a fixed count.** Re-read `count` every time; entries appear and disappear.
6. **Assuming one zone or sorted keys.** Scratch sorts by key, other plugins may not.
7. **Octave numbering.** Scratch calls key 60 "C4". If OTAkit calls it "C3", that is only a label
   difference; match on key numbers.
8. **Dropping notes** on keys that lost their name.
9. **Non-ASCII names.** Texts are UTF-8 and user-typed.

## 7. How to verify

The host trace described in [otakit-automation.md, section 9](otakit-automation.md#9-how-to-verify)
covers this extension:

```sh
PLUGIN_KIT_TRACE=1 otakit-rust --test-greffon clap ~/.clap/Scratch.clap 2>&1 | grep -i "note"
```

Today:

```
plugin-kit trace: host extension clap.note-name missing
```

Once implemented (the second line appears each time OTAkit calls `count`, in the normal
application as well):

```
plugin-kit trace: host extension clap.note-name offered
plugin-kit trace: the host asked for the note names (11)
```

Checklist, with Scratch on a track and its editor open:

| # | Do | Expect |
|---|---|---|
| 1 | Open the track's piano roll | Keys 60..69 read Baby, Forward, Chirp, Transform, Flare 1, Flare 2, Tear, Scribble, Stab, Crab; key 36 reads Cue 1 |
| 2 | In Scratch, rename "Baby" to something else | The label on key 60 changes within a moment, without closing the piano roll. Trace: another `the host asked for the note names` line. |
| 3 | In Scratch, load a sample and double-click the waveform twice | Keys 37 and 38 gain `Cue 2`, `Cue 3` |
| 4 | Right-click a cue flag in Scratch | The highest cue key loses its name |
| 5 | In Scratch's Settings, lower "Move keys start at" by an octave (Shift-click the minus) | The ten move names move from 60..69 to 48..57 |
| 6 | Press "New" in Scratch's move list | One more named key above the last move |
| 7 | Save the project, reopen it | Names match what Scratch shows, including renamed moves |
| 8 | Open the piano roll of a track with an OTAkit instrument, and of a CLAP plugin without the extension | Unchanged from today |
| 9 | Give a move a name with accents, and a very long one | Displayed correctly; truncated with the full text on hover |

## 8. Appendix: the extension

CLAP 1.2.x, `#[repr(C)]`. `CLAP_NAME_SIZE` is 256.

```rust
pub const CLAP_EXT_NOTE_NAME: &CStr = c"clap.note-name";

struct clap_note_name {              // 262 bytes
    name: [c_char; 256],             // NUL-terminated UTF-8
    port: i16,                       // -1 for every port
    key: i16,                        // -1 for every key
    channel: i16,                    // -1 for every channel
}

struct clap_plugin_note_name {       // from plugin->get_extension("clap.note-name")
    count: unsafe extern "C" fn(plugin: *const clap_plugin) -> u32,                      // [main-thread]
    get: unsafe extern "C" fn(plugin: *const clap_plugin, index: u32,
                              note_name: *mut clap_note_name) -> bool,                   // [main-thread]
}

struct clap_host_note_name {         // returned by host->get_extension("clap.note-name")
    changed: unsafe extern "C" fn(host: *const clap_host),                               // [main-thread]
}
```

Related calls on the core structs:

```
clap_host.request_callback(host)        any thread; the host then calls, on its main thread:
clap_plugin.on_main_thread(plugin)
```

Reference: `include/clap/ext/note-name.h` in <https://github.com/free-audio/clap>.

Other formats, should OTAkit want the same for them: VST3 has
`IUnitInfo::getProgramPitchName`, VST2 has the `effGetMidiKeyName` opcode. Scratch is CLAP only,
so neither is needed for it.
