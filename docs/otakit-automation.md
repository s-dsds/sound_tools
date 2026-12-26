# Automating plugin parameters and MIDI controllers in OTAkit

**Audience:** an agent (or developer) working in the OTAkit RUST source tree.
**Goal:** make OTAmation able to (A) automate the parameters of a hosted CLAP plugin and (B) send
automated MIDI controllers (CC, pitch bend) to it, so that the *Scratch* plugin can be driven from
OTAkit curves and from "ÉCR." live recording.
**Reference plugin:** Scratch (`com.dsds.scratch`), source in this repository, installed at
`~/.clap/Scratch.clap`.

This document was written from the plugin side. I have not seen OTAkit's source. Everything about
OTAkit below is either **measured** (by running build 89 with a tracing build of Scratch) or
**read from its built-in help**, and is marked as such. Names of OTAkit files and UI labels come
from strings in the binary (`src/host/clap.rs`, `src/ui/otamation.rs`, "+ Courbe", "ÉCR.").

> **Status, build 104 (2026-12-26): done** for instruments. Transport header, "+ Courbe", MIDI to the
> plugin, ÉCR. from the editor, live controllers: checked in the running application. Still open:
> parameters of plugins on the *master* ([otakit-plugin-effects.md](otakit-plugin-effects.md), part D), a
> song position that means something ([otakit-song-position.md](otakit-song-position.md)), parameters that
> change names and groups in the list ([otakit-parameter-changes.md](otakit-parameter-changes.md)).
> The overview is [otakit-build104.md](otakit-build104.md). The rest of this page describes build 89.

Contents:

