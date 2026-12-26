# OTAkit build 104 and our nine plugins: what works, what is missing

**Audience:** an agent (or developer) working in the OTAkit RUST source tree.
**Subject:** `OTAkit-RUST-build104-x86_64.AppImage` (saved 2026-12-26), tested with Scratch, Repeater,
Glitch, Pads, Growl, Upright, Offbeat, Wacka and Roots.

This page is the map: the state of each plugin, the gaps in order of urgency, and how it was
measured. Each gap has its own document with the details, pictures and a checklist.

| | Document | In one line |
|---|---|---|
| **1** | [otakit-plugin-effects.md](otakit-plugin-effects.md) | Repeater or Glitch on the master silences the whole song; plugin effects belong on every strip, and some are played with notes |
| **2** | [otakit-song-position.md](otakit-song-position.md) | Plugins are told a random place in the song at each press of Play |
| **3** | [otakit-parameter-changes.md](otakit-parameter-changes.md) | A plugin that renames its parameters is not heard; 233 parameters in a flat list |
| **4** | [otakit-multi-outputs.md](otakit-multi-outputs.md) | Only the first output of a plugin reaches the mixer: Pads has 16 |
| **5** | [otakit-playing-view.md](otakit-playing-view.md) | The piano roll opens on the wrong octave, shows no velocity; space bar and file drops with an embedded editor |
| | [Smaller gaps](#smaller-gaps) below | Tail, latency, remote-control pages, test harness |

Written against build 89 and still valid as reference:
[otakit-automation.md](otakit-automation.md) (**done** since build 90, except for effects),
[otakit-note-names.md](otakit-note-names.md) (**done**, one remark on the opening octave),
[otakit-keyed-effects.md](otakit-keyed-effects.md) (**open**, now part of document 1).

I have not seen OTAkit's source. Each statement about OTAkit is marked: **measured** (in the running
application or its headless test), **read** (in its manual or menus) or **not measured**. Pictures
named `real-…` are screenshots, those named `mock-…` are proposals.

## What build 90 to 104 already brought

All of this was checked in the running application, and it works:

- a valid transport header, a real `steady_time`, the build number in the host's version;
- "+ Courbe › Greffon": names, value texts, search, "paliers" for stepped parameters; curves play back;
- "ÉCR." records knobs moved in a CLAP editor window (tried with Upright's *Bend Range*: the curve is
  written and comes back as `PARAM_VALUE` on the next pass);
- "MIDI vers le greffon": pitch bend, modulation, expression, sustain, pressure, any CC; a master
  keyboard's wheels go through;
- `clap.note-name`: names beside the keys and in the notes, refreshed when the plugin says `changed`;
- plugin state saved with the project and restored; `CC 123` sent on stop;
- all nine plugins load, show their editor in the panel or in a window of its own, and list all
  their parameters.

## State of each plugin

| Plugin | Usable today | What stands in the way |
|---|---|---|
| **Scratch** | yes | file drops (5) |
| **Repeater** | **no** | silences the song on the master (1), cannot sit on a track (1), gets no notes (1), `Snap` follows a random grid (2) |
| **Glitch** | **no** | the same; `Chaos` gives a different result at each Play (2) |
| **Pads** | yes, on one strip | outputs 2 to 16 are lost (4); the roll hides Kick to Snare 2 at first (5); file drops (5) |
| **Growl** | yes | synced wobbles start at a random phase (2); 233 parameters in one list (3) |
| **Upright** | yes, without Groove | patterns start in the middle of the bar (2); the roll opens five octaves too high (5) |
| **Offbeat** | yes, without Groove | the same. For a skank, being off the beat by a random amount is fatal |
| **Wacka** | yes, without Groove | the same |
| **Roots** | yes, without Groove | the same |

The numbers point to the documents above. The next version of the four instruments has a modular
rack of effects whose knobs change names with the devices in it: that needs document 3.

**What a user can do until then:** in the Groove of the four instruments, set *Start* to *Key*
(the pattern then starts with the first note instead of following the song).

