# Strings, second round: after the first listening

What the user said about the first version is the brief: the playing is loved, the tone is too metallic and its
attack too much like a synth, basses swim in reverb, Roots should be deeper and more vintage, Upright more natural.
In the window the drawn hands go, rows of knobs are not enough, and the effects become a modular graph that can do
Jamaican, UK and seventies sounds. Nothing of the four has been released: parameters may still be renamed or removed.

## Sound

Measured causes and who mends them:

- **Attack**: the top end of a stroke fades *in* over 10-25 ms and then hangs. Losses that rise with frequency, by
  string type and age; a contact that is heard (`string-model`).
- **Metallic ring**: the room was eight echoes 1.5-5 ms apart; dense spaces replace it (`amp-kit`). Scratches carried
  one line 17-26 dB over the rest: uneven, moving, lossy fingers (`string-model`).
- **Gate-like chops**: fingers lift, highs go first (`string-model`, release by frequency).
- **Dry by default**: no space on a bass unless the sound is about it, and never below 200 Hz.
- **Old by default**: strings that have been on for years, a tape machine at the end, soft speakers.

## The rig (`string-engine/src/rig/`), instead of `rack/`

A patch holds a small graph: boxes (devices of `amp-kit`) and cables.

```rust
pub const BOXES: usize = 12;
pub const KNOBS: usize = 8;
pub const CABLES: usize = 24;

pub struct Rig { pub name: Name, pub boxes: [Option<DeviceBox>; BOXES], pub cables: [Option<Cable>; CABLES] }
pub struct DeviceBox { pub device: u8 /* row of amp_kit's table; saved by key */, pub x: f32, pub y: f32 }
pub struct Cable { pub from: End, pub to: End, pub gain: f32 /* 0..=2 */ }
pub enum End { Input(u8), Box(u8), Output }
```

- **Inputs**: 0 is the instrument's cable; Upright has 1 too, its microphone.
- **What is a parameter**: the knobs and the switch of every box place (`box3_on`, `box3_k5`, all 0..=1, mapped by
  the device's own table) and the global Throw. The host sees "Three Heads: Repeats"; names follow the graph
  (rescan of infos, allowed while running), places not in use are hidden. Which device sits where, cables, their
  levels and positions are part of the patch, like patterns: undo, state, presets, copies.
- **Any graph is legal.** Boxes are worked out in order from the inputs, 32 frames at a time. A cable that closes a
  loop delivers what its box gave 32 frames before, through a soft ceiling, so that feedback howls and never blows
  up. What nobody hears is not worked out; a silent box with a silent input costs nothing.
- **Changing it while it plays.** Devices own big buffers, so they are made on another thread and handed over one by
  one: `Engine::set_rig(&mut RigChange)` swaps in the new ones, leaves all others with their tails, and gives the
  old ones back to be freed elsewhere. Old and new cables cross over in 10 ms. The audio thread never allocates.
- **Hands on**: Wheel and Pressure move something of the playing (Vibrato, Mute, Tone, Dig), or one knob of a box,
  or the level of a cable, each with a range. `Throw` opens all cables that lead into an echo. The player's foot (its
  motion Pedal, Touch, Beat, Strokes, Groove) goes to every wah in the graph. Devices know tempo and song position.
- **Whole rigs** (`rigs.rs`): about 20 to load by themselves, in groups Jamaica, UK, Seventies, Clean. A sound names
  its rig and turns a few knobs. Names of our own; no brands, studios or people.
- `comp_*`, `wah_*`, `fuzz_*`, `phaser_*`, `amp_*`, `trem_*`, `echo_*`, `spring_*`, `dub_*` and `room_*` leave the
  table. Presets keep their short words: `("amp_drive", 0.4)` finds the box of that family in the preset's rig.
- Budget: a usual rig (6 to 8 boxes) at most 3 % of a core; a full one at most 6 %.

## The window

`strings-window-mockup.html` beside this file is the reference for look and handling (open it in a browser).
No people, no hands, no wood grain: a dark stage, light on strings, one accent colour for each instrument.

- **Always there**: the top bar (presets, undo, Play / Rig / Groove, chord, meter, volume), and at the bottom Listen,
  the eight slots, the running pattern in small, what one key plays, the wheel, the keyboard with its zones.
- **Play**: the instrument is the control. The strings glow with their real swing; dots where the fingers are. The
  plectrum on the strings is dragged along (Place) and up and down (thumb to pick), its shape says which; the palm is
  a curtain pulled in from the bridge; the hand on the neck is a frame dragged along the frets; pickups are clicked
  and dragged. Clicking a string plays it. Below, pictures to shape instead of knobs:
  - *How a note goes*: the loudness of a note over time, lows and highs apart, drawn from the engine's own numbers;
    drag chop and release.
  - *Strings*: a field from years old to fresh and short to long; the material; the string over the frets seen from
    the side, pulled down for growl.
  - *Your touch*: velocity against loudness with the borders of ghost and accent; the last hits as dots.
  - *Strum* (guitars): the line from the first string to the last. *Low end* (basses): the bottom octaves as a curve.
  - What remains (tuning, human, noises, vibrato, legato) are sliders with words, one click away under "More".
- **Rig**: shelf with whole rigs and devices (search), canvas, and the chosen box in large. Cables show their level
  as moving light; the arrow on a cable is its gain; feedback is red. Drop a box on a cable to put it in between,
  drag from a port to connect, double-click for a new box, Delete, copy and paste, one undo step each. Every box
  shows live what it does (curve, tapes, springs, gain reduction). In large, its picture is what one drags; the rest
  are sliders. Kick the spring by clicking it.
- **Groove**: the pattern as rows (degrees on the basses; high, all, low and dead strokes on the guitars) with length
  and force; the foot's line to draw over it; swing and feel as one field; patterns of other sounds as cards.
- Cost as before: at most about 8 % of a core for a window with sound; the boxes' pictures are redrawn only when
  something in them moves.
