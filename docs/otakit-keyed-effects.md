# Playing effect plugins from notes in OTAkit

For an agent working on OTAkit's plugin host. Two effect plugins in this repo, **Repeater** and
**Glitch**, are *played*: they sit on an audio signal like any insert effect, but what they do is
decided by notes. This guide says what the host has to provide for that, what OTAkit build 89 does
today, and how to check the result.

> **Status, build 104 (2026-12-26): open.** What to build, with pictures and a checklist, is now in
> [otakit-plugin-effects.md](otakit-plugin-effects.md). Worse than described below: on the master these two
> plugins get an input of zeros and silence the whole song. This page remains the reference for what the two
> plugins declare, their keys, and the parameters that work without notes. The overview is
> [otakit-build104.md](otakit-build104.md).

Companion guides: [parameter and controller automation](otakit-automation.md) and
[key names in the piano roll](otakit-note-names.md). Both apply to these two plugins unchanged.

## Done means

1. A note track (or pattern) can be pointed at an insert effect, and its notes arrive in the
   effect's `process` call as events, sample-accurate, while audio flows through it.
2. The effect receives the real audio of the strip it is inserted on (not silence), and its output
   replaces that audio.
3. The transport passed to an insert effect has the same tempo and song position as the one
   instruments get.

## What the plugins declare

Both plugins (`com.dsds.repeater`, `com.dsds.glitch`) declare:

| CLAP item | Value |
| --- | --- |
| features | `audio-effect`, `glitch`, `delay`, `stereo` — **not** `instrument` |
| audio ports | 1 stereo main input, 1 stereo main output, declared as an in-place pair |
| note ports | 1 input port "Keys", dialects CLAP and MIDI, MIDI preferred |
| `clap.note-name` | a name for every key that does something |
| latency / tail | none declared; Glitch's delay and comb ring out after the key is released |

A plugin with `audio-effect`, an audio input **and** a note input port is a note-controlled effect.
That combination is the signal to offer "send notes to this effect".

## What OTAkit build 89 does today (measured)

Measured with the plugins' own trace, through OTAkit's headless test:

```sh
PLUGIN_KIT_TRACE=1 otakit-rust --test-greffon clap ~/.clap/Repeater.clap
```

- The file scan reports `instrument=false`; the loader then reports `instrument=true`.
- The test feeds a 2-channel input and a 2-channel output, 64-frame blocks, and sends notes
  (keys 60, 64, 67, 72, 55) as `CLAP_EVENT_NOTE_ON/OFF` with sample offsets. So the event path to a
  plugin with audio input works.
- The input is silent, so the render is silent (`crête 0.000`). An effect cannot be heard through
  this test.
- The transport has tempo, song position and the playing flag; its event header is blank (see the
  automation guide; the plugins tolerate it).
- `clap.note-name` is not offered.

Not measured (needs the real application): whether an insert effect on a mixer strip is ever sent
notes, and whether a plugin that the loader calls `instrument=true` can be placed as an insert.

## What to build

1. **Classify by features first.** `audio-effect` without `instrument` is an effect, whatever
   ports it has. A note input port does not make it an instrument.
2. **A note source for insert effects.** The smallest version: on an insert slot whose plugin has a
   note input port, a "Notes from:" chooser listing the project's note tracks (plus "none").
   The chosen track's notes are delivered to the effect in the same block and at the same frame
   offsets as they would be to an instrument. Live keyboard input follows the same route when that
   track is armed.
3. **Order within a block.** Parameter events before note events at the same frame, events sorted
   by frame (as in the automation guide).
4. **Note-offs on stop.** When the transport stops or the note source changes, send note-offs for
   every note still on (or `CLAP_EVENT_MIDI` CC 123). Both plugins also accept CC 120.
5. **The test harness.** For plugins that are not instruments, feed `--test-greffon` a signal
   (a drum loop or noise bursts) instead of silence, so effects render something that can be
   checked.

## If notes cannot reach an effect yet

Both plugins can be driven by parameters alone, so they are usable as soon as parameter automation
works:

| Plugin | Parameter | Effect |
| --- | --- | --- |
| Repeater | `Hold` (id 1) | on = repeat, as if a key were held |
| Repeater | `Rate` (id 2) | the repeat length while `Hold` is on (stepped, 21 values) |
| Repeater | `Reverse` (id 4), `Speed` (id 3), `Refresh` (id 5) | the same things the modifier keys do |
| Glitch | `Play Pad` (id 7) | 0 = none, 1–24 = hold that pad |
| Glitch | `Chaos` (id 4), `Seed` (id 6) | Glitch plays its pads by itself, no notes needed |

`Hold`, `Rate` and `Play Pad` are stepped: send the value on the frame where it should change, and
do not interpolate between values.

## Keys the plugins respond to (defaults)

| Plugin | Keys | What they do |
| --- | --- | --- |
| Repeater | C1–F1 (24–29) | Reverse, Half speed, Double speed, Fresh, Chop, Brake |
| Repeater | C2–B2 (36–47) | repeat lengths 1/1 … 1/64, one per key |
| Repeater | C3 (48) and up | tones: the repeat is one cycle of the key's pitch |
| Glitch | C2–B3 (36–59) | the 24 pads |

The zones can be moved in each plugin's Settings, and Glitch's pads can be renamed; the piano roll
should take the names from `clap.note-name` rather than from this table.

## Check

Run OTAkit with `PLUGIN_KIT_TRACE=1` in the environment and watch stderr.

1. Insert Repeater on a drum strip. The trace prints `inputs [2 ch], outputs [2 ch]` and the strip
   sounds unchanged.
2. Point a note track at it and play C2 for one bar: the trace shows `NOTE_ON key 36` at the right
   frame, the first beat-length of the bar repeats, and the sound returns to normal on note-off.
3. Stop the transport in the middle of a held note: a note-off (or CC 123) arrives and the
   repeating stops.
4. Insert Glitch, play D3 (50, "Crush"): the strip is bit-crushed while the key is down.
5. Set Glitch's Chaos to 60 % and play the same 4 bars twice from the same position: both passes
   sound identical (Chaos follows the song position).
6. Bounce the project offline: the result matches what was heard live.
