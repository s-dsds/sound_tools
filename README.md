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

### Build and install

Needs a Rust toolchain. On Linux the editor needs X11 and OpenGL at run time (XWayland is fine).

```sh
scripts/install.sh        # builds and installs ~/.clap/Scratch.clap
cargo test --workspace    # the GUI tests open short-lived windows when a display is available
```

Useful while developing:

```sh
# The editor in a standalone window (no audio):
cargo run -p scratch --features dev --bin scratch-dev -- --sample some.flac
# Every factory move rendered on a file, to listen to the engine without a host:
cargo run --release -p scratch-engine --features decode --example render -- in.flac out.wav 20 95
```

## Layout

| Path | What it is |
| --- | --- |
| `crates/scratch-engine` | The scratch sound: record physics, moves, cues, band-limited reading, file decoding. No plugin or UI code. |
| `crates/plugin-kit` | CLAP plumbing shared by all plugins, on top of `clack`: parameters, host edits, editor window hosting. |
| `crates/ui-kit` | Immediate-mode UI toolkit: `baseview` window, `femtovg` drawing, widgets. |
| `plugins/scratch` | The plugin: parameters, saved state, audio processor, editor. |

The audio thread never allocates, locks or frees: edits are compiled off-thread into a `Program`
and swapped in whole.
