# sound_tools

Audio plugins, CLAP first, written in Rust on a small framework of our own.

## Scratch

A vinyl scratch sampler. Load a track or a short sample, drop cue points on it, and play scratch
moves from the keyboard.

![The Scratch editor](docs/scratch-editor.png)

- **Cues**: up to 24 markers, exact to the sample. Keys from C2 (36) jump the needle to a cue.
- **Moves**: keys from C4 (60) fire a move. A move has two lanes over the same timeline: where the
  record is, and how open the fader is. Ten are built in (baby, forward, chirp, transform, flares,
  tear, scribble, stab, crab); all are editable.
- **Live controls**, all automatable: Motor, Speed, Depth, Cut, Weight, Pitch, Position, Hand,
  Volume, Cue, Tempo Sync, Manual BPM.
- **Hand**: the pitch wheel and the mod wheel (CC 1) push the record on top of whatever is running.
- Moves are written in beats and follow the host tempo.

## Repeater

A beat repeater effect played from the keyboard. It keeps recording what goes through it; hold a
key and it repeats the slice that just played, at the length the key stands for, in time with the
host. Let go and the input comes straight back. With no key held the output is the input, bit for
bit, with no latency.

![The Repeater editor](docs/repeater-editor.png)

Key zones (all three can be moved in the editor's Settings; where they overlap, modifiers win,
then rates, then tones):

- **Modifiers**, six keys from C1 (24): Reverse, Half speed, Double speed, Fresh (grab new audio
  every repeat), Chop (halve the gate), Brake (the tape slows to a stop). Hold one on its own and
  it repeats at the Rate setting.
- **Rates**, twelve keys from C2 (36): 1/1, 1/2, 1/2T, 1/4, 1/4T, 1/8, 1/8T, 1/16, 1/16T, 1/32,
  1/32T, 1/64. Each pad's length can be changed (right-click it). Overlap two keys to glide from
  one length to the next.
- **Tones**, every key from C3 (48) up: repeats so short they buzz at the key's pitch.

Controls, all automatable:

- **Repeat**: Hold (repeat without a key, at Rate), Rate, Refresh (grab a new slice every N
  repeats), Shuffle (each refresh grabs from up to N repeats back, picked at random), Snap (key
  presses land on a beat grid), Glide.
- **Tape**: Speed, Reverse, Weight (inertia of speed changes, up to a heavy platter), Scan (each
  repeat starts a little further on, or back: 50 % stretches time at the original pitch).
- **Shape**, per repeat: Gate, Smooth, Decay, Climb (pitch steps), Ramp (each repeat shorter or
  longer).
- **Out**: Mix, Level. In the header: Tempo Sync and Manual BPM.

The editor shows the last eight beats of input with the slice being repeated, the playhead and the
repeat boundaries; the pads light up as keys are held and can be played with the mouse.

## Build and install

Needs a Rust toolchain. On Linux the editors need X11 and OpenGL at run time (XWayland is fine).

```sh
scripts/install.sh        # builds and installs ~/.clap/Scratch.clap and ~/.clap/Repeater.clap
cargo test --workspace    # the GUI tests open short-lived windows when a display is available
```

Useful while developing:

```sh
# The editors in a standalone window (no audio):
cargo run -p scratch --features dev --bin scratch-dev -- --sample some.flac
cargo run -p repeater --features dev --bin repeater-dev -- --active      # 1/16 key held over a drum loop
cargo run -p repeater --features dev --bin repeater-dev -- --settings    # the key zones
cargo run -p repeater --features dev --bin repeater-dev -- --snapshot out.png --active 24,41
# Every factory move rendered on a file, to listen to the engine without a host:
cargo run --release -p scratch-engine --features decode --example render -- in.flac out.wav 20 95
# A scripted Repeater demo over a file:
cargo run --release -p repeater-engine --example repeater-render -- in.flac out.wav 120
```

## Layout

| Path | What it is |
| --- | --- |
| `crates/dsp-kit` | DSP building blocks with no dependencies: band-limited variable-speed reading, a tape recorder, a min/max scope for drawing, smoothing, delay, filters. |
| `crates/scratch-engine` | The scratch sound: record physics, moves, cues, file decoding. No plugin or UI code. |
| `crates/repeater-engine` | The repeater sound: tape, slice reader, per-repeat progressions, key zones. No plugin or UI code. |
| `crates/plugin-kit` | CLAP plumbing shared by all plugins, on top of `clack`: parameters, host edits, stereo in-place audio, editor window hosting. |
| `crates/ui-kit` | Immediate-mode UI toolkit: `baseview` window, `femtovg` drawing, widgets. |
| `plugins/scratch` | The Scratch plugin: parameters, saved state, audio processor, editor. |
| `plugins/repeater` | The Repeater plugin: parameters, saved state, audio processor, editor. |

The audio thread never allocates, locks or frees: edits are compiled off-thread into a `Program`
and swapped in whole.
