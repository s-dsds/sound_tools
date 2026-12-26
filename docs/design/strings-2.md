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

### As built: the rig

`string-engine/src/`: `rig/graph.rs` (data, order, loops; pure), `rig/shelf.rs` (the devices of `amp-kit` and three of
our own as one `Unit`), `rig/place.rs` (one box: switch, exchange), `rig/run.rs` (cables, changes, hands, view),
`rig/change.rs`, `rig/board.rs` (a rig with its knobs), `rig/words.rs` (the short words of the presets), `rig/names.rs`
(what a parameter is called), `rig/tidy.rs` (where the boxes stand), `rig/file.rs` (JSON), `rigs.rs` (the shop),
`master.rs` (trims, weight, volume, width, clip).

- **Three devices are only here**: Direct Box (past the amp, turned and delayed like the speakers so that the lows of
  both add up), Mixer (where cables meet; what a throw or a wheel opens has to be one cable) and Long Phaser (the
  twelve stages the first presets were made with; the pedal of `amp-kit` has four).
- **Order**: from the inputs along the cables as they are listed; what comes back to a box that is still being
  entered is *late*. A late cable brings the last step through `2 * soft(x / 2)`; a box gives at most +30 dB.
- **A box that is off** is bridged. One that keeps what it hears (echoes, spaces, tape, swirl, direct) is faded where
  the sound goes in, all others where it comes out; so an echo that is turned off rings out, with its repeats held at 60 %.
  If nothing dry comes out of it (Mix at 100 %) *and* the sound gets to the output around it, nothing goes past it
  either, or the dry sound would be there twice.
- **A change** has all cables of the old and the new rig at once, for 10 ms. Should that have a loop that neither has,
  the old cables fade out first, then the new ones come: 20 ms. Until then `set_rig` says no and takes nothing. On every
  way through new boxes only one cable fades: two fades in a row would be a dip.
- **Throw** opens the cables that lead into echoes to at least 1, but none that close a loop. **The foot** moves all
  wahs; each keeps its distance from the first one that is on.
- **Words**: a preset says "echo_send" as before. As long as nothing else has touched it, its rig is built from the
  words: squeeze, wah and fuzz, phaser, amp, speakers with the direct box beside them, tremolo, tape echo and springs
  beside the sound, big knob, room, tape machine. In any other rig a word finds the first box of its family.
  `wah_motion`, `wah_rate` and `echo_throw` are parameters now: `foot_motion`, `foot_rate`, `throw`.
- **The second input** (`mic` in a recipe) is what the microphones of the Upright hear, in stereo and without the
  pickup, whatever `body_blend` says; that knob is only for the cable. The other instruments have no microphone and are
  heard through their cable there too, so no rig is silent with them. On the Upright the way past the amp
  (`amp_direct`) begins at the microphone: it goes straight into the little room, a quiet studio amp with a 15 inch
  speaker gives it weight from below, and the squeeze may come where both have met (`comp_last`). The direct box turns
  the microphone like the speaker: between 40 and 150 Hz both together are 4 to 6 dB more than the louder one alone, 2
  dB in Late Set, where the microphone is low (`tests/microphone.rs`). Wooden Floor is the microphone alone, Round
  Fifteen and Late Set have both.
- **A kick**: `Engine::kick(place, strength)` is a boot against one box that takes kicks (the springs). It wakes the
  engine and is harmless for any other place, number or box.
- **Old by default**: Offbeat, Wacka and Roots start with a tape machine at the end and speakers that have been played
  for years (`tape_*`, `amp_age`): that is 2 to 3 dB less over 4 kHz on the guitars. The Upright starts with neither.
  Tests that measure the note turn both off (`dry`).
- **Deep, but with wood in it**: Roots as it starts has a firm finger nearly half way to the bridge, a split pickup, flat
  strings that are not quite dead and a valve amp that is driven: what one follows on a small radio (250 to 1000 Hz) comes
  from the string and the valves, not from an equalizer. A harder finger gives as much of it as more drive does, and
  leaves the touch alive. The first try, darker by the hand, the tone knob and old strings,
  was nearly a sine. Four presets are sub basses on purpose; `tests/presets.rs` asks all others for that middle.
- **The peaks of a double bass** are what makes it real. Presets of the Upright may be at -19.5 LUFS, clip 30 % at most
  unless they are dirty by design, and where a slap or a pull is too much for that, a tape machine takes the edge of it.
- **Dry basses**: rooms on plucked basses are at 45 % of what they were, on bowed ones at 60 %, springs lower; the long
  echoes of the dub basses go through the Big Knob at 250 Hz or higher, what the wheel throws into an echo does not.
  The Room lets little in under 200 Hz (`LOW_CUT` in `amp-kit`, two poles).
- **Files**: knobs in their own units, lists by their words, devices by key. Unknown devices, broken cables and
  numbers out of range are left out or put right. A whole rig by itself has the format `dsds.rig`.
- **Speed**: fifteen presets of all four cost 2.8 to 5.6 % of a core at 4 GHz with strings and all, 0.5 % more than with the
  old chain (the tape machine is 0.3 of that). A rig from the shop is 0.7 to 2.8 % by itself, Four Track Dub and Mud and
  Gravel 3.1.
- **Levels**: a rig from the shop is as loud as the instrument's own within about 1 dB on average, but up to 3 dB
  off on one instrument or another, as they drive amps differently.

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
