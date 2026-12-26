# Plugins with several outputs

**Audience:** an agent working in the OTAkit RUST source tree.
**Goal:** each output of a plugin gets a strip in the mixer, so that the kick of a drum plugin can be
compressed and its snare sent to the reverb.
**Reference plugin:** Pads (`com.dsds.pads`), 16 pads by 4 banks, 16 stereo outputs.

Overview of all gaps: [otakit-build104.md](otakit-build104.md).

## Where build 104 stands (measured)

- The host asks for the port list and gives the plugin buffers for all of them (Pads' trace: 16 times
  `2 ch`).
- Only the first output is heard. Probe Synth sounds on its second output only: its strip stays dark
  in the mixer, and the headless test reports silence.
- So a pad set to *Out 2* in Pads **disappears from the song**, without a message.

## What the plugin declares

`clap.audio-ports`, no inputs, 16 outputs, each stereo (`CLAP_PORT_STEREO`):

| index | id | name | flags |
|---:|---:|---|---|
| 0 | 1 | `Main` | `CLAP_AUDIO_PORT_IS_MAIN` |
| 1 … 15 | 2 … 16 | `Out 2` … `Out 16` | none |

Every pad has an *Output* menu; all start on `Main`. An output nobody uses is filled with zeros, and
its `constant_mask` may be set.

## Step 1: nothing gets lost

Add all outputs to the plugin's one strip. A few lines, and it ends the worst case: a sound that
vanishes. Worth doing now, whatever happens to step 2.

## Step 2: a strip for each output

![Pads with four outputs in the mixer](otakit-build104/mock-multi-out.png)

- The strip of the plugin carries the main output, and an arrow to unfold the others beside it.
- **Show only what is used**: an output appears once it has carried sound (above about -80 dB), or
  once the user has touched its strip. "Tout afficher" shows all. Sixteen empty strips would be worse
  than none.
- A sub-strip has volume, pan, M/S, effects, sends and a place in a group, like any other. Its name
  is the port's; the user can rename it.
- Volume, mute and solo of the plugin's strip act on all its outputs. The sub-strips do not run
  *through* the effects of the plugin's strip.
- In the diagram: one box for the plugin, a line for each used output.
- "+ Courbe › Tranche" offers the sub-strips' volume, pan and so on.
- Export of separate tracks: one file for each used output (`03 - Pads - Out 2`), with the box "une
  seule piste par greffon" for those who do not want that.
- **Saving**: keep the settings by port **id**, not by index.

## Rules of the standard

- Ports are asked for while the plugin is not active. When it calls `audio_ports.rescan(flags)` with
  more than `NAMES`, deactivate it, ask again, activate it; by `NAMES` only the titles change.
- `channel_count` can be 1: a mono output goes to the middle.
- Buffers for all ports must be given in `process` even if a strip is muted. This is right today.

## How to verify

| # | Do | Expect |
|---|---|---|
| 1 | Pads with its factory kit, a note on C2 (*Kick*) and one on D2 (*Snare*) | as today |
| 2 | Set the output of the Snare pad to *Out 2* | step 1: still audible in the same strip. Step 2: a strip "Out 2" appears at the first hit |
| 3 | Pull down the volume of "Out 2" | only the snare gets quieter |
| 4 | Mute the strip "Pads" | everything is silent |
| 5 | Probe Synth, any note | its strip "Kick" moves |
| 6 | Save, close, reopen | the strips and their settings are back |
| 7 | Export separate tracks | one file for each used output |
