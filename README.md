# sound_tools

Audio plugins, CLAP first, written in Rust on a small framework of our own, and Hum, a modular tracker to play them in.

## Hum

A modular tracker for Linux: a song is a graph of machines. Every instrument and every effect is a CLAP plugin, wired
with cables for sound, notes and control. Patterns are typed on the computer keyboard as on the trackers of the DOS
days, one pattern can play any number of machines, and the arrangement holds patterns, recordings and drawn envelopes
side by side. A script can build a whole song, and an AI assistant can work on the open one, both through the same
tools.

```sh
scripts/install.sh           # the program to ~/.local/bin, the plugins to ~/.clap
hum                          # the window, with the song that was open last
hum path/to/song             # with this one: a folder with a song in it, or a .hum file
hum render path/to/song -o song.wav
hum --help                   # the other commands: run, call, tools, plugins, shot, mcp
```

F1 shows the keys of the screen one is on. [docs/hum.md](docs/hum.md) is the manual, [songs/](songs/README.md) holds
fourteen demo songs as scripts that build them, [docs/hum-assistants.md](docs/hum-assistants.md) says how to let an
assistant work on a song, and [docs/design/hum.md](docs/design/hum.md) how Hum is built. The rest of this page is about
the plugins, which work in any host. Seven of them were made along with Hum and are named only in the table at the end:
Layers, Grit, Raver, Bubble, Horns, Keys and Strip.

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
The ready-made kits have no samples at all: kick, snares, toms, hats, crash and ride are modelled from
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
- **Drums without samples**, of two kinds. *Played* ones are models of the drum and of what hits it:
  kick, snare, tom, hi-hat, cymbal, stick and hand drum. *Synth* ones are a drum machine: Kick, Snare,
  Tom, Hat, Cymbal, Clap and Perc. Each model has factory sounds to start from. Velocity changes the
  timbre, not only the level. Humanize makes no two hits the same.
- **Samples**: drop files from the file manager onto a pad (several files go one per pad) or onto
  the layer list (one layer each), or use the built-in browser, which previews what you highlight.
  Supported formats are WAV, FLAC, AIFF, MP3 and Ogg. The waveform view zooms, and its start and
  end handles snap to zero crossings.
- **Slicing**: cut a loop at its transients (with a sensitivity) or on an even grid, and put the
  slices on consecutive pads. "Exclusive" makes the slices cut each other, like a chopped break.
- **Main bus**: a drum room (of wood for played drums, or a smooth one), glue compression, Grit (the
  kit printed hot to tape), a soft clipper, humanize and volume, all automatable. Level, pan, tune and decay of the 16 pads of bank A are automatable too.
- **Kits**: "New kit" in the kit menu has six ready-made ones, each with its room and bus: Dry
  Seventies, One Drop, Break Room, Walking Brushes, Two-Tone and Synthetic, the drum machine that
  projects from before the others keep. Everything is saved with the project; kits can also be saved
  and loaded as `.padskit` files. Edits can be undone (Ctrl+Z).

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

## Upright, Offbeat, Wacka and Roots