## Order of work

1. **The master bug** (document 1, part A). One wrong classification; it makes a song silent.
2. **The song position** (document 2). A few lines in the transport code; it repairs six plugins at once.
3. **Plugin effects on tracks, and notes for them** (document 1, parts B and C). The largest piece.
4. **Parameter rescan** (document 3, part A). Small.
5. **Opening octave and velocity in the piano roll** (document 5, parts A and B). Small to medium.
6. **Several outputs** (document 4). Medium; only Pads needs it today, but most drum plugins do.
7. The rest.

## Smaller gaps

Measured: build 104 offers `clap.params`, `clap.state`, `clap.gui`, `clap.note-name`,
`clap.note-ports`, `clap.audio-ports`, `clap.log`, `clap.thread-check`, `clap.timer-support` and
`clap.posix-fd-support`. It does not offer the ones below. None of them blocks a plugin of ours.

| Extension | What it would give | Urgency |
|---|---|---|
| `clap.tail` | How long a plugin sounds on after its last note. The export of separate tracks adds a fixed four seconds (read); a dub echo can be longer. Ask `tail.get()` and use the larger of both; `u32::MAX` means endless: cap it, for instance at 30 s | medium |
| `clap.latency` | Delay compensation. Ours all have none, but limiters and linear-phase equalizers do: on a track they would come late against the others as soon as effects can sit on tracks | medium, with document 1 |
| `clap.remote-controls/2` | Pages of eight knobs chosen by the plugin. The manual says MIDI-learn reaches the *first 16* parameters of a plugin; for Growl those are 16 settings of oscillator 1. With pages, a controller with eight knobs gets the eight that matter. We will provide pages once a host asks for them | medium |
| `clap.track-info/1` | Name and colour of the track, for the plugin's window | low |
| `clap.preset-load/2` with preset discovery | Factory sounds in OTAkit's own list | low: each of our plugins has its own browser |
| `clap.audio-ports-config`, `clap.voice-info`, `clap.context-menu`, `clap.thread-pool` | | not needed by us |

Two more:

- **The headless test feeds effects silence** (measured: `--test-greffon` renders Repeater and Glitch
  with peak 0.000). Give plugins with an audio input a drum loop or bursts of noise, and print the
  peak of input and output. With that, the bug of document 1 would have shown at once.
  The test also starts at position 0, which the application never does (document 2).
- **The manual** still lists "Il n'y a pas encore d'automation" under "Limites connues".

## On our side

Found while testing, and ours to fix:

- Our editors took the keyboard at every click, not only when a text field is clicked, and kept keys
  they had no use for, so the space bar did nothing in OTAkit. **Mended on our side on 26 December**,
  tested in build 104: the space bar starts and stops the song after a click in our editor. See document 5, part D.

## How this was measured

- **Headless**, for each plugin:

  ```sh
  PLUGIN_KIT_TRACE=1 otakit-rust --test-greffon clap ~/.clap/Repeater.clap
  ```

- **In the application**, started on a hidden X display with a home folder of its own, no sound card
  and no MIDI; `PLUGIN_KIT_TRACE=1` prints what our plugins receive. The hidden display has no window
  manager; where that matters the text says so.
- **With a probe**: [`otakit-build104/probe`](otakit-build104/probe/src/lib.rs), a 146-line CLAP file with three plugins,
  for things our plugins do not do or do not print:

  | Plugin | What it does |
  |---|---|
  | Probe Synth | three stereo outputs (Main, Kick, Snare) and sounds **only on the second**; every 8 s it renames two parameters, hides or shows a third, renames its keys, and calls `rescan` |
  | Probe FX | an effect with a note input port; writes down the peak of its input and how many notes are held |
  | Probe FX no keys | the same without the note port |

  ```sh
  cd docs/otakit-build104/probe
  cargo build --release --target-dir /tmp/probe-target
  cp /tmp/probe-target/release/libprobe.so ~/.clap/Probe.clap     # writes to ~/probe.log
  ```

  It writes a file from the audio thread: remove it after the test.
