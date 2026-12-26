# Third round: two ways of recording each sound, effects outside, drums that are hit

What the user said after the second listening is the brief:

- The guitars are "a bit dull", the old ones are preferred. **Keep both, rework a bit.**
- The Upright is "not very deep, but still nice". **Keep both, rework a bit.**
- Roots should be **rounder**. What is there is very usable and stays; there is to be something closer to the bass
  lines of the Jamaican dub mixes of the middle seventies.
- The drums of the previews are "quite weak and electronic", except in the funk loop. They should sound **natural**. They
  come from `drum-synth`, the synth of Pads, so that is what is reworked.
- Echo and reverb "should be effects **outside** of the synths themselves".

The rule from now on: a sound that somebody has heard is never replaced. A reworked one stands beside it.

## What was measured

Average spectra at equal loudness, first round against second:

| | what changed in the second round |
|---|---|
| Wacka, Offbeat | 2.8 to 5.6 kHz fell by 3 to 6 dB, 4 to 8 kHz by 6 to 12 dB; 60 to 500 Hz rose by 3 to 9 dB |
| Upright, Walking Home | 60 to 250 Hz **fell** by 3 to 6 dB, 700 Hz to 2.8 kHz rose by 4 to 9 dB, over 5 kHz fell by 7 to 15 dB |
| Roots | lows about the same (0 to +2 dB), over 4 kHz fell by 5 to 14 dB |

So the metal was cured twice: by its causes (the room of eight echoes, one ringing line in a scratch, a top end that
fades in, gates instead of fingers), and once more by old strings, a tape machine and old speakers. The second cure is what
is dull. With the room gone from the instrument, it is not needed.

## Takes (`string-engine/src/takes.rs`)

Every factory sound of the four instruments exists in two or three *takes*: the same playing and the same patterns,
recorded another way.

| Instrument | First, and what is loaded | Beside it |
|---|---|---|
| Offbeat, Wacka | **Bright**: the balance of the first round (within 1.5 dB from 500 Hz to 6 kHz) with the attack and the fingers of the second | **Worn**: the second round, reworked: about half of the treble it lost is back |
| Upright | **Deep**: close microphone and big box; under 180 Hz at least 1 dB more than the first round had, the middle between both rounds | **Pickup**: the first round. **Open mic**: the second |
| Roots | **Round**: see below | **Wood**: the second round, as it is |

```rust
pub struct Take { pub key: &'static str, pub name: &'static str, pub about: &'static str }
impl Kind { pub const fn takes(self) -> &'static [Take]; }              // the first is what is loaded
pub fn factory_take(kind: Kind, index: usize, take: usize) -> &'static Patch;   // same index, same name
impl Patch {
    pub take: u8;            // saved by key
    pub origin: Name;        // the factory sound it came from; survives edits and saving under another name
    pub fn in_take(&self, take: usize) -> Option<Patch>;   // only what differs between the takes changes
}
```

`in_take` leaves patterns, playing and everything the user has turned that is no matter of the take alone. In the window it is a
small switch beside the name of the sound.

**Round** is a thumb over the neck pickup on old flat strings with foam under them, straight into a desk and onto slow
tape: the first two partials within 3 dB of each other, the third 6 to 10 dB below, from 400 Hz on 12 dB an octave
less or more; it swells in 8 to 15 ms without a click, holds its level (a slow squeeze), and ends when the hand says so.
Never a sine: the second and third partial are what a small speaker plays. Roots also gets a new category, **Version**, with eight
sounds and new lines for them: long notes, holes on the one, short pick-ups into the chord, octave drops, minor
pentatonic with the low seventh. All of them written by us.

As it was built:

- `Kind::take_named(key)` finds one for the window and for files, `takes::origin(&patch)` the factory sound a patch
  came from, `factory_takes(kind)` all sounds in all takes. A preset is written once; `only("round", ...)` holds the words one
  take needs, `loud([...])` a volume for each. `in_take` takes the rig along box by box: what the user has put in, taken out
  or turned stays, the rest moves to the other take.
- A file without a `take` was saved before there were any: it is taken for the second round's sound (Worn, Open mic, Wood), which it is.
- Two parameters are new, at the end of their blocks. *Cable* (`pickup_cable`): how short the cable behind the pickup is, 0 the
  long old one of the second round, 1 the resonances of the first; it is what Bright and Worn differ in most. *Proximity*
  (`body_near`): what a close microphone adds below 200 Hz.
- Round is not over the neck pickup but over the split one, 14 cm from the bridge: at the neck the third partial is all but gone, and
  what is left is the sine it must not be. A desk that is turned up at 240 Hz makes up for the thumb. Foam is only on some sounds: the
  notes have to hold.

## Dry instruments

No factory sound of an instrument has an echo, springs, a plate or a room any more, and the shelf of its Rig page does not
offer them (`Category::Echoes`, `Category::Spaces`). Amps, speakers, pedals (phaser, swirl and tremolo too), desk and tape stay:
they are the sound of the instrument. The engine still plays every device, so patches saved with an echo go on working,
and show it. *Throw* is only shown when there is an echo in the rig.

## Dubwise: the effects as a plugin of their own (`plugins/dubwise`)

An audio effect made of the rig: stereo in, stereo out, the same boxes and cables, the same window with other pages. It
has **no note port**: hosts that take plugins with notes for instruments (OTAkit up to 104) give those no sound.