1. [What "done" looks like](#1-what-done-looks-like)
2. [Where OTAkit stands today](#2-where-otakit-stands-today)
3. [What Scratch exposes and expects](#3-what-scratch-exposes-and-expects)
4. [Part A: parameter automation](#4-part-a-parameter-automation)
5. [Part B: MIDI CC and pitch-bend automation](#5-part-b-midi-cc-and-pitch-bend-automation)
6. [Transport fix (prerequisite)](#6-transport-fix-prerequisite)
7. [UI design hints](#7-ui-design-hints)
8. [Pitfalls](#8-pitfalls)
9. [How to verify](#9-how-to-verify)
10. [Appendix: CLAP structs and constants](#10-appendix-clap-structs-and-constants)

---

## 1. What "done" looks like

- On a track that hosts a CLAP plugin, "+ Courbe" lists every automatable parameter of that plugin,
  with the plugin's own names and value texts.
- Drawing a curve for one of them makes the plugin receive `CLAP_EVENT_PARAM_VALUE` events during
  playback and during export, at the right sample, and only when the value changes.
- With "ÉCR." armed, turning a knob **inside the plugin's own editor window** during playback
  writes the movement into that parameter's curve.
- "+ Courbe" also offers MIDI controllers for the plugin (pitch bend, mod wheel, any CC), which are
  sent as `CLAP_EVENT_MIDI` events.
- Curves survive saving and reopening the project and stay attached to the right parameter.
- The transport passed to plugins carries a valid event header.

## 2. Where OTAkit stands today

Measured on `OTAkit-RUST-Manuel-build89-x86_64.AppImage` with
`PLUGIN_KIT_TRACE=1 otakit-rust --test-greffon clap <Scratch.clap>` (see [section 9](#9-how-to-verify)).
This is the headless plugin test path; the normal session path may differ.

| Topic | Observed |
|---|---|
| Host identity | `"OTAkit RUST"`, version `16`, CLAP 1.2.2 |
| Host extensions offered | `clap.params`, `clap.state`, `clap.gui`, `clap.note-ports`, `clap.audio-ports`, `clap.log`, `clap.thread-check`, `clap.timer-support`, `clap.posix-fd-support` |
| Host extensions missing | `clap.latency`, `clap.tail` (not needed here) |
| Parameter discovery | Already works: the test prints all 12 Scratch parameters with range, default and `value_to_text` output |
| Block size | 64 frames; `steady_time` is `-1` |
| Notes | Sent as `CLAP_EVENT_NOTE_ON` / `NOTE_OFF`, with sample offsets inside the block (e.g. `@28`) |
| `out_events` | A list with `try_push` is passed |
| Transport flags | `HAS_TEMPO`, `HAS_BEATS_TIMELINE`, `HAS_TIME_SIGNATURE`, and `IS_PLAYING` while playing; tempo and `song_pos_beats` are filled in |
| Transport header | **Blank**: `size 0, space_id 0, type 0`. Must be fixed, see [section 6](#6-transport-fix-prerequisite) |
| Parameter events | None seen in this test |
| MIDI events | None seen in this test |

Read from the built-in help (not measured):

- "+ Courbe" lists the track's channel-strip settings, KISScool, OTATA, BURGERfilter, SALADfilter and
  "les potentiomètres de l'instrument". Plugins are not mentioned.
- A release note says "greffons VST et CLAP en éditeur d'origine seulement", which suggests plugin
  parameters are not shown as OTAkit controls.
- MIDI import: "les contrôleurs (pitch bend, modulation, …) ne sont pas repris".
- OTAmation curves hold one value per step, glide between points, belong to a pattern or to the
  whole song, and "ÉCR." records knob movements at the playhead.

**Not known:** whether OTAkit already reads `out_events`, whether it implements
`clap_host_params.request_flush`, and how OTAmation stores a curve's target. Check these in the
source first.

## 3. What Scratch exposes and expects

Scratch is a turntable: a sample is the record, "moves" are scratch gestures fired from keys, and
the knobs below change how they sound.

![Scratch editor](otakit-automation/scratch-editor.png)

*Real screenshot. The bottom row holds the automatable controls. In the move editor the orange line
is the drawn move and the pale line is what the current knob values make of it, so automation of
Depth, Cut, Weight or Speed is visible there while it runs.*

### 3.1 Parameters

All 12 have `CLAP_PARAM_IS_AUTOMATABLE`. None is modulatable, per-note, hidden or read-only.
Values are **plain** (not normalised). Ids are permanent; the list never changes at run time, so
Scratch never calls `rescan`. `cookie` is null.

| id | Name | Range | Default | Stepped | Text | Effect | Smoothing in the plugin |
|---:|---|---|---:|:---:|---|---|---|
| 1 | Motor | 0 .. 1 | 0 | yes | `Off` / `On` | Platter motor: the record plays on its own between moves | spins up in 0.12 s, down in 0.35 s |
| 2 | Speed | 0.25 .. 4 | 1 | | `100 %` | Playback rate of moves | 5 ms |
| 3 | Depth | -2 .. 2 | 1 | | `100 %` | How far moves push the record; negative reverses them | 5 ms |
| 4 | Cut | 0 .. 1 | 1 | | `100 %` | How much the move's fader pattern is applied | 5 ms |
| 5 | Weight | 0 .. 1 | 0.15 | | `15 %` | Heaviness of the hand (lag of the needle) | none |
| 6 | Pitch | 0 .. 2 | 1 | | `100 %` | Motor speed | 5 ms |
| 7 | Position | -1 .. 1 | 0 | | `0 %` | Slides the needle by up to ±1 s of audio (range set in Scratch's Settings) | 8 ms |
| 8 | Hand | -1 .. 1 | 0 | | `0 %` | Pushes the record by up to ±0.5 s of audio (range set in Settings) | 8 ms |
| 9 | Volume | -60 .. 6 | 0 | | `0.0 dB`, `-inf dB` at -60 | Output level | 5 ms |
| 10 | Cue | 0 .. 23 | 0 | yes | `1` .. `24` | Selects a cue point **and jumps the needle to it** | 5 ms crossfade on the jump |
| 11 | Tempo Sync | 0 .. 1 | 1 | yes | `Off` / `On` | Move timing follows host tempo | |
| 12 | Manual BPM | 40 .. 240 | 100 | | `100.0 bpm` | Tempo used when Tempo Sync is off or the host gives none | |

Things a host must know about them:

- **Ids are 1..12, indices are 0..11.** `get_info(index)` takes an index; events take the id.
- **Cue is zero-based** in value and one-based in text: value `0` displays as `1`.
- **Cue acts on every event.** Each `PARAM_VALUE` for id 10 relocates the needle, even if the value
  is the one already set. Sending it again on purpose retriggers the cue; sending it every block
  pins the needle in place.
- Speed is the only parameter with a non-linear feel (the plugin's own knob is logarithmic). CLAP
  has no way to tell the host; a linear curve works, it just spends most of its height above 100 %.
- Scratch clamps out-of-range values and rounds stepped ones.

Source: `plugins/scratch/src/params.rs`, `crates/plugin-kit/src/params.rs`.

### 3.2 Events Scratch accepts

One note input port (index 0, id 1, "Keys"), dialects `CLAP | MIDI`, preferred `MIDI`.
Events are applied at their `time` offset; the block is split there.

| Event | Handling |
|---|---|
| `CLAP_EVENT_NOTE_ON` / `NOTE_OFF` | Keys from 60 up fire moves, keys from 36 up jump to cues (both bases are settings). Velocity and channel are ignored. |
| `CLAP_EVENT_NOTE_CHOKE` | Stops the running move |
| `CLAP_EVENT_PARAM_VALUE` | Sets the parameter; wildcards (`-1`) expected for note_id, port, channel, key |
| `CLAP_EVENT_MIDI` | See below |
| anything else | Ignored |

MIDI bytes (`data[0] & 0xF0` decides; the channel nibble is ignored):

| Message | Handling |
|---|---|
| `0x90 key vel>0` | Same as note on |
| `0x80 key _`, `0x90 key 0` | Same as note off |
| `0xB0 cc value` where `cc` = the hand controller (default **CC 1**, 0..119 or off in Settings) | Pushes the record forward: `value / 127` of the hand range. Unipolar, 0 = released. |
| `0xB0 120 _`, `0xB0 123 _` | Stops the running move |
| `0xE0 lsb msb` (if "Pitch wheel moves the record" is on, default on) | Pushes the record both ways: `((msb << 7 | lsb) - 8192) / 8191` of the hand range |
| other CCs | Ignored today |

The hand CC and the pitch wheel write the same value: the last message of either kind wins. That
value is added to the Hand parameter and the sum is clamped to ±1.

Source: `plugins/scratch/src/processor.rs` (`handle_event`), `crates/scratch-engine/src/engine.rs` (`midi`).

### 3.3 Events Scratch emits

Only for changes made **by the user in Scratch's editor** (a knob, a click on a cue flag). Never
for values the host sent.

```
CLAP_EVENT_PARAM_GESTURE_BEGIN  param_id
CLAP_EVENT_PARAM_VALUE          param_id, value   (one or more, possibly over many blocks)
CLAP_EVENT_PARAM_GESTURE_END    param_id
```

- They appear in `out_events` of the next `process` call, all with `time = 0`.
- A click (cue flag, toggle) produces begin, value and end in the same block.
- After queueing an edit Scratch calls `clap_host_params.request_flush`, **from its own window
  thread, not the host's main thread**. That is allowed by CLAP (`[thread-safe, !audio-thread]`).
- While the plugin is not being processed, the same events come out of `clap_plugin_params.flush`.

### 3.4 What Scratch reads from the transport

- `CLAP_TRANSPORT_HAS_TEMPO` + `tempo`: move timing when Tempo Sync is on.
- `CLAP_TRANSPORT_IS_PLAYING`: the motor only runs while the host plays (a Scratch setting can
  turn that off). OTAkit already sets and clears this flag correctly.

## 4. Part A: parameter automation

### 4.1 Discovery (main thread)

Already present in the `--test-greffon` path. For OTAmation, per plugin instance:

1. `count()`, then `get_info(index)` for each index.
2. Keep parameters with `flags & CLAP_PARAM_IS_AUTOMATABLE`, skip `IS_HIDDEN` and `IS_READONLY`.
3. Store per parameter: `id`, `name`, `module`, `min_value`, `max_value`, `default_value`,
   `flags`, `cookie`.
4. Implement `clap_host_params.rescan` (main thread): on `RESCAN_INFO` or `RESCAN_ALL` re-read the
   list and re-match curves by id; on `RESCAN_VALUES` re-read values with `get_value`; on
   `RESCAN_TEXT` refresh displayed texts. Scratch never calls it, other plugins do.
5. After `clap_plugin_state.load`, re-read every value with `get_value`.

### 4.2 Curve target and value mapping

- **Key a curve by `(track or plugin slot, parameter id)`**, never by index or name. Save the name
  too, for display when the plugin is missing.
- If OTAmation curves are normalised 0..1, map linearly: `plain = min + n * (max - min)`.
  For `CLAP_PARAM_IS_STEPPED`, round `plain` to the nearest integer **after** mapping.
- Show values with `value_to_text(id, plain)`; never format them yourself. Accept typed values
  through `text_to_value`.
- A new curve starts on the parameter's current value (`get_value`), as OTAmation does for its own
  settings.
- Draw a reference line at `default_value`.

### 4.3 Playback: sending values

For each automated parameter, on the audio thread, while building the block's input events:

```rust
// pseudo-code, per block
for curve in automated_params {
    if curve.touched_by_user { continue; }            // see 4.4
    for (offset, plain) in curve.changes_in(block) {   // see "resolution" below
        if plain == curve.last_sent { continue; }
        in_events.push(clap_event_param_value {
            header: clap_event_header {
                size: size_of::<clap_event_param_value>() as u32,
                time: offset,                          // 0 .. frames_count - 1
                space_id: CLAP_CORE_EVENT_SPACE_ID,    // 0
                type_: CLAP_EVENT_PARAM_VALUE,         // 5
                flags: 0,
            },
            param_id: curve.param_id,
            cookie: curve.cookie,                      // from get_info, or null
            note_id: -1, port_index: -1, channel: -1, key: -1,
            value: plain,
        });
        curve.last_sent = plain;
    }
}
in_events.sort_by_time_stable();                       // CLAP requires ascending time
```

Rules:

- **Send on change only.** Compare with the last value sent for that parameter. This is a
  correctness requirement for Scratch's Cue (see 3.1), and good practice for every plugin.
- **Resolution.**
  - Continuous parameters: one event per block at `time = 0`, with the curve evaluated at the
    block's start, is enough at 64-frame blocks. With larger blocks, emit one every 64 frames.
  - Stepped parameters and hard steps in a curve ("paliers"): one event at the exact sample where
    the step falls, like a note.
- **Ordering at the same sample:** parameter events before note-ons. A Cue change and a move key on
  the same step must reach the plugin in that order, or the move starts from the old cue.
- **Chase.** When playback starts, after a seek, when a loop wraps and when the pattern changes,
  send the curve's value at the new position once for every automated parameter, and reset
  `last_sent`. This is the one case where an unchanged value is sent again.
- **Export / bounce** must run the same code.
- **Parameters without a curve** get no events. Their value lives in the plugin's state.
- **End of a curve or deleted curve:** do what OTAmation does for its own settings (hold the last
  value, or restore the value from before). Be consistent.

If OTAkit ever stops calling `process` for a plugin (bypass, frozen track), pending values and the
plugin's own edits must go through `clap_plugin_params.flush(in, out)` instead: on the audio thread
if the plugin is active, on the main thread if not, and never at the same time as `process`.

### 4.4 Recording from the plugin's editor ("ÉCR.")

After **every** `process` (and `flush`) call, read `out_events`:

| Event | Host action |
|---|---|
| `PARAM_GESTURE_BEGIN id` | Mark the parameter as touched. Stop sending its automation. If "ÉCR." is armed and the transport plays, start a recording pass for it (create the curve if needed). |
| `PARAM_VALUE id, value` | Store as the parameter's current value. If recording, write it to the curve at the playhead. Mark the project modified. |
| `PARAM_GESTURE_END id` | Clear touched. Finish the recording pass. Automation resumes from the curve. |

- **Never send a value back to the plugin because the plugin reported it.** No echo.
- A `PARAM_VALUE` without a surrounding gesture is legal: treat it as a one-block gesture.
- A begin, value and end can all arrive in one block (clicks). Handle them in order.
- Guard against a missing `GESTURE_END` (plugin window closed mid-drag): clear touched when the
  editor closes and when the plugin is deactivated.
- `out_events.try_push` runs on the audio thread: copy the event into a preallocated lock-free
  queue and let the UI thread drain it. No allocation, no locks.
- Stepped parameters record as steps, not glides.

`clap_host_params.request_flush(host)`: must be callable from any non-audio thread. Set an atomic
flag. If the plugin is being processed, nothing else is needed (the next `process` carries the
events). If not, call `clap_plugin_params.flush` from the main thread.

`clap_host_params.clear(host, id, flags)` (main thread): on `CLAP_PARAM_CLEAR_AUTOMATIONS` or
`CLEAR_ALL`, delete that parameter's curve.

### 4.5 Persistence

- Save per curve: plugin slot, parameter **id**, the name at save time, and the points.
- On load, after the plugin is created and its state restored, match curves by id. If the id is
  gone, keep the curve, show it as orphaned, do not send anything for it.
- The plugin's own parameter values are part of its `clap.state` blob. Do not also save them.

## 5. Part B: MIDI CC and pitch-bend automation

### 5.1 When to offer it

Per plugin, read `clap.note-ports`: for each input port, if
`supported_dialects & CLAP_NOTE_DIALECT_MIDI` (bit 1), MIDI messages can be sent to that port.
Scratch: port index 0, dialects `CLAP | MIDI`. OTAkit can keep sending notes as
`CLAP_EVENT_NOTE_ON/OFF` and add controllers as `CLAP_EVENT_MIDI` on the same port.

### 5.2 The event

```rust
clap_event_midi {
    header: clap_event_header {
        size: size_of::<clap_event_midi>() as u32,
        time: offset,
        space_id: CLAP_CORE_EVENT_SPACE_ID,   // 0
        type_: CLAP_EVENT_MIDI,               // 10
        flags: 0,                             // CLAP_EVENT_IS_LIVE (1) for live keyboard input
    },
    port_index: 0,                            // index of the note port, not its id
    data: [status, d1, d2],
}
```

| Controller | Curve range | Bytes |
|---|---|---|
| Control change `cc` | 0 .. 127, integers | `[0xB0 \| ch, cc, value]` |
| Pitch bend | -8192 .. +8191, centre 0 | `v = bend + 8192; [0xE0 \| ch, v & 0x7F, v >> 7]` |
| Channel pressure (optional) | 0 .. 127 | `[0xD0 \| ch, value, 0]` |

Use channel 0 unless the track has a channel setting.

### 5.3 Playback rules

Same engine as parameter curves, with these differences:

- Quantise first, then compare: send only when the **7-bit** (or 14-bit) value changes. A slow ramp
  then produces at most 127 messages, not one per block.
- Chase on start, seek, loop wrap and pattern change, as in 4.3.
- **On stop**, and when a controller curve is deleted or muted, send the controller's rest value
  once: pitch bend centre (`[0xE0, 0x00, 0x40]`), CC value 0 for mod wheel style controllers. With
  Scratch, a controller left at its last value keeps the record pushed aside.
- Do not send CC 120 or CC 123 as part of ordinary stop handling unless OTAkit already does so for
  notes; in Scratch they stop the running move, which is the right effect for a panic button.

### 5.4 Live controllers and recording

- Forward pitch bend and CCs arriving from the user's MIDI keyboard to the plugin of the track that
  receives its notes, as `CLAP_EVENT_MIDI` with `CLAP_EVENT_IS_LIVE`. Today this is the most direct
  way to "scratch by hand" in Scratch: the mod wheel or pitch wheel moves the record.
- With "ÉCR." armed and the transport playing, write those incoming controllers into the matching
  controller curve, creating it if needed, exactly like knob movements.
- While a controller is being recorded, do not also play back its old curve (same touch rule as
  4.4; treat "no message for 500 ms" as the end of the gesture, since MIDI has no gesture end).
- MIDI file import can now keep controllers instead of dropping them: one curve per CC and one for
  pitch bend.

### 5.5 Parameter or controller: which to prefer

Prefer parameter automation whenever the plugin has a parameter for the job. Parameter ids are
stable and carry names, ranges and texts; a CC's meaning depends on a mapping inside the plugin
that may change. CLAP's own guidance says the same. With Scratch:

| Want | Use |
|---|---|
| Draw or record Depth, Cut, Speed, Weight, Pitch, Volume, Motor, Cue | Parameter curves |
| Push the record from a drawn curve | Parameter **Hand** (id 8) or **Position** (id 7) |
| Push the record from a hardware wheel, live or recorded | Pitch bend or CC 1 |

Do not run a Hand parameter curve and a mod-wheel curve at once unless the sum is intended: Scratch
adds them.

## 6. Transport fix (prerequisite)

Every `clap_process.transport` OTAkit passes has a zeroed header. The spec requires a valid one,
and plugins built on strict frameworks (clack, used by Scratch) reject the whole `process` call.
Scratch works around it and prints, once:

```
plugin-kit: the host passes clap_process.transport with an invalid event header (space_id 0, type 0, size 0; expected space_id 0, type 9, size 104). Using its tempo and position anyway.
```

Fix, wherever the transport struct is filled:

```rust
transport.header = clap_event_header {
    size: size_of::<clap_event_transport>() as u32,  // 104 on x86-64
    time: 0,
    space_id: CLAP_CORE_EVENT_SPACE_ID,              // 0
    type_: CLAP_EVENT_TRANSPORT,                     // 9
    flags: 0,
};
```

The same header rule applies to every event OTAkit creates: `size` is the size of the whole event
struct, `space_id` is 0, `type_` is the event's constant.

Optional while there: pass a real `steady_time` (a running frame counter) instead of `-1`.

## 7. UI design hints

The two images below are **mockups drawn for this document**, not OTAkit screenshots. They show
structure and content. Keep OTAkit's own visual style, wording and curve editing gestures.

### 7.1 "+ Courbe" picker

![Mockup of the "+ Courbe" picker](otakit-automation/mock-courbe-picker.png)

```
+ Courbe                                     piste 3 : Scratch
┌ Tranche ───────────┐ ┌ Greffon : Scratch (CLAP) ──────────┐ ┌ MIDI vers le greffon ───────────┐
│ Volume             │ │ Motor       paliers           Off  │ │ Molette de hauteur (pitch bend) │
│ Panoramique        │ │ Speed                       100 %  │ │ Molette de modulation (CC 1)    │
│ Filtre             │ │ Depth                       100 %  │ │ Expression (CC 11)              │
│ Saturation         │ │ Cut                         100 %  │ │ Sustain (CC 64)                 │
│ Pompe              │ │ Weight                       15 %  │ │ Autre CC…  [0-119]              │
│ Envoi écho         │ │ Pitch                       100 %  │ └─────────────────────────────────┘
│ Envoi réverbération│ │ Position                      0 %  │
└────────────────────┘ │ Hand                          0 %  │
                       │ Volume                     0.0 dB  │
                       │ Cue         paliers             1  │
                       │ Tempo Sync  paliers            On  │
                       │ Manual BPM              100.0 bpm  │
                       └────────────────────────────────────┘
```

- The plugin section is built from `clap.params` at the moment the list opens: plugin order, plugin
  names, current value as text on the right.
- Group by `clap_param_info.module` when it is not empty (Scratch leaves it empty). Add a search
  field once a plugin has more than about 30 parameters.
- Mark stepped parameters; mark parameters that already have a curve.
- The MIDI section appears only if the plugin has a MIDI-capable note port.
- Insert effects on the track and on the master get the same treatment, one section per plugin.

### 7.2 Curves

![Mockup of four OTAmation curves on a Scratch track](otakit-automation/mock-otamation-lanes.png)

```
Scratch · Depth   (continu)      200 % ┤          ●────●
                                 100 % ┤●────●╲__●      ╲          ← reference line at default
                                -200 % ┤                 ╲●        readout: "pas 7 : 74 %"

Scratch · Cue     (paliers 1-24)       ┤          ┌3───┐
                                       ┤     ┌2───┘    │           one event at each ● only
                                     1 ┤1────┘         └1────

MIDI · Molette de modulation (CC 1) 127┤   ╱╲     ╱╲     ╱╲
                                     0 ┤__╱  ╲___╱  ╲___╱  ╲____

MIDI · Molette de hauteur    +8191 ┤      ╭──╮
                                 0 ┤─────╯    ╲      ╭──          centre line at 0
                             -8192 ┤           ╰────╯
```

- Lane title: plugin name and parameter name. Axis captions and the hover readout come from
  `value_to_text` at the lane's minimum, maximum and hovered value.
- Bipolar ranges (Depth, Position, Hand, pitch bend) get a centre line. Every lane gets a faint
  line at the default value.
- Stepped parameters draw and edit as a staircase that snaps to whole values; the value label sits
  on each step (`1`, `2`, `3` for Cue, `Off` / `On` for Motor).
- Controller lanes snap to integers and show raw numbers (0..127, -8192..+8191).
- While a parameter is touched from the plugin's editor (between gesture begin and end), highlight
  its lane; while it is being recorded, show it in the "ÉCR." colour.
- OTAkit cannot put its "automated" mark on knobs inside a plugin's own window. Put the mark on the
  lane and in the "+ Courbe" list. Scratch moves its own knobs when it receives values, so the
  user sees automation running in the plugin window.

## 8. Pitfalls

1. **Id versus index.** `get_info` takes an index; `get_value`, texts and events take the id.
   Scratch's ids are index + 1, which hides the bug until a second plugin is tried.
2. **Plain values, not 0..1.** Depth at "0.5" is 50 %, not the middle of its range.
3. **Resending unchanged values.** Wasteful everywhere, harmful for Scratch's Cue.
4. **Unsorted `in_events`.** Notes, parameter values and MIDI must be merged in ascending `time`.
5. **Zeroed event headers.** `size`, `space_id` and `type_` must be set on every event.
6. **Echoing the plugin's own changes** back to it, or playing a curve against the user's hand
   during a gesture.
7. **Doing work on the audio thread** when reading `out_events` (allocation, locks, UI calls).
8. **`request_flush` assumed to be on the main thread.** Scratch calls it from another thread.
9. **Calling `flush` concurrently with `process`.** Never.
10. **Controller left hanging** at a non-rest value after stop.
11. **Automation missing from export.**
12. **Stepped values interpolated**: a Cue gliding from 1 to 3 would pass through 2 and jump there.

## 9. How to verify

### 9.1 The trace

Scratch (from commit `507ace7` onward, already installed at `~/.clap/Scratch.clap`) logs what the host does when `PLUGIN_KIT_TRACE=1` is in
the host's environment. Output goes to stderr, prefixed `plugin-kit trace:`. It works in the normal
application and in the headless test:

```sh
PLUGIN_KIT_TRACE=1 otakit-rust --test-greffon clap ~/.clap/Scratch.clap 2>&1 | grep plugin-kit
```

It prints the host identity, which host extensions are offered, the first three blocks in full,
and afterwards every block that carries input events or a change of transport flags (capped at
2000 lines). Today's output, abridged:

```
plugin-kit trace: host "OTAkit RUST" 16 by "OTAkit", CLAP 1.2.2
plugin-kit trace: host extension clap.params offered
...
plugin-kit trace: block 0: 64 frames, steady_time -1, 0 in events, out_events present, 1 output port(s)
plugin-kit trace:   transport: header(size 0, space 0, type 0), flags 0b11011 (tempo true, beats true, seconds false, tsig true, playing true, recording false, loop false), tempo 120, song_pos_beats 0.0000, bar 0
plugin-kit: the host passes clap_process.transport with an invalid event header (...)
plugin-kit trace: block 34: 64 frames, steady_time -1, 1 in events, out_events present, 1 output port(s)
plugin-kit trace:   @28 NOTE_ON key 60 channel 0 port 0 velocity 0.709
```

Lines to expect once the work is done:

```
plugin-kit trace:   transport: header(size 104, space 0, type 9), flags ...
plugin-kit trace:   @0 PARAM_VALUE id 3 value 0.62 (note_id -1, port -1, channel -1, key -1, header flags 0b0)
plugin-kit trace:   @17 PARAM_VALUE id 10 value 2 (note_id -1, port -1, channel -1, key -1, header flags 0b0)
plugin-kit trace:   @0 MIDI port 0 [0xb0, 1, 96]
plugin-kit trace:   @0 MIDI port 0 [0xe0, 0, 64]
```

The trace shows what the plugin **receives**. It does not show what the host does with
`out_events`; check that in OTAkit.

Source: `crates/plugin-kit/src/trace.rs`.

### 9.2 Checklist

Set-up: a track with Scratch, a sample loaded (drop an audio file on its editor), two or three
cues (double-click the waveform), Scratch's editor open.

| # | Do | Expect |
|---|---|---|
| 1 | Run the trace command above | Transport header reads `size 104, space 0, type 9`; the "invalid event header" line is gone |
| 2 | Open "+ Courbe" on the Scratch track | 12 parameters listed with the texts of [3.1](#31-parameters); a MIDI section |
| 3 | Draw a Depth ramp from 100 % to -100 % over the pattern; hold a move key (C4 = key 60) while playing | Trace: `PARAM_VALUE id 3` going from `1` to `-1`, ascending times, no repeats. In Scratch: the Depth knob turns and the pale line in the move editor shrinks, then flips. The scratch audibly reverses direction. |
| 4 | Draw a Cue staircase 1, 2, 3 on beats, Motor on | Trace: exactly one `PARAM_VALUE id 10` per step, values `0`, `1`, `2`, at the beat's sample offset. In Scratch: the needle jumps to each flag once and plays on. |
| 5 | Loop that pattern | One Cue event at the loop start (chase), none while a step holds |
| 6 | Put a Cue step and a move key on the same step | Trace shows the `PARAM_VALUE` before the `NOTE_ON` at the same `@time`; the move starts at the new cue |
| 7 | Arm "ÉCR.", play, drag Scratch's Cut knob in its window | A "Scratch · Cut" curve is written. During the drag the trace shows **no** `PARAM_VALUE id 4` coming in. On the next pass the knob moves by itself. |
| 8 | Arm "ÉCR.", play, click cue flags in Scratch's waveform | A stepped "Scratch · Cue" curve is written |
| 9 | Draw a curve on "Molette de modulation (CC 1)" | Trace: `MIDI port 0 [0xb0, 1, v]`, only when `v` changes. In Scratch: the needle is pushed forward and comes back. |
| 10 | Draw a pitch-bend curve; stop the transport mid-curve | Trace: `[0xe0, lsb, msb]`; on stop a final `[0xe0, 0, 64]`. The record returns to rest. |
| 11 | Move the keyboard's pitch wheel, transport stopped | Trace shows the MIDI events; the needle follows the wheel |
| 12 | Save, close, reopen the project | Curves are attached to the same parameters and play back the same |
| 13 | Export audio | The export contains the automation (compare with playback) |
| 14 | Stop the transport | Trace: flags change to `playing false`; Scratch's motor stops |

## 10. Appendix: CLAP structs and constants

CLAP 1.2.x, `#[repr(C)]`. Sizes are for x86-64; use `size_of` in code.

```rust
struct clap_event_header {          // 16 bytes
    size: u32,      // size of the whole event, header included
    time: u32,      // sample offset in the block
    space_id: u16,  // CLAP_CORE_EVENT_SPACE_ID = 0
    type_: u16,
    flags: u32,     // CLAP_EVENT_IS_LIVE = 1, CLAP_EVENT_DONT_RECORD = 2
}

struct clap_event_param_value {     // 56 bytes, type 5
    header: clap_event_header,
    param_id: u32,
    cookie: *mut c_void,            // from clap_param_info, or null
    note_id: i32,                   // -1
    port_index: i16,                // -1
    channel: i16,                   // -1
    key: i16,                       // -1
    value: f64,                     // plain value, min_value ..= max_value
}

struct clap_event_param_gesture {   // 20 bytes, types 7 (begin) and 8 (end)
    header: clap_event_header,
    param_id: u32,
}

struct clap_event_midi {            // 24 bytes, type 10
    header: clap_event_header,
    port_index: u16,
    data: [u8; 3],
}

struct clap_event_transport {       // 104 bytes, type 9
    header: clap_event_header,
    flags: u32,
    song_pos_beats: i64,            // fixed point, 1 << 31 per beat
    song_pos_seconds: i64,          // fixed point, 1 << 31 per second
    tempo: f64,                     // bpm
    tempo_inc: f64,
    loop_start_beats: i64, loop_end_beats: i64,
    loop_start_seconds: i64, loop_end_seconds: i64,
    bar_start: i64,
    bar_number: i32,
    tsig_num: u16, tsig_denom: u16,
}
```

```
Event types          NOTE_ON 0, NOTE_OFF 1, NOTE_CHOKE 2, NOTE_END 3, NOTE_EXPRESSION 4,
                     PARAM_VALUE 5, PARAM_MOD 6, PARAM_GESTURE_BEGIN 7, PARAM_GESTURE_END 8,
                     TRANSPORT 9, MIDI 10, MIDI_SYSEX 11, MIDI2 12

Param flags          IS_STEPPED 1<<0, IS_PERIODIC 1<<1, IS_HIDDEN 1<<2, IS_READONLY 1<<3,
                     IS_BYPASS 1<<4, IS_AUTOMATABLE 1<<5, IS_MODULATABLE 1<<10,
                     REQUIRES_PROCESS 1<<15, IS_ENUM 1<<16

Rescan flags         VALUES 1<<0, TEXT 1<<1, INFO 1<<2, ALL 1<<3
Clear flags          ALL 1<<0, AUTOMATIONS 1<<1, MODULATIONS 1<<2

Transport flags      HAS_TEMPO 1<<0, HAS_BEATS_TIMELINE 1<<1, HAS_SECONDS_TIMELINE 1<<2,
                     HAS_TIME_SIGNATURE 1<<3, IS_PLAYING 1<<4, IS_RECORDING 1<<5,
                     IS_LOOP_ACTIVE 1<<6, IS_WITHIN_PRE_ROLL 1<<7

Note dialects        CLAP 1<<0, MIDI 1<<1, MIDI_MPE 1<<2, MIDI2 1<<3
```

Extension `clap.params`:

```
plugin side (clap_plugin_params)                         thread
  count(plugin) -> u32                                   main
  get_info(plugin, index, *mut clap_param_info) -> bool  main
  get_value(plugin, id, *mut f64) -> bool                main
  value_to_text(plugin, id, value, buf, cap) -> bool     main
  text_to_value(plugin, id, text, *mut f64) -> bool      main
  flush(plugin, in_events, out_events)                   audio if active, else main; never during process

host side (clap_host_params)
  rescan(host, flags)                                    main
  clear(host, id, flags)                                 main
  request_flush(host)                                    any thread except audio
```

Reference: the CLAP headers `include/clap/ext/params.h` and `include/clap/events.h` in
<https://github.com/free-audio/clap>. The long comment at the top of `params.h` describes the
automation and gesture protocol this document follows.
