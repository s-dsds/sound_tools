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

## Glitch

A glitch effect played like an instrument, for IDM, drill'n'bass and electro style mangling. 24
pads each hold one trick; a pad acts while its key (or the pad itself, with the mouse) is held,
and pads stack. Let go and the input comes straight back: with nothing acting the output is the
input, bit for bit, with no latency.

![The Glitch editor](docs/glitch-editor.png)

- **Pads**: 24 keys from C2 (36), pads 1 to 12 then 13 to 24 (the first key can be moved in
  Settings). Each key is named after its pad, for hosts that show key names in the piano roll.
- **Tape tricks** re-read the last beats from a tape, in time with the host: rolls, rushes,
  bouncing balls, stairs, buzz, half time, reverse, tape stop, stretch, shuffle.
- **Rack tricks** process what comes out of the tape, in a fixed chain: Pitch, Crush, Ring, Comb,
  Filter, Drive, Gate, Pan, Delay.
- **Editing**: every pad can be renamed, given another trick (Tape, Pitch, Crush, Ring, Comb,
  Filter, Drive, Gate, Pan, Delay) and tuned, up to twelve settings per trick. Pads are saved with
  the project; Settings restores the factory pads.
- **Chaos** fires pads by itself on a beat grid (Chaos Rate), picked from the pads marked "Chaos
  may play this". What fires where comes from the Seed and the song position only, so the same
  seed glitches the same places on every playback, wherever playback starts. Change the Seed for
  another take.

Controls, all automatable:

- **Output**: Mix, Amount (how strongly the rack tricks are applied), Level.
- **Chaos**: Chaos (how often it fires; 0 is off), Chaos Rate, Seed.
- **Tape feel**, for Tape pads: Glide (how long the repeat length slides when one Tape pad takes
  over from another), Weight (inertia of tape-speed changes), Smooth (the crossfade at each repeat
  edge).
- **Play Pad** holds a pad without a key, for hosts that cannot send notes to an effect.
- In the header: Tempo Sync and Manual BPM.

The editor shows the last eight beats of input with the slice a Tape pad is reading and marks
where Chaos fired; the pads light up while they act, in the colour of their trick, with a teal
ring when Chaos fired them.

## Pads

An MPC-style drum instrument: 64 pads in four banks of sixteen, where each pad stacks up to eight
layers. A layer is either a **synthesized drum** or a **sample** (a whole file or a slice of one).
The factory kit has no samples at all: kick, snares, toms, hats, crash and ride are modelled from
the physics of real drums and tuned against recordings of real ones.

![The Pads editor](docs/pads-editor.png)

- **Pads**: keys from C2 (36) play pads A1 to D16, pad 1 at the bottom left as on an MPC. Click a
  pad to play it (harder toward its top). Drag a pad onto another to swap them; Ctrl-drag copies.
  Right-click a pad to rename, copy, paste, clear, colour it, or start it from a factory drum.
  Each pad has its level, pan, tune, decay, drive, tone and room send. Voices can be mono or poly.
  Choke groups ("Cut" / "Cut by") work like an open hat silenced by the closed one. A pad can be
  sent to one of 16 stereo outputs, and can link to another pad so both play together.
- **Layers**: up to eight per pad, played all together, in turn (round robin) or at random, each
  within its own velocity range. Every layer has level, pan, tune, fine tune, a start delay (for
  flams and lining layers up) and velocity to level and to tone. It also has a filter with an
  envelope, an attack/hold/decay envelope, drive, and for samples a pitch envelope, reverse and
  gate/release.
- **Drums without samples**: Kick, Snare, Tom, Hat, Cymbal, Clap and Perc models, with 32 factory
  sounds. Velocity changes the timbre, not only the level. Humanize makes no two hits the same.
- **Samples**: drop files from the file manager onto a pad (several files go one per pad) or onto
  the layer list (one layer each), or use the built-in browser, which previews what you highlight.
  Supported formats are WAV, FLAC, AIFF, MP3 and Ogg. The waveform view zooms, and its start and
  end handles snap to zero crossings.
- **Slicing**: cut a loop at its transients (with a sensitivity) or on an even grid, and put the
  slices on consecutive pads. "Exclusive" makes the slices cut each other, like a chopped break.
- **Main bus**: a drum room, glue compression, a soft clipper, humanize and volume, all
  automatable. Level, pan, tune and decay of the 16 pads of bank A are automatable too.
- **Kits**: everything is saved with the project; kits can also be saved and loaded as `.padskit`
  files. Edits can be undone (Ctrl+Z).

Samples are referenced by path, not copied into the project.

## Growl

A bass synth for drum'n'bass, classic dubstep and brostep: reeses, neuro basses, wobbles, talking
growls and screeches, with a sub that stays solid underneath. 80 factory presets.

![The Growl editor](docs/growl-editor.png)

- **Sources**: three wavetable oscillators (56 tables made from formulas, up to 9 unison copies, 13
  ways to warp the wave, FM / ring / AM from one to the next), a sub and a noise. Drop an audio file
  or a wavetable file on an oscillator to import it.
- **Wobble lane**: a pattern in which every step has its own wobble speed, length, shape and range.
  The twelve keys from C6 (84) play the wobble speed live over a held note.
- **Modulation**: three envelopes, four drawable LFOs, a step sequencer, chaos, eight macros and
  the usual note and wheel sources. Drag a coloured tab onto a knob to connect it, then drag the dot
  beside the knob to set the amount. 32 connections, effects included.