In the engine it is a fifth `Kind`, `Kind::Dubwise`, with `is_effect()`: no player, no strings; input 0 of the rig is what
the host sends. `Kind::INSTRUMENTS` are the other four, `Kind::ALL` all five. It shows only: the switches and knobs of the
boxes, Throw, Volume, Width, and a new block **Desk**:

| key | |
|---|---|
| `desk_input` | -24 to +12 dB, how hot the sound goes in |
| `desk_drop` | the dry sound goes; echoes and springs ring on, and what is thrown still echoes |
| `desk_hold` | the echoes go round without fading and take in nothing new |
| `desk_kick` | from off to on: a boot against every spring tank |
| `desk_hand1`, `desk_hand2` | two hands: each moves one knob or one cable, as the wheel and the pressure do in the instruments (`Rig::hands`) |

- *Drop* closes the cables that lead from the dry side past the echoes and spaces: from a box that leads to one, to a box
  that does not. If there is none, it closes the input.
- *Hold* sets the feedback of all echoes to where the level just stays, through their own soft ceiling, and closes their inputs.
- It works in steps of 32 frames, so it is 32 frames late and says so (`clap.latency`); `clap.tail` says how long it rings.
- With nothing in the rig but a cable it is a wire: what comes out is what goes in, to -100 dB.
- Asleep when nothing comes in and nothing rings.

Factory sounds: about 28, in the groups **Echo**, **Springs**, **Rooms & Plates**, **Whole Desks**, **Sweeps**. The ones that were
inside the instruments come back here under the names they had (*Dub Station*, *Echo Chamber*, *Kicked Tank*, *Version Side*...), so
that instrument plus effect is the sound the user knows. Some are made for a whole mix, since OTAkit has plugin effects only on the
master so far.

**The window**: the frame of the instruments without keyboard, slots and Listen. Two pages:

- **Desk**, to play on. What the rig holds, from left to right, as large live pictures (those of the Rig page, bigger) that are
  dragged: the echo (across is time, on note values; up is how often it comes back), the cut (the curve with its corner), the
  tank (click: kick, harder further down), room or plate (size and length), sweeps. Between them the ways in as beams of light
  that are pulled up. Under them four large pads, held or latched: **Throw, Drop, Hold, Kick**, and the two hands.
- **Rig**, as in the instruments, with all devices.

## Drums that are hit (`drum-synth`)

The models so far are banks of modes struck by a pulse, with filtered noise under an envelope for everything that is noisy. That is
how a good drum machine works, and what it sounds like. They stay, as *Synth kick, Synth snare...*, with their keys. Beside them
come models of the drum and of what hits it, `family()` "Played":

- **The stick, the beater**: a mass on a spring that hardens (felt, wood, nylon), against the moving head. How long it stays,
  how bright it is and whether it bounces come out of that, and so does what velocity does.
- **Two heads** with the air between them, a shell, muffling that takes the highs first; tension that rises with the swing,
  so the pitch falls as far and as fast as the energy does.
- **Wires that hit**: twenty strands lie on the lower head and are thrown off it. The buzz is their collisions, late by
  the way through the drum, chattering in time with the head, longer for soft strokes than one expects. No noise under an envelope.
- **Cymbals and hats**: hundreds of modes; what is hard sets the high ones going after the low ones (the bloom); two
  hats that touch each other chatter.
- **Brushes, side stick, rim shot, cross rhythms of the hand**: other things that touch, not other sounds.
- **Air**: each hit is heard by a close microphone and by a pair over the kit, with the floor's reflection: a drum is never only near.
- No two hits alike: place, angle, force and what the head was still doing differ.

Measured against real recordings (band envelopes, noisiness, the length of each band), as far as there are any on the machine:
numbers only, nothing of them is kept. Budget: 1.5 % of a core for a drum, 2.5 % for a cymbal.

**Pads** starts with a played kit, and "New kit" offers several: *Dry Seventies, One Drop, Break Room, Walking Brushes, Two-Tone*, and
the *Synthetic* one it had. Projects that are saved keep their sounds.

**The previews** are played by Pads' own engine with these kits, its room and its glue, by a drummer whose hands are not on the grid.

## Order

1. In parallel, each in a worktree of its own: drums (`drum-synth`), takes and dry sounds (`string-engine` presets, words, model),
   the effect's engine and plugin (`string-engine` kind, params, engine; `string-shell`; `plugins/dubwise`).
2. The window: Desk, takes, shelves. Kits in Pads and the drummer of the previews.
3. Merge, all tests, OTAkit, install, clips.

## What came out

- **Bright** was matched to the first round by its average spectrum, and that hid something: the first round had its springs in the sound,
  so a dry copy with the same average begins too sharp and rings too short. Less noise of the pick and fresher strings
  (`play_noise` 0.25, `strings_bright` 0.85) bring both within 2 dB, from the first 10 ms to 80 ms after a stroke.
- **Deep** has 5 dB more than the first round under 90 Hz. Its notes an octave up the neck are 4 to 5 dB softer than the open strings: the close
  microphone lifts only what is low.
- **Dubwise** is measured against our own instruments, so its levels have to be looked at whenever those change (`tests/desk.rs`).
- **Kicks** are no nearer to seven recorded ones than the synthetic kick was, by the distance we measure; snares are much nearer (4.3 dB
  against 8.0), toms had no clean recording to be measured by. A whole played kit costs about 4 % of a core.