Four instruments that are players as much as sounds, without a single sample: the strings, the body,
the pickups, the pedals, the amps and the tape are all calculated. Each has its own colours and
sounds; they share how they are played, and a window with three pages. They are dry: echoes, springs and
rooms are in an effect of their own, [Dubwise](#dubwise).

**Every sound is there in two or three takes**, recorded another way: the switch beside its name changes between
them, and what you have turned yourself stays.

| | loaded first | |
| --- | --- | --- |
| Upright | **Deep**: a close microphone in front of a big box, weight and air | **Pickup**: long, even notes and a singing middle. **Open Mic**: a microphone further off, wood and fingers |
| Offbeat, Wacka | **Bright**: the pick, the wood and the wire | **Worn**: old strings, soft speakers, a slow and full tape |
| Roots | **Round**: a thumb on old flat strings, straight into the desk and onto tape | **Wood**: fingers and a driven valve amp, every note with an edge |

![The Play page of Wacka](docs/wacka-editor.png)

**Play** is the instrument itself:

- **Hold a note or a chord, choose how it is struck.** The octave of coloured keys at the left end
  of the keyboard holds the twelve styles of the instrument: hold one for a moment, or turn on Latch
  to stay in it. Very soft notes are ghosts and very hard ones dig in by themselves (Touch).
  Overlapping notes hammer or slide.
- **The right hand** has the keys from C6 (84) up: they strike what the left hand holds. On the
  guitars down, up, scratched or only some of the strings; on the basses the root, fifth, octave or
  a ghost of it. Set to Patterns they switch between grooves.
- **The strings swing as they sound**, and can be played with the mouse: click one, slide along it, strum
  across them. Drag the plectrum to strike elsewhere, up or down to go from thumb to nail to pick;
  pull the palm in from the bridge to mute; drag the frame along the neck; click the pickups.
- **Four pictures instead of rows of knobs**: how a note goes, the strings from years old to fresh, your
  own touch, and the strum or the low end. The rest is under More.

![The Rig page of Roots](docs/roots-rig.png)

**Rig** is what stands behind it: up to 12 boxes and 24 cables, wired however you like.

- 31 devices: pedals, amps, speakers, desk and tape. Drag one from the shelf onto a cable to put it in
  between, drag from port to port for a new cable, pull a cable's arrow for its level. A cable that leads
  back makes a feedback loop.
- 25 whole rigs to start from, in the manner of Jamaica, the UK and the seventies, or clean. Save your own; all
  four instruments can open them.
- Every box shows what it is doing. Choose one to see it in large and drag the picture: the curve of the amp,
  the needle of the compressor.
- The mod wheel and key pressure can take hold of any slider or cable: drag their handles onto it.
- Sounds saved with an echo or a spring tank in them keep it, and keep working.

![The Groove page of Roots](docs/roots-groove.png)

**Groove** is what the player plays while you hold a key or a chord, locked to the song. Eight patterns
per sound, up to 32 steps:

- Click to put a note, drag it longer, pull its upper edge for force, right-click for the rest. On the
  basses the rows are the notes of the chord, on the guitars which strings are struck.
- The wah's foot is a line drawn over the pattern.
- Pocket sets the swing and how late it sits; ghost notes, own ideas and loose hands keep it from
  sounding like a machine.
- The patterns of all other sounds are there to try, or to drag onto one of the letters A to H.

The round button at the bottom holds a chord for you while you edit. **Presets** of your own are files in
`~/.local/share/dsds/<name>/`. Edits can be undone.

How they are built: [docs/design/strings.md](docs/design/strings.md),
[docs/design/strings-2.md](docs/design/strings-2.md) and [docs/design/round-3.md](docs/design/round-3.md).

### Upright

A jazz double bass: warm and woody for walking lines, close and dirty for funk, trip hop and
drum'n'bass.

![The Upright editor](docs/upright-editor.png)

- **Styles** (keys C0 to B0): finger, thumb, dig, slap, ghost, mute, harmonic, slide, fall, rake, bow
  and a knock on the wood.
- **Strings and body**: steel, gut or nylon; how close they are to the fingerboard, from clean to
  growling; the size of the box, how long the wood rings, the air out of the f-holes; a microphone at
  any distance. The microphone and the pickup go into the rig separately.
- **Walking**: patterns are written in notes of the chord, with "walk" steps that find their own way
  to the next one. Hold one key and choose the chord, or hold a chord. Double stops are possible too.

### Offbeat

The guitar on the two and the four: reggae and ska skanks, rocksteady picking, bubbling bass-string
lines, dub chords that vanish into the echo.

![The Offbeat editor](docs/offbeat-editor.png)

- **Styles** (C1 to B1): chop, strum, scratch, double, line, pluck, slide, rake, choke, harmonic,
  tremolo and splash, which kicks the spring tank.
- **Chords**: your own puts the notes you hold on the neck as a guitarist would; one finger plays a
  whole chord from one key; in key plays the chord that belongs there; or single notes. The frame on the
  neck and the strings you choose make the voicing.

### Wacka

The wah guitar of the seventies: chicka-wacka scratches, tight ninth-chord stabs, chicken picking.

- **Styles** (C1 to B1): stab, strum, scratch, chuck, hammer, slide, line, bend, shake, rake,
  harmonic and quack, one slow wow over the whole note. Chords work as in Offbeat.
- **The foot**: four wahs, and five things that can move them. You (with the wheel), your touch, the
  beat, the strokes of the hand (down closes, up opens), or the line drawn into the groove.

### Roots

The bass guitar of deep roots and dub: old flatwounds, a palm on the bridge, all weight and no hurry.

![The Roots editor](docs/roots-editor.png)

- **Styles** (C0 to B0): finger, thumb, mute, pick, ghost, stop, slide, fall, hammer, harmonic,
  octave and drop, which dives into the floor.
- **Low end**: Weight fills in the octave below for big systems, while the lows stay in the middle.
- **Version**: eight sounds with basslines for the other side of the record: long round notes, a hole where the one
  should be, a second bar that answers the first.

## Dubwise

The desk of a dub engineer as an effect: tape echoes, spring tanks, plates, rooms and filters for a guitar, a bass, a drum
or a whole mix. An audio effect; no notes needed.

![The Desk page of Dubwise](docs/dubwise-desk.png)

**Desk** is for playing. What is wired on the Rig page stands here as large live pictures to drag:

- Across the **echo** is its time, on the note values of the song; up is how often it comes back. The corner of the
  **filter**, the length of the **plate**, the size of the **room** are dragged where they are drawn. The beams of light
  between them are how much goes in: pull them up.
- Click a **spring** to kick it, further down for harder.
- Four pads, held with the mouse or locked with the right button or their lock:
  - **Throw** sends all of it into the echo.
  - **Drop** takes the dry sound away; only what echoes and rings is left.
  - **Hold** lets the echoes go round without fading, and nothing new gets in.
  - **Kick** is a boot against the spring tanks.
- Two **hands** at the right move one slider or cable each. They and the pads are parameters, so a host can record and
  draw them.

**Rig** is the page of the instruments, with all 37 devices.

32 sounds in five groups: Echo, Springs, Rooms & Plates, Whole Desks and Sweeps. The desks that used to be inside the
instruments are among them, under the names they had. In OTAkit up to build 104 plugin effects only go on the master; what is
missing for the rest is in [docs/otakit-plugin-effects.md](docs/otakit-plugin-effects.md).

## Build and install

Needs a Rust toolchain. On Linux the editors need X11 and OpenGL at run time (XWayland is fine).

```sh
# Builds everything and installs the plugins (.clap) in ~/.clap and the program hum in ~/.local/bin:
scripts/install.sh            # or only one half: scripts/install.sh plugins, scripts/install.sh hum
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
cargo run -p string-shell --features dev --bin string-dev -- --kind wacka --live      # upright, offbeat, wacka or roots
cargo run -p string-shell --features dev --bin string-dev -- --kind roots --play "33@0=2 40@2*95" --at 0.5  # half a second into two notes
cargo run -p string-shell --features dev --bin string-dev -- --kind dubwise --in mix --desk "throw 1..2, drop 4..6" --live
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
# The ready-made kits, their sixteen sounds and four bars each, and the drums of the string demo alone:
cargo run --release -p string-engine --example string-demo -- drums target/demo/drums
# Six tracks with dry instruments and Dubwise outside of them, and comparisons in short clips (WAV, and MP3 with ffmpeg):
cargo run --release -p string-engine --example string-demo -- tracks --out target/demo/tracks clips target/demo/clips --before ROUND_ONE --mp3
cargo run --release -p bass-engine --example growl-demo      # three mini tracks and a clip of every Growl preset
cargo run --release -p string-engine --example instrument-render -- target/demo/strings groove  # the four string instruments
# A file, or a track of a built-in song, through a sound of Dubwise while somebody works the desk:
cargo run --release -p string-engine --example effect-render -- "Dub Station" skank out.wav --do "throw 4..5, drop 8..12"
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
| `crates/pads-engine` | The Pads sound: kit of 64 pads of synth and sample layers, voices, chokes, links, 16 buses, two rooms, glue, grit and clipper, and the ready-made kits. No plugin or UI code. |
| `crates/wavetable` | Band-limited wavetables: factory tables, import from audio, the unison oscillator with warps and FM. |
| `crates/bass-fx` | Filters and effects for heavy bass. |
| `crates/bass-engine` | The Growl sound: parameters, patches, voices, modulation, effect rack, factory presets, resampling. No plugin or UI code. |
| `crates/string-model` | Plucked, bowed, slapped and muted strings, magnetic pickups and the body of the double bass. |
| `crates/amp-kit` | Guitar and bass gear: 37 devices from wahs, fuzz, amps and cabinets to springs, tape echo and the filters of a dub desk. |
| `crates/string-engine` | The sound of Upright, Offbeat, Wacka and Roots: the player (fingerings, chords, styles, grooves), voices, the rig of boxes and cables, factory presets in their takes. The rig alone is Dubwise. No plugin or UI code. |
| `crates/string-shell` | The plugin around it: parameters, sound with undo, preset library, audio processor, and the editor with the five looks. |
| `crates/layers-engine`, `grit-engine`, `raver-engine`, `bubble-engine`, `horns-engine`, `keys-engine`, `strip-engine` | The sound of the seven plugins that were made along with Hum. No plugin or UI code. |
| `crates/sample-ops` | What a sample editor does to a sample: level, cutting, pitch, stretching, repairs, slices. |
| `crates/audio-io` | Sound card output and MIDI input. |
| `crates/plugin-kit` | CLAP plumbing shared by all plugins, on top of `clack`: parameters, host edits, host transport and song position, stereo in-place audio, editor window hosting, the tape view, the file browser. |
| `crates/plugin-host` | The other side of CLAP, for a DAW: finding and scanning plugins, loading them, parameters, state, notes, song position, editors, and a processor for the audio thread. Knows nothing of tracks or clips. |
| `crates/hum` | Hum's program: the command line, and what joins the other `hum-*` crates. The table of those is in [docs/design/hum.md](docs/design/hum.md). |
| `crates/ui-kit` | Immediate-mode UI toolkit: `baseview` window, `femtovg` drawing, widgets. |
| `plugins/scratch` | The Scratch plugin: parameters, saved state, audio processor, editor. |
| `plugins/repeater` | The Repeater plugin: parameters, saved state, audio processor, editor. |
| `plugins/glitch` | The Glitch plugin: parameters, saved pads, audio processor, editor. |
| `plugins/pads` | The Pads plugin: parameters, kit document with undo, background sample loading, kit files, audio processor, editor. |
| `plugins/growl` | The Growl plugin: parameters, sound with undo, preset library, background resampling and import, audio processor, editor. |
| `plugins/layers`, `grit`, `raver`, `bubble`, `horns`, `keys`, `strip` | A sampler, the sound of old samplers as an effect, a rave synthesizer, an organ, a horn section, electric keyboards, and the channel of a mixing desk. |
| `plugins/upright`, `offbeat`, `wacka`, `roots`, `dubwise` | The four string instruments and the effect: a name, an id and a look each; the rest is in `crates/string-shell`. |

The audio thread never allocates, locks or frees: edits are compiled off-thread into a `Program`
and swapped in whole.