- **Filters**: two per voice, side by side or in a row, 16 kinds: ladders, acid, comb, phaser,
  vowel, scream...
- **Effects**: two distortions, filter, three-band squash, hyper, phaser / flanger / barber pole,
  frequency shifter, EQ, delay and reverb, in any order; then width, a pump on the beat and a clip.
  Low Split keeps everything under about 90 Hz mono and out of the effects.
- **Resample** turns the current sound into a wavetable in oscillator 1, effects reset, ready to be
  mangled again.
- **Presets**: your own are `.growl` files in `~/.local/share/dsds/growl/`. Edits can be undone.

How it is built: [docs/design/growl.md](docs/design/growl.md).

## Build and install

Needs a Rust toolchain. On Linux the editors need X11 and OpenGL at run time (XWayland is fine).

```sh
scripts/install.sh        # builds and installs Scratch.clap, Repeater.clap, Glitch.clap and Pads.clap in ~/.clap
cargo test --workspace    # the GUI tests open short-lived windows when a display is available
```

Useful while developing:

```sh
# The editors in a standalone window (no audio):
cargo run -p scratch --features dev --bin scratch-dev -- --sample some.flac
cargo run -p repeater --features dev --bin repeater-dev -- --active      # 1/16 key held over a drum loop
cargo run -p repeater --features dev --bin repeater-dev -- --settings    # the key zones
cargo run -p repeater --features dev --bin repeater-dev -- --snapshot out.png --active 24,41
cargo run -p glitch --features dev --bin glitch-dev -- --active 2,15 --chaos 0.6  # pads held, Chaos on
cargo run -p glitch --features dev --bin glitch-dev -- --select 20       # a pad open in the pad editor
cargo run -p glitch --features dev --bin glitch-dev -- --settings        # where the pad keys sit
cargo run -p pads --features dev --bin pads-dev -- --add-sample 1=loop.wav --layer 2  # a loop layered on the kick
cargo run -p pads --features dev --bin pads-dev -- --browser ~/Samples  # the browser (options: see src/bin/pads-dev.rs)
# Every factory move rendered on a file, to listen to the engine without a host:
cargo run --release -p scratch-engine --features decode --example render -- in.flac out.wav 20 95
# A scripted Repeater demo over a file:
cargo run --release -p repeater-engine --example repeater-render -- in.flac out.wav 120
# Every factory Glitch pad held for a bar, then 8 bars of Chaos, over a file:
cargo run --release -p glitch-engine --example glitch-render -- in.flac out.wav 120
# Every factory drum at three velocities, plus a played groove, without samples:
cargo run --release -p drum-synth --example drum-demo -- target/demo/drum-synth
# The Pads factory kit playing a beat; with --loop, a file sliced at its transients onto bank B:
cargo run --release -p pads-engine --example pads-render -- out.wav [bpm] [--loop FILE]
cargo run --release -p bass-engine --example growl-demo      # three mini tracks and a clip of every Growl preset
```

## Layout

| Path | What it is |
| --- | --- |
| `crates/dsp-kit` | DSP building blocks with no dependencies: band-limited variable-speed reading, a tape recorder, a min/max scope for drawing, smoothing, delay, filters. |
| `crates/scratch-engine` | The scratch sound: record physics, moves, cues, file decoding. No plugin or UI code. |
| `crates/repeater-engine` | The repeater sound: tape, slice reader, per-repeat progressions, key zones. No plugin or UI code. |
| `crates/glitch-engine` | The glitch sound: pads of tape tricks (on the repeater engine) and a rack of processors, the factory pads, the seeded Chaos player. No plugin or UI code. |
| `crates/sample-kit` | Decoded samples, waveform peaks, file decoding, and slicing (transients, grid, tempo guess). |
| `crates/drum-synth` | Drums without samples: modal kick, snare, toms, hats, cymbals, clap and percussion, the factory sounds, and tools to measure and fit them against recordings. |
| `crates/pads-engine` | The Pads sound: kit of 64 pads of synth and sample layers, voices, chokes, links, 16 buses, room, glue and clipper. No plugin or UI code. |
| `crates/wavetable` | Band-limited wavetables: factory tables, import from audio, the unison oscillator with warps and FM. |
| `crates/bass-fx` | Filters and effects for heavy bass. |
| `crates/bass-engine` | The Growl sound: parameters, patches, voices, modulation, effect rack, factory presets, resampling. No plugin or UI code. |
| `crates/plugin-kit` | CLAP plumbing shared by all plugins, on top of `clack`: parameters, host edits, host transport and song position, stereo in-place audio, editor window hosting, the tape view, the file browser. |
| `crates/ui-kit` | Immediate-mode UI toolkit: `baseview` window, `femtovg` drawing, widgets. |
| `plugins/scratch` | The Scratch plugin: parameters, saved state, audio processor, editor. |
| `plugins/repeater` | The Repeater plugin: parameters, saved state, audio processor, editor. |
| `plugins/glitch` | The Glitch plugin: parameters, saved pads, audio processor, editor. |
| `plugins/pads` | The Pads plugin: parameters, kit document with undo, background sample loading, kit files, audio processor, editor. |
| `plugins/growl` | The Growl plugin: parameters, sound with undo, preset library, background resampling and import, audio processor, editor. |

The audio thread never allocates, locks or frees: edits are compiled off-thread into a `Program`
and swapped in whole.
