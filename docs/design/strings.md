# Upright, Offbeat, Wacka, Roots: four plucked instruments without samples

| Plugin | Id | What it is |
| --- | --- | --- |
| **Upright** | `com.dsds.upright` | Double bass for jazz, funk, and the kind of upright that sits under drum'n'bass breaks |
| **Offbeat** | `com.dsds.offbeat` | Reggae and ska rhythm guitar: skanks, chops, scratches, spring tank |
| **Wacka** | `com.dsds.wacka` | Seventies funk guitar: stabs, scratches, chicken picking, and a foot on the wah |
| **Roots** | `com.dsds.roots` | Deep roots and dub bass guitar: flatwounds, foam, a big warm amp, a dub desk |

They are **opinionated**: "the sounds", not a laboratory. Real enough to be taken for an instrument,
pushed towards how the records sound. What makes them good, in this order:

1. **The player.** Simulated instruments sound fake mostly because of phrasing: every note joined up
   the same way, stiff timing, chords no hand could hold. So: real fingerings, strokes with a
   direction, ghosts, choking, slides and hammers from overlapping notes, a hand that keeps moving.
2. **Big lows and a true attack.** Weak lows and thin strings are the next complaint. The first 30 ms
   and the fundamental get the most care.
3. **Easy.** Hold one key and it already sounds right. Everything else is optional: an octave of
   style keys under the range, an octave of right hand keys above it, eight patterns that play
   themselves.

## Layout

| Crate | Job | Depends on |
| --- | --- | --- |
| `crates/string-model` | the string: pluck, bow, touch, stop, slide, slap; pickups; the double bass body | dsp-kit |
| `crates/amp-kit` | pedals, amps, cabinets, echoes, springs, rooms, plate, tape machine, desk: units, and a table of devices | dsp-kit, bass-fx |
| `crates/string-engine` | `kind.rs`, `params.rs`, `patch.rs` (the contract, written), files, player, voices, rig, presets, offline render | all above |
| `crates/string-shell` | the CLAP plugin and its window, for any `Kind` | string-engine, plugin-kit, ui-kit |
| `plugins/{upright,offbeat,wacka,roots}` | a few lines each: which `Kind`, id, look | string-shell |

House rules, all crates: nothing on the audio thread allocates, locks (try_lock only), frees or
panics; no `unsafe` outside the plugin shell; test names are sentences; NaN and infinities never get
stuck in state (flush to 0); output does not depend on the host's block size and hardly on the
sample rate (test 44.1/48/96 kHz); comments say why, in plain English; no new external crates.
Files stay under ~600 lines. All values an engine takes are clamped, never trusted. **No samples and
no recorded impulse responses; no code copied from elsewhere** (several Faust, STK and AGPL string
models exist: read papers, not their source). Same input, same output: randomness is seeded.

## string-model

A digital waveguide with two rails, not a filtered loop: the string has a *shape*, so it can be
struck, touched, listened to and hit against the fingerboard at any place, and each of these changes
it as it should.

- **State**: displacement waves (f64) travelling both ways between bridge and stop, for two
  polarisations: across the fingerboard and towards it. Places are measured in metres from the
  bridge, so a pickup or a palm stays put while the left hand moves (that is why high notes on one
  string sound fatter). It runs at 2x for hosts at 44.1/48 kHz, 1x from 88.2.
- **Loss**: per trip, so that partials decay as measured on real strings:
  1/T60(f) = 1/T_low + (f / f_c)^2 / T_ref and never flat. T60 of the fundamental within 15 % of what
  is asked. The two polarisations decay differently and are a few tenths of a cent apart: a strong
  attack with a long, quieter, slightly beating tail. The body steals energy near its resonances.
- **Stiffness**: allpass cascade; partials at n f0 sqrt(1 + B n^2) up to at least the 12th on the
  lowest strings, B from ~2e-5 (thin guitar) to ~4e-4 (double bass E). Its delay is compensated:
  **every note within 1.5 cents** at all sample rates, open or stopped, low C1 to B5.
- **Tension**: loud notes start a little sharp and settle (up to ~25 cents at full Dig).
- **Pluck** as contact, not as a noise burst: finger or pick is a soft spring and damper that lands
  (stopping what still rings at that place, a small click or thump), pulls the string aside, and
  lets go. Width (25 mm of finger side to a 0.5 mm pick), hardness, how fast it lets go (flesh
  slides off over 4-10 ms, a pick in 0.1 ms), angle between the polarisations, strength, a little
  friction noise and grain of the winding. From `pluck()` to the peak of the attack at most 6 ms
  with flesh, 2 ms with a pick: it has to feel tight under the fingers.
- **Fingerboard**: frets (points beyond the stop, equal tempered) or a bare fretless board (points
  spread along it), with a height set by the action. A string that comes too low is stopped there,
  loses a little energy and throws it into the highs. This gives, without anything added: fret buzz,
  the growl of a dug-in upright, the mwah of a fretless, the clack of slap. Must be passive.
- **Touch**: up to four dampers anywhere: a palm by the bridge, fingers resting on dead strings,
  a finger at a node for harmonics, foam. Damps what moves there and nothing else.
- **Stop**: jumping to a new length (hammer: a knock from the landing finger; pull: a small pluck
  as it leaves), gliding (slide: continuous length, winding squeak, over frets with small steps),
  vibrato, bends. Never a click that a finger would not make. Flesh on wood loses more than a fret.
- **Bow**: stick and slip friction at a point (hysteresis solved exactly each sample), speed, force
  and place, with rosin noise. Must catch cleanly from E1 up within ~80 ms and not whistle.
- **Coupling**: takes the bridge's motion in, gives the force on the bridge out, so strings ring
  along. The loop through all strings must be passive.
- **Listeners**: force on the bridge; velocity under a pickup.
- **`Pickup`**: place(s) in metres, width of the coil (aperture), height (closer: louder, and bends
  the wave as the string nears the magnet), two coils in or out of phase, resonance of coil and
  cable (2nd order, 2-6 kHz) and the tone pot.
- **`Body`** (double bass): 40-60 modes from published measurements (air ~60 Hz, main top modes
  ~100-250 Hz, bridge hill, dense field above), scaled by size, wood and air; stereo microphone
  with distance (closeness, first reflections off the floor); a piezo under the bridge (quacky
  honk, no air); `knock(place, strength)` for hands on wood. Also a light body for the hollow body
  bass and Offbeat's hollow guitar.
- Presets of physics (`StringSpec::for_...`): double bass steel/gut/nylon, bass flatwound / nickel /
  tapewound / steel, guitar nickel / flatwound / steel, each per string: length, stiffness, decay,
  impedance, winding noise.

Speed: one string with board contact and one pickup under 0.5 % of a core at 48 kHz host rate.
Silent strings cost nothing (`is_idle`).

### As built

All strings of an instrument live in a `Rig`, on one bridge; a `Body` follows it. Everything takes
metres from the bridge, seconds, semitones above the open string, radians, and 0..=1. Numbers out of
range are clamped and what is not a number is replaced, so no caller can break it. Only `new`
allocates. No setter has to be spared: all are cheap when nothing changed.

```rust
let specs: Vec<StringSpec> = (0..4).map(|s| StringSpec::for_upright(kind, s)).collect();
let mut rig = Rig::new(&specs, &Support::UPRIGHT, sample_rate);   // up to 6; string 0 is the lowest
let mut body = Body::upright(sample_rate);                        // or Body::hollow
rig.string(1).stop(3.0);
rig.string(1).pluck(&Pluck { place: 0.24, strength: 0.6, angle: 0.25, tip: Tip::SIDE, ring_on: 0.2 });
rig.process(&mut pickup, &mut bridge);                            // both replaced; bridge in newtons
body.process(&bridge, &mut left, &mut right, &mut piezo);         // all replaced
```

What is done to a string takes effect at the next frame: split blocks at events. How the blocks are
cut otherwise changes nothing in the output.

| Type | What it is |
| --- | --- |
| `StringSpec::for_upright / for_bass / for_guitar(kind, string)` | Physics of a string, `kind` in the order of `Kind::string_names`. Public fields: `open_hz, length, mass, stiffness, sustain, sides, highs, friction, finger_loss, pull, stretch, winding, smooth, landing, board` |
| `Support::{UPRIGHT, SOLID_BASS, SOLID_GUITAR, HOLLOW}` | What the bridge stands on: how strings couple and where notes die sooner |
| `Rig` | `new, strings, string(i) -> &mut StringVoice, set_pickup, set_sympathy(0..=1), process, is_idle, reset` |
| `StringVoice` | One string, see below |
| `StringSettings {bright, sustain, growl, fretless, noise}` | 0.5 is the string as specified. `bright` is the age of the strings: 0 on for years, 0.5 for months, 1 new. `growl` is the action, see below |
| `Pluck {place, strength, angle, tip, ring_on}` | `angle` 0 across the board, PI/2 off it (slaps back), negative onto it. `ring_on`: what is left of the note that still rang |
| `Tip` | `THUMB, SIDE, FINGERTIP, FELT, NAIL, PICK`, `Tip::hardness(0..=1)` through all of them, `a.blend(b, x)`. `scrape` and `rub`: how loud and how many seconds it rubs on the winding; `vary` (0.5): how unlike each other its strokes are |
| `Strike {place, strength, hard}` | A thumb or hand thrown at the string, down on the board |
| `Touch` | `NONE, palm(weight), foam(weight), brush(place), fingers(place, weight)`; `TOUCHES` = 4 slots a string. `fingers` lie `flat`: they swallow what comes along and send nothing back |
| `Bow {place, speed, press, hiss}` | `speed` in m/s, signed: 0.1 soft, 0.25 normal, 0.6 loud |
| `PickupSettings {coils: [Coil; 2], height, resonance, peak, tone}` | `Coil {place, width, gain}`; negative gain is out of phase, `Coil::NONE` is none |
| `BodySettings {size, wood, air, distance}` | 0.5 is the instrument as it is |
| `Body` | `upright, hollow, set, knock(place, strength, hard), process, is_idle, reset` |
| `analysis` | Pitch, T60, spectrum, bands, attack: for tests and tools only, allocates |

`StringVoice`:

| Method | What it does |
| --- | --- |
| `tune(hz)` | The open string. Drift is free; more than 3 % lays the string out anew |
| `set(&StringSettings)` | |
| `stop(semitones)` | Puts the left hand down before the right one plays; no sound of its own |
| `pluck`, `strike` | |
| `hammer(semitones, strength)`, `pull(semitones, strength)` | The left hand alone; a hammer to a lower stop is a pull |
| `slide(semitones, seconds, loud)`, `sliding()` | Over the frets as smoothly as `StringSpec::smooth` says, without steps on a bare board; `loud` is the squeak |
| `bend(semitones)` | Vibrato, bends, whammy: call it every block, it glides |
| `touch(slot, Touch)` | Comes and goes within a few milliseconds, stays until `Touch::NONE` |
| `damp(Some(seconds))` | The end of a note: fingers going soft on the string. 60 dB in up to twice that time for the lows, half of it for the highs, on every piece of the string. **Stays until `damp(None)`: call that before the next note** |
| `bow(Some(Bow))`, `bow(None)` | From now on, until lifted. Changes glide |
| `node(n)` | Where to `brush` for harmonic `n` of the note that is stopped |
| `is_idle()`, `reset()`, `stopped_at()`, `length()`, `swing()` | `swing` in metres, for drawing |

Things to know:

- **Hands on strings that are not played**: an undamped string at rest wakes up and rings along when
  the bridge moves enough, and then costs as much as a played one. `damp(Some(..))` on every string
  the hands cover, or `set_sympathy(0.0)`, keeps them asleep.
- **Growl** is height, relief, the lean of the string on the board and the softness of the contact, read from
  tables per string type at 0.35, 0.5, 0.75 and 1 (`BoardSpec::growl`, and `bare` for a fretless bass). Up to
  0.35 normal strokes stay clear of the board. From there on, at 0.8 of full force, it adds from 300 to 2800 Hz
  5 dB at 0.5, 9 at 0.75 and 10 at 1 on the upright; 5, 9 and 12 on a bass with roundwounds; 3, 9 and 11 with
  flats. It follows the hand: nothing at 0.5 when played softly. Guitars hardly growl.
  The board takes energy, so a firm note gets 1 to 5 dB quieter, the hardest up to 7.
- **Fretless** (basses): the string grazes the bare board near the finger. Against frets 300-2800 Hz comes up by
  3 to 7 dB within 60 to 150 ms and is gone again after half a second, most when played softly to firmly, and at a
  `growl` of 0.35 to 0.5. 2 to 4 dB quieter, and it rings for about half as long.
- **Dig** is `strength` and `angle` together: 0.25 rad for a normal note, up to about 1.2 for a dug-in
  one, which slaps back onto the board at any `growl` above 0.2.
- **Highs go first**: `friction` is a loss that grows with frequency (T60 = 2.2 / (friction f)), as in worn
  windings; `bright` makes it four times to a quarter as much. On a guitar 3-9 kHz falls by about 15 dB in the
  first 60 ms at 0.5, by 3 on new strings, by 55 on dead ones. `sides` is how long the string rings towards
  the board and across it against `sustain`: that is what makes a double bass fall fast, then slowly.
- **Harmonics**: `touch(slot, Touch::brush(s.node(n)))`, pluck near the bridge, take the touch away
  after about 0.1 s.
- **Places have a limit**: contacts work from the bridge to about 80-90 % of the sounding length.
  Beyond, they are moved to the nearest place that works, or left out (pickups, dampers).
- **Levels**: a firm note (strength 0.55) is at about a third of full scale at the pickup, the
  microphones and the piezo. A string never gives more than about 2 at the pickup, so slaps and
  strummed chords go well over 1: leave the rig some room.
- **Rates**: the strings run at twice the host's rate under 80 kHz. The filter back adds no delay
  worth reporting (minimum phase).
- **Every stroke makes its own contact noise**: skin, nail or pick rubbing over the winding and slipping off,
  in the string itself, on ringing and on dead strings alike, a little different each time. `Tip::scrape`,
  `Tip::rub` and `StringSettings::noise` say how much. Do not add another one outside for the stroke; what is
  left to the outside is wood and hands that touch no string.
- **Scratches**: `Touch::fingers(place, 0.85)` and a pluck. Broad noise for 20-25 ms, without a line more than
  about 12 dB over its surroundings. With the fingers right on the 12th fret the octave shines through (15 dB).
- **A pluck takes the hands off** that were told to go (`Touch::NONE`, `damp(None)`) but are still on their way.
  Whatever a stroke cuts of a note that still sounds bends down to nothing within 5 ms (`fade.rs`), and the finger
  comes to a stop with the string instead of stopping it.
- **No hand comes, lands or leaves in one sample** (`ease.rs`). A damp comes down in four stages of 1.4 ms and is worked
  out every 16 samples meanwhile: its click is 23 dB or more under the start of a pluck between 1.5 and 8 kHz. A finger
  that lands on a ringing string takes it along the way it was going; one that leaves lets go of the bend within
  1.5 ms. `tests/seams.rs` holds all of it. On a string at rest nothing of this happens.
- **Pops and slaps**: a pluck at 1.2-1.4 rad with strength 0.7-0.9 is a pop. It bounces on the frets
  for about 50 ms, up to 400 cents sharp and with no clear pitch, is on the note by 100-150 ms, and
  peaks at 0.8-1.3 where a firm note has 0.36. Less angle or less `growl` shortens the clatter.
- **Slides** take 8 s at most. `StringSpec::smooth` is the part of the way between two frets that the
  finger takes to hand the string over: 0 jumps from fret to fret, 1 glides as on a bare board. Either
  way they end exactly on the fret. Basses: flatwound 0.75, tapewound 0.85, nickel 0.45, steel 0.35;
  guitars: nickel 0.35, steel 0.3, flatwound 0.7, plain strings 0.4. On nickel the steps then lie 15 dB
  and more under the squeak (`loud` 1, over 800 Hz on a bass, 1.5 kHz on a guitar).
- **The left hand's fingertip**: `StringSpec::landing` is the time it takes to press the string down
  when hammering softly, a third of that when hard: 2.2 ms on a guitar, 4.0 (steel) to 6.5 ms (tape) on
  a bass, 5 on the double bass. Only the time matters; the width of a finger is 0.15 ms of string. The
  end of the string travels to the board meanwhile. Pull-offs let go more slowly with it too.
- **Reset** (`Rig::reset`, `StringVoice::reset`) takes all hands and bows off and starts the noise
  afresh; what a ringing string still pulled with fades out within some milliseconds. What is played
  after it is bit for bit what a new rig plays. Settings, tuning, stop and bend stay.
- **`Body::set` and `Rig::set_pickup` glide** while something sounds, and jump when all is at rest.
- **Sleep**: a string stops costing anything 110 dB under the strongest pluck, 85 dB under a hand
  (`damp`, `touch`). What it still pulls at the bridge then (up to 0.9 N under a hand) fades out in
  less than a second; the `Rig` is not idle before that.

Cost, in percent of a core of an i7-1265U at a 48 kHz host (`string-bench`; the best of eight runs
and the worst, on a machine that was busy with other work):

| | best | worst |
| --- | --- | --- |
| One bass string, clear of the frets | 0.37 | 0.68 |
| One bass string, buzzing on the frets | 0.58 | 0.95 |
| Four bass strings, clear | 1.21 | 2.12 |
| Six guitar strings, clear | 1.88 | 3.00 |
| Six guitar strings, buzzing | 3.15 | 4.61 |
| One bowed string | 0.62 | 1.01 |
| `Body` | 0.17 | 0.25 |
| Everything at rest | 0.001 | 0.001 |

That was before growl, mwah and the losses above. Against that version, run in turns on one machine: a string
clear of the board costs 1.1 to 1.2 times as much, one at `growl` 1 1.35 to 1.5 times, a fretless 1.6 times. A
dead string costs 1.35 times as much while it rings and sleeps sooner.

What the tests hold it to: every stop within 1.5 cents (worst found 1.15), partials 2-12 where
stiffness puts them (within 4 cents, 12 on the upright's E), decays within 15 % of the
`StringSpec`, energy that only falls whatever touches the string, and a pull on the bridge that
stays bounded while everything is done to it at random. No step where a string falls asleep or a box
changes, a reset rig that equals a new one, hammers and pulls on basses within 7 dB of the brightness of
a finger's pluck (hammers on flatwounds no brighter at all), slides that get smoother with `smooth`.
`tests/natural.rs` holds growl and mwah to the setting and the hand, a rattle to an end within a second,
worn strings to losing their highs first, scratches to being short and without a note, and releases to
taking the highs first and leaving no piece of the string ringing.

## amp-kit

Block based, stereo or mono as noted, `set(&Settings)` glides over the next `process` call (blocks
<= 64 frames), `reset()`, `idle()`, `from_index` enums in the order of `params.rs`: same style as
`bass-fx` (read it first, reuse its half-band pair, `Phaser`, `Reverb`, `Output` and tools; make
private helpers public there rather than copying them).

- `Comp` (mono): amount 0..1 is one knob (threshold, ratio, make-up together); optical character.
- `Wah` (mono): pedal position 0..1 -> a resonant band/low-pass whose frequency *and* sharpness
  *and* gain move as in the inductor circuit; soft saturation of the inductor. Models: Weeper
  (vocal, classic), Prowler (wide, singing, hi-hat like on scratches), Velvet (smooth, dark), Envelope
  (state-variable envelope filter). Sweeps of the whole range in 5 ms without clicks.
- `Fuzz` (mono): two-transistor germanium fuzz: soft to square, asymmetric, cleans up at low input,
  starve lowers the bias until it gates and splutters. Oversampled.
- `Amp` (mono): two gain stages with bias shift and grid blocking, passive tone stack (from the
  circuit equations) between them, push-pull power stage with sag and an output transformer that
  saturates in the lows. Five models (see `params::amp::MODELS`): Black panel (clean, scooped,
  glassy), Tweed (mid, breaks up early), British (upper mid crunch), Flip-top (tube bass amp: round,
  thick), Solid state (Jazz-Chorus-clean, hard edge when pushed). Drive 0 is clean with colour.
  Oversampled 4x. Loudness stays within +-3 dB over the whole range of Drive.
- `Cab` (mono in, stereo out by two microphone places): resonance of the box, cone break-up peaks,
  steep roll-off, directivity by microphone place; 8 choices of `params::amp::CABS`.
- `Echo` (stereo): tape delay: time glides like a tape (pitch bends), head bump, saturation in the
  loop, wow and flutter, darker and thinner each pass; past 90 % feedback it builds up and holds,
  bounded, never explodes. `throw`.
- `Spring` (stereo): two or three springs of dispersive allpass chains with the characteristic
  chirps ("drip"), reflections every ~40 ms, low-pass around 4-5 kHz; `kick(strength)`: the crash
  of a kicked tank.
- `Trem` (stereo), `Desk` (stereo): the stepped 18 dB/oct high-pass of a dub desk (a small resonant
  bump; clicking it round gives small analog steps, not digital clicks) and a low-pass.
- `Weight` (mono): octave of low end that follows the note (the engine gives the pitch), in phase
  with the fundamental, never a second bass on top.

The whole rack under 2 % of a core.

### As built

All units: `new(sample_rate)`, `set(&XSettings)`, `process(..)`, `reset()`, `idle()`. Settings have
the ranges of `params.rs` (0..1, Hz, dB, ms, seconds as noted at each field), are clamped, and NaN
does no harm. The first `process` after `new` or `reset` jumps to the settings, later ones glide.
Any block length works. `amp_kit::MAX_BLOCK` is 64.

| Unit | `process` | Notes |
| --- | --- | --- |
| `Comp` | `(&mut [f32])` | `reduction()` in dB for a meter |
| `Wah` | `(&mut [f32])` | `pedal` is the foot with all motion already in it; `depth` and `foot` (ms) only drive the Envelope, which adds its own envelope to `pedal`; `peak_hz()` for drawing |
| `Fuzz` | `(&mut [f32])` | |
| `Amp` | `(&mut [f32])` | `sagging()` 0..1; `Amp::LATENCY` = 4 frames |
| `Cab` | `(amp, cable, &mut l, &mut r)` | `cable` is what went *into* the amp. Direct is mixed in here, delayed and turned so that it adds up; `curve(hz, side)` in dB for drawing |
| `Trem`, `Desk`, `Weight` | `(&mut l, &mut r)` | `Trem::align(phase)`: 0 is loudest; safe to call for every block |
| `Echo`, `Spring` | `([&l, &r], [&mut l, &mut r])` | sends: the output is overwritten with the wet sound alone |
| `Switch` | `mono(on, x, unit)`, `stereo(on, l, r, unit)` | the On buttons: fades a unit in and out over 6 ms and does not call it while it is off; `reset()` the unit before turning it on again if its old tail should not be heard |

For whoever builds the engine:

- **Levels.** Made for notes that peak at 0.1 to 0.5. Fuzz and Amp keep the loudness of a played
  note within about 3 dB over the range of their main knob, Comp that of a hard one within 4 dB
  (soft ones come up by as much as 6), the wah that of a chord within 5 dB over the whole pedal;
  guitar cabinets keep that of chords, bass cabinets that of low notes. A wah that is not open takes
  5 to 10 dB off a scratch: that is the effect. Slow Squeeze (Speed 0) at full amount lets the start
  of a hard note through at a peak of 1.7.
- **Latency** in frames at the host rate, when on: Wah 3, Fuzz 4, Amp 4; everything else none.
- **Order.** Give `Cab` a copy of the signal from just before the amp. For "Echoes Only" run `Desk`
  over echo and springs before adding them to the dry sound, otherwise over the sum.
- **Echo** time is in seconds with the tempo already applied; above `Echo::MAX_SECONDS` (8) it is
  halved until it fits. The motor takes about 0.2 s to a new time, bends stay within two octaves.
  Feedback 0.9 holds, 1 grows for some seconds and stays below a peak of 1.4. `throw` sends
  everything whatever `send` says.
- **Spring** runs at 9.2 kHz inside, whatever the host does, and sleeps when it is empty. The first
  chirp comes after 33 ms. `kick(1.0)` peaks at about 0.9 times Mix. Feeding it some of the echo as
  well as the dry sound is worth trying.
- **Weight** is stereo (it listens to the middle and adds the same to both sides) and belongs last.
  `pitch` is the fundamental in Hz: keep the last one while a note rings out, 0 means none yet. The
  octave below fades out between 80 and 55 Hz; lower notes only get their fundamental lifted.
- **Phaser** and **Reverb** come from bass-fx and are stereo: in the mono part of the rack give
  both sides the same and take one.
- Constructors allocate (and `Spring::new` works out its tables): make them with the engine.

#### Second round: every device for itself

The effects page becomes a graph (`strings-2.md`), so everything is also a **device**: stereo in, stereo
out, in place, alone, anywhere. `table.rs` holds `DEVICES`, 37 of them, each with key, name, category,
one sentence, up to 8 knobs (`dsp_kit::spec::Spec`) and the gestures it knows (`Kick`, `Pitch`,
`Tempo`, `Foot`). `Device::new(key, sr)`, `turn(knob, value)`, `process(l, r)`, `kick`, `pitch`,
`tempo`, `reset`, `idle`. Racks are saved by key: names and order may change, keys not.

| Unit | What it is |
| --- | --- |
| `Room` | small places: 36 uneven reflections a side from the first millisecond, behind four allpasses, then 16 long lines that wander. No tone of its own, nothing under 130 Hz |
| `Plate` | steel: highs arrive first (allpass chains on the way in and in every round), dense at once, damper, low cut, pre-delay |
| `Tape` | the machine it was printed on: highs are written louder and played back softer, so a full tape rounds them first; head bump at 52, 66 or 88 Hz by speed; wow, flutter, drift; hiss that stops about a second after the music |
| `Console` | one channel, two desks: British (forward) and Jamaican (rough, narrow, heavy); low cut, two shelves, a swept mid |
| `Isolator` | three bands at 150 Hz and 2.5 kHz, 24 dB an octave, flat within 0.05 dB when level; kills; the big stepped knob in front |
| `Phaser` | four-stage pedal, or two slow phasers of six stages that sweep against each other |
| `Swirl` | two tapes that overtake each other (flanging through zero), or a dark two-copy chorus that leaves the lows alone |
| `TapeBox` | `Echo` with three heads, any of them together, and springs behind it |
| `Echo::set_model` | `Tape` (bit for bit as before), `ThreeHeads`, `Buckets` (dark, turns at once) |
| `Amp` | four more models: Bass Tower, Bass House, Jazz Combo, Chime; `set_age` |
| `Cab` | four more: 1x12 Jazz, 2x12 Chime, 4x15 Wall, 1x18 Folded; `set_age`: softer, less ringing cones |

- **Mix** of spaces and echoes: up to the middle the effect joins the dry sound, from there on the dry
  sound goes away. So 0..0.5 is an insert and 1 is a send.
- **Where the metal came from.** The small room was about eight separate echoes: echo density (Abel and
  Huang; noise is 1) 0.05 after 5 ms and 0.57 after 15, and a long tail. The new one has 0.8 and 0.9. Of
  Wacka's dry strokes, both rooms equally loud and nothing else to be heard, the old one leaves 1.5 to
  3 kHz only 25 dB under the strokes 60 ms into the gaps, the new one 43 as it comes and 35 at the same
  decay (0.6 s). Tones that stick out were *not* the difference: both are close to noise there.
- `tests/rooms.rs` holds rooms and plate against noise that dies as quickly: their highest line is never
  2 dB further out than that of the noise, after a click and after a scratch.
- **Grid.** The new units count steps of 16 frames themselves (`grid.rs`), and `Device` wraps the old
  ones in steps of 32, so what comes out is the same to the last bit however the host cuts its blocks.
- **Latency** in frames at 48 kHz, for cables that run side by side: Tape 3 and up to 180 with Wow (16 as
  it comes), Console 3, Isolator 8, Two Tapes 124 (the standing tape has to wait for the other), others
  none. The dry side of a Mix is never late.
- **In a loop** of 32 frames with a gain of 1.2 through a soft ceiling every device stays finite, and
  rests when the cable is pulled (`tests/devices.rs`).
- **Cost**, % of a core of 4 GHz, best of five runs on a shared machine, as they come: Room 0.55, Plate
  0.69, Tape 0.27, Console 0.27, Isolator 0.16, Phaser 0.15, Swirl 0.24, Buckets 0.30, Spring 0.49, amps
  0.37 to 0.55, cabinets 0.18 to 0.26. Three Heads takes 0.94, half of it the springs, which sleep when
  they are turned down. Room and Plate reach 0.8 while all their knobs move.
- The spring stayed as it was: a round trip of 64 ms for lows and more for highs, a limit of 4.6 kHz (2 to
  5 are published), and no line more than 6 dB over the rest.
- `examples/common/rigs.rs` has fifteen chains to start from, five each from Jamaica, Britain and
  America: `amp-chain in.wav out.wav rig:ja_skank`, or devices one by one; `amp-chain` alone lists all.

`amp-bench [name]` prints what each unit costs, `amp-probe [name]` prints curves, levels and harmonics,
`amp-render <dir>` writes typical chains and all rigs as WAV and spectrograms. The makeup tables in `amp.rs` and
`fuzz.rs` were filled in from `amp-probe loudness` and `amp-probe fuzz`; measure again after
touching a gain or a curve.

## string-engine

### The player (`player/`): keys in, hands out. No DSP; plain, exact, tested on its own.

Turns notes, wheels, transport and patterns into timed actions for strings. Every action carries a
frame offset; nothing depends on block size.

- **Fingering.** Basses: the string and fret nearest to where the hand is (Neck Position pulls it;
  open strings are allowed low down), staying on a string for hammers and slides; "Several" gives
  double stops. Guitars: `voicing.rs` turns pitch classes into something a hand can hold: at most
  four frets wide (barre allowed), on the strings of the chosen set, all essential notes (3rd and
  7th first, then the colour, then the root, fifth last), the played top note on top if it can be,
  near the last shape so changes move little. The answer for a chord is found when it is pressed,
  without allocating, in under 50 us.
- **Chords.** "As played": two or more held keys are a chord; a lone key plays that single note.
  Keys pressed within ~12 ms belong to one stroke (the first note is not delayed: the
  stroke starts at once and strings not yet passed take the new notes). "One finger": the key is
  the root, Quality the chord. "In key": the diatonic chord on that degree (with 7th and 9th on
  Wacka) and a key outside the scale gives a chromatic passing chord of the same shape. The
  register of the key chooses the inversion. Name of the chord for the display.
- **Strokes.** Down goes from the low to the high string, up the other way and lighter, thinner,
  fewer strings. Strum time is the time across, spread like a swinging arm (not even).
  Accent, and small differences from Human. Strings not in the chord are damped, and clack.
- **Styles**: what each means is in `kind.rs`. Chosen by: right hand key or groove step, else held
  or latched style key, else the Style parameter; Touch turns very soft notes into Ghost/Scratch, and
  on Upright very hard ones into Dig. On the guitars and Roots the hardest touch is the same style,
  louder and brighter: hosts write notes at full velocity, so it must never be something quieter.
- **Legato** (basses, and guitar single notes): overlapping notes hammer on, pull off or slide, by
  interval and by how far the hand would have to move. Letting go of the second key goes back to
  the first (trills).
- **Letting go**: Release; finger comes off with a small noise. Chops end after Chop Length even
  while the key is held.
- **Right hand keys** (84-95), strokes on what the left hand holds; Style keys and Touch still count.

  | Key | Guitars | Basses |
  | --- | --- | --- |
  | C | down | root |
  | C# | root note | half step below |
  | D | up | fifth |
  | D# | low strings | third |
  | E | scratch down | octave |
  | F | scratch up | ghost |
  | F# | high strings | rake into the root |
  | G | hard, let ring | low seventh |
  | G# | rake | slide into the root |
  | A | short chop | short muted root |
  | A# | tremolo while held | roll while held |
  | B | all strings stop | all strings stop |

  While any right hand key was used since the left hand last moved, left hand keys only finger, they
  do not strike. The B is no stroke: it stops what rings and nothing that comes after. In "Patterns"
  mode the first eight pick patterns A-H from the next step on, the last one stops them, until
  another is picked, the mode changes or a patch is loaded.
  A chord that reaches above key 83 plays its upper keys here. That is meant: a chord and a stroke
  for it may well come at the same time, so nobody can tell the two apart.
- **Grooves.** While on, held keys are fingered and the pattern strikes. Steps that would have
  begun before the key was pressed are skipped, but a key pressed up to 60 ms after a step plays it
  at once. Swing, Feel (negative: the pattern runs ahead, using the steps it knows are coming; from 0
  up nothing is ever early, whatever Human says), Vary (seeded by Seed and song position), Ghosts.
  A chord that changes on the beat is struck once: a step that ran ahead of it is put right by the
  left hand. Song sync follows the host's beat exactly also
  when the song jumps or loops; without a running transport it free-runs from the key.
- **Walk** (basses): four to the bar from the chord, as in `Degree::Walk`.
- **Wheel, pressure, bend**: to the targets in `params::play::TARGETS`.

### The sound

Strings -> pickup or body -> `rig/`, a graph of boxes and cables that belongs to the patch (`strings-2.md`)
-> `master.rs`: Weight, volume, width, clip.

### API

```rust
pub struct Engine;
impl Engine {
    pub fn new(kind: Kind, sample_rate: f64, max_block: usize) -> Self;   // allocates
    pub fn set_values(&mut self, values: &Values);      // every block, cheap when nothing changed
    pub fn set_grooves(&mut self, grooves: &Grooves);   // copies, no allocation
    pub fn note_on(&mut self, key: u8, velocity: f32);  // now: the caller splits blocks at events
    pub fn note_on_string(&mut self, key: u8, velocity: f32, string: u8);  // a wish: there, if one note is meant
    pub fn note_off(&mut self, key: u8);
    pub fn choke(&mut self, key: u8);
    pub fn all_notes_off(&mut self);
    pub fn all_off(&mut self);                          // silence at once, tails too
    pub fn pitch_bend(&mut self, bend: f32);            // -1..=1
    pub fn mod_wheel(&mut self, value: f32);
    pub fn pressure(&mut self, value: f32);
    pub fn transport(&mut self, bpm: f64, beat: Option<f64>);  // None: not running
    pub fn process(&mut self, left: &mut [f32], right: &mut [f32]);   // replaces
    pub fn is_idle(&self) -> bool;
    pub fn reset(&mut self);
    pub fn telemetry(&self) -> Telemetry;               // telemetry.rs, written
    pub fn set_rig(&mut self, change: &mut RigChange) -> bool; // false: not yet, ask again with the next block
    pub fn retired(&mut self) -> Option<Unit>;          // old devices, to be dropped on another thread
    pub fn kick(&mut self, place: u8, strength: f32);   // a boot against one box: springs
}
pub fn render(patch: &Patch, sample_rate: f64, notes: &[RenderNote], bpm: f64, seconds: f64) -> [Vec<f32>; 2];
pub fn factory_patches(kind: Kind) -> &'static [Patch];   // about 24 each, each with useful patterns
impl Patch { pub fn to_json(&self) -> String; pub fn from_json(kind: Kind, bytes: &[u8]) -> Result<Patch, PatchError>; }
```

Files: `{"format": "dsds.strings", "kind": "roots", "version": 1, "name", "category", "values":
{"wah_pedal": 0.4}, "grooves": [{"name", "grid": "1/16", "steps": [...]}]}`; only exposed
parameters; lenient like `bass-engine/src/file.rs`; a patch of another instrument is an error.

Speed: one bass note under 3 % of a core with its default rig, six strings strummed under 6 %.

### As built: the player

`Player` has the inputs of `Engine` (`note_on` .. `transport`, `set_values`, `set_grooves`) and one
output: `advance(frames, |offset, Action|)`, in order, `offset < frames`. `target(t)` gives what
wheel and pressure do to a parameter of the player, `show(&mut Telemetry)` the picture.

| `Action` | What the string or the rig has to do |
| --- | --- |
| `Stop {string, fret, how, noise}` | The finger. `Set` ends what rang and a strike follows; `Hammer(force)`, `Pull(force)`, `Slide(seconds)` take a ringing string there. Below fret 0 (lowest string of a bass) the string is let down |
| `Damp {string, seconds, noise}` | Dies in that time and **stays damped until the next `Stop`** |
| `Strike {string, strike}` | `tool`, `place` in metres from the bridge, `hardness`, `strength`, `snap`, `palm`, `up`. On a damped string it is the click of a dead note |
| `Touch {string, node}` | Finger on a node, frets above the stop; 0 takes it away |
| `Push {string, semitones, seconds}` | A bend of one string; a `Set` starts from 0 again |
| `Bow {string, force, speed, place, seconds}` | `force` 0 lifts it. Always lifted before a `Damp` or a `Strike` |
| `Palm {string, amount}` | The palm on a string that rings |
| `Bend`, `Vibrato` | All strings |
| `Knock`, `Splash`, `Throw`, `Foot` | Wood, spring tank, echo send, wah pedal |

What the tests hold it to: hammers go up, pulls go down, slides start at a fret, nothing is hammered
on a string that does not ring, a line ends on the key that is still held, the size of blocks
changes nothing, and when all keys are up everything ends by itself.

One rule in the code: **what a string does is only changed by an action that is carried out**
(`wire.rs`). What it will do is worked out from that and the queue each time, never remembered. So a
plan can be called off at any moment. Do not add a field that says where a finger is going.

Different from the above, or not said there:

- **Range.** Roots goes up to key 63, its 20th fret.
- **Chords.** Keys within 30 ms are one stroke, not 12: hands on keys are that far apart. The first
  key sounds at once. Strings that were struck already are not struck again; if a finger is wrong
  for the whole chord it is put right, the more quietly the sooner: with keys 7 ms apart about two
  fingers in three chords, some four frets each. The shape can depend on the order of the keys (in
  about a quarter of the chords that were tried), as one that keeps ringing strings is preferred.
- **Octaves on guitars** (As Played): two keys an octave apart are two notes, more of the same name
  as many as a hand can hold. Under a pattern they are one key and its chord.
- **The root of a chord** on basses is the one under its lowest key; where the neck ends, the one over.
- **Patterns run one step of the engine (32 frames) behind the song** (`Clock::lag`), as keys do. So
  the chord on a beat is known before its step is struck, wherever the beat is.
- **A step that ran ahead** (negative Feel) is corrected if the keys change up to 30 ms after its
  beat (`step_goes_on`): what rings goes to its new fret, the rest is damped or struck. A bass
  stays on its string if that is up to 7 frets away. A dead stroke is left as it is. The corrected
  downbeat is within 2.6 dB of one at Feel 0, on Roots up to 3.5 dB above it if the string is let go
  of a fourth down.
- **Silence is time too.** While the engine sleeps the player's clock goes on (`pass`). Awake again
  (`wake`), missed steps stay missed, but for one up to 60 ms ago, which a late key still gets.
- **A held tremolo or roll key** goes on through a change of chords, and rests while nothing is held.
- **After a line** in One finger or In key, a style that is not a line strikes its chord.
- **The wheel moves the foot at any Depth** and in every motion: all of its way goes along.
- **Lines on guitars** (As Played): a key that comes while a single other one has been down for more
  than 80 ms goes on as a line. With Legato off it is struck and joins the other one as a chord.
- **Basses under a pattern or the right hand**: the newest key is the root. Older ones wait and come
  back when it is let go.
- **Touch.** Soft turns into the ghost or scratch on all four. Hard: only Finger to Dig on Upright.
  The borders are parameters (`play_soft`, `play_hard`).
- **An arm moves in an arc** (`Met::in_passing`, guitars): it catches the first string of a strum
  hardest, and meets each one at another place and angle. `look::strum` and the window use the same.
- **The top of a high chord.** On guitars a key above 83 that comes within 10 ms of a chord, close over
  its top and with a name the chord does not have yet, belongs to the chord and not to the right hand.
- **Scales.** Harmonic minor is natural minor with a major V and a diminished chord on the raised
  seventh. Over a plain major chord, lines use the flat seventh.
- **Walk** aims at the root of the chord that is held, as nobody knows the next one. When the chord
  changes it goes on from the note it played last and does not play that again.
- **Swing** moves the second of each pair of eighths or sixteenths; triplet grids ignore it.
- **Single Notes**: keys struck within 12 ms are one, and the lowest plays.
- **Tremolo, roll and shake** go in the note length of the song that is nearest to what a wrist does
  (80 ms on guitars, 115 on basses, 105 for the shake), and follow the left hand while they last.
- **Scratches** go over all chosen strings once, however many keys follow. A Chuck goes over all
  six. The scratch of a Double is over before the chord comes, whatever Strum Time says and
  however late a key changes the chord, and in a pattern the length of the step counts from the chord.
- **Bends** of a chord are a semitone and of all its strings alike; of a single note a whole tone.
  Going on to the fret the finger is on lets the bend down.
- **Clusters** of more than six different notes are thinned before a shape is looked for.
- **Voicing** in release, on a laptop core at full clock: 3 to 7 us for a chord with a name, 26 at
  most, 31 for any keys at all on six strings. The same laptop throttled to 1 GHz takes several times
  that, so compare steps (a test limits them) and not times.

`player-print` shows all of it as tab, `-- styles` every style of each instrument. The random-play
tests take the number of plays from `WILD` (`WILD=20000 cargo test -p string-engine wild`) and print
the shortest play that fails: run them long after any change to `hands.rs`, `ring.rs`, `left.rs`.

### As built: the sound

`Player` -> `voices/` (strings, box or pickup, noises of the hands) -> `rig/` (amp-kit) -> `master.rs`.
All of it goes in steps of 32 frames on a grid of the engine's own; actions of the player land on
their exact frame, those for the rig (`Foot`, `Splash`, `Throw`) on the next step. The size of the
host's blocks changes no bit of the output. An engine whose tails are over only counts beats.

Things that are the way they are for a reason:

- **Strength.** `settings.rs`: 30 dB for each 1 of level, scaled by Dig. Level also makes the finger
  harder, which is what makes soft notes dark. It turns around 0.78, the usual touch.
- **Two rigs per kind of strings.** A string that is struck while a hand is still damping it loses
  6 to 13 dB, as the hand takes some 4 ms to come off in string-model. Such a note starts on the same
  string of the other rig. It costs memory, and CPU only while the old string dies.
- **Help.** A hammer, pull or slide on a string that has nearly died gets a soft pluck along with it
  (`HELP`), or fast lines fade away. The more the string still swings, the less.
  A slide only gets as much as the note was struck with.
- **Mend** (`noise.rs`). A string that is cut off (only when a third note comes on it within the
  damping of the first) still pulls at the bridge, and the box makes a thump of that. Mend fades it.
- **The noise of a stroke** is made by the string (`Tip::scrape`, `Tip::rub`); `voices/touch.rs` only says
  how much. It falls faster than the note with a light touch, or soft strokes would hiss. What the
  outside adds is a finger landing on a fret and the wood of Upright, nothing for a stroke or a release.
- **A hand that ends a note** lies flat on the string, the slower the lighter (`SOFT`), on open strings as
  on fretted ones. So the highs go first and nothing rings on between the fingers and the bridge.
- **Drift** goes up to half a semitone; the power of 1.5 keeps the lower half of the knob subtle.
- **Growl of Upright starts at 0.45**: the usual touch is clear of the board, a hard one growls. From 0.5 up the
  usual one rattles as well, which takes 5 dB and more of its lows.
- **Pickups come along up the neck** (`Voices::reach`): one that lies beyond 0.62 of the shortest stopped string
  is moved towards the bridge. string-model leaves out a pickup beyond some 0.8, and Roots' neck pickup
  heard nothing of the two highest keys.
- **Harmonics of Roots** are the octave (12th fret). That of the 5th has a node right over the neck pickup.
- **`tests/switching.rs`** turns every knob back and forth while a note rings, as a step is only as high as
  the wave is at that moment.
- **A bow is taken off** the string that a new note leaves for the other rig, or it would drone on.
- **Harmonics** count as the note they sound for Weight and for what the picture shows, until a finger
  lands. Weight goes by the lowest string that swings at least 1/20 of the widest.
- **`reset`** leaves an engine to the bit like a new one: whatever glides jumps. `Voices::settle` does that for
  the tone knob, the blend of microphone and pickup and the hollow box, also when an engine wakes up to other
  values than it went to sleep with; without it the first note would fade over to them.
- **The wah pedal** in Touch goes back to its rest after the stroke's own movement, not during it.
- **Trims** (`master.rs`): `cable` brings the strings to the 0.1..0.5 amp-kit wants, `out` makes
  the four alike. After a change to strengths, amp or pickups, measure again.

For the window: `Telemetry::hits` (the last 8 strokes: velocity, style, age) and `Telemetry::strum` (when
each string of the last strum was met) come from the audio thread. `look.rs` is for any other thread:
`touch` is the loudness and the style of a velocity, `strum` the times of a strum to come, and
`Look::note` plays one note to say how its lows and highs go. Keep one `Look`, and ask when a value changes.

- **A click on a string** is `note_on_string(key, velocity, string)`, 0 the lowest. The wish is followed when
  the key is one note and the string has it. The hand goes there, also out of the set of strings, and a
  note that rings on another string is left instead of hammered from. Otherwise (a key that means a chord,
  a pattern, no such fret, no such string) it is a plain `note_on`.
- **`StringView::bend`** is what a string is pulled by now, in semitones: Bend, vibrato and the pitch wheel
  together. `fret` + `bend` is how high it sounds, so the finger of a Bend stays at the lower fret. Slides,
  falls, dives and the Shake of a chord are in `fret`. A string at rest says 0.
- **Numbers that belong to others** are read, not copied: `look::coils(kind, select)` (place, width and gain,
  from the table that sets the pickups) and `look::BEND` and `PUSHES` (the timing of a bend). Those of the box
  and of Weight are private to string-model and amp-kit, so `look.rs` measures them on the real thing:
  `BoxView::new(kind, values)` is the box by frequency and where it breathes (half a millisecond and more:
  one for each change of a value), `look::weight()` what Weight lifts and adds under a note (one for all sounds).

Tuning: `instrument-probe` prints level, loudness, length, brightness and partials of every style
(`hand`: left hand against right, spread keys, ringing times; `ladder`: soft to hard; `key=value`
sets a parameter). `instrument-render <dir> [words]` writes WAV files, `instrument-bench` compares
with a fixed piece of work, as the clock of a laptop moves. A new factory patch: `presets/mod.rs`.

Measured with the defaults at 48 kHz, after the second round: strings, rig, tape machine and new trims, the Upright with
its microphone and the amp under it, Roots with more wood. Loudness is that of the loudest 0.4 s.

| | Upright | Offbeat | Wacka | Roots |
| --- | --- | --- | --- | --- |
| One key at the usual touch: LUFS | -22.3 | -23.3 | -22.5 | -22.2 |
| One key at full velocity: peak dB / LUFS | -7.5 / -20.0 | -7.9 / -16.9 | -7.0 / -18.7 | -13.0 / -20.7 |
| Peak from velocity 0.1 to 1, Velocity full | 26 dB | 26 dB | 24 dB | 19 dB |
| Low string rings for, open / at the 7th fret | 3.5 / 2.0 s | 5.4 / 4.6 | 5.9 / 5.0 | 6.5 / 4.1 |
| CPU at 4 GHz, one key held / six strings struck | about 3.6 % | 3.3 / 4.5 % | 3.2 / 4.7 % | 2.7 % |
| The 104 presets, one key at 0.8: LUFS, mean (least to most) | -18.4 (-22.9 to -18.0) | -18.1 (-18.6 to -17.9) | -18.1 (-18.8 to -17.9) | -18.0 (-18.0 to -18.0) |
| Highest peak of any preset, tried as in `tests/presets.rs` | -3.1 dB | -3.3 dB | -3.1 dB | -4.1 dB |

The -22.9 is Hands on the Box, which only knocks; the next is Gut Feeling at -19.4. The amp, the speaker and the direct
box of the Upright cost 1 % of a core, so it is over the 3 % that were meant for one bass note; its figure was taken on a
busy machine and set right by the clock.

Known to be weak: a hammer on Offbeat and Wacka is up to 3 dB softer than a pluck. Single notes
through the wah are some 8 dB louder up the neck, and the low E string of the guitars 3 to 4 dB louder
than the D beside it. Bowed notes speak unevenly: neighbours are up to 8 dB apart in their first half
second. Chord keys more than about 10 ms apart are heard as a small brush when fingers are put right
(up to 8 dB more highs for a moment, 1 dB of level).
What the first listening found is in `strings-2.md`; nobody has listened to the second round yet.

## string-shell

As Growl's shell (`plugins/growl`), which had many bugs found and fixed: start from its `core/`
(history, library, mailbox, publish), `processor.rs`, `lib.rs` and `editor/` and keep what those
fixes taught. No wavetables, matrix or background renders. The plugin is generic over a
`trait Instrument { const KIND; const ID; const DESCRIPTION; fn look() -> &'static Look; }`.

- Host parameters: `params::exposed(kind)`, ids and names from the table. Note names: the style
  keys, the right hand keys (as they are set), told to the host when they change.
- User presets: `~/.local/share/dsds/<kind>/*.<kind>`.
- Window 1180 x 740, one layout, four looks (colours, logo, drawing of the instrument):
  - **Top**: logo, presets (browser with categories), undo/redo, chord name, meter, volume.
  - **The instrument**, drawn, across the whole width and the reason to look at the window: neck,
    strings that swing with their real level, dots where the fingers are, the hand where it
    strikes. Drag the hand along the strings (Place) and up and down (Attack); drag the palm in
    from the bridge (Mute); click a string or fret to play it. Upright: dark varnish, curly scroll
    hints, f-hole. Offbeat: cream hollow body, two-tone checkerboard. Wacka: sunburst, brown and
    orange stripes, and the pedal, which moves with the foot and can be dragged. Roots: black bass
    with a pearl guard before a wall of speakers, red, gold and green used sparingly.
  - **Styles**: twelve pads with the names of their keys; lit when in play; click to choose.
  - **Panels** of knobs: Hand and Strings, Body or Pickup, Player, pedals and amp, Echo and Spring
    and Desk. Everything the instrument shows is reachable, the most played controls are big.
  - **Groove**: the pattern as a lane of steps (velocity bars, colour by style, note or part,
    stroke arrows, the wah line on Wacka), slots A-H, pattern menu, swing, feel, ghosts, vary.
  - **Keyboard** with the three zones coloured and labelled.
- `string-dev` binary (feature `dev`) like `growl-dev`: `--kind`, `--snapshot`, `--preset`,
  `--play`, `--do`, `--list`, `--set`.

### As built

- Only `StringPlugin<I: Instrument>` is generic; core, processor and editor carry the `Kind` and the
  `&'static Look` as values, so `plugin_kit::export_entry!` and `impl_plugin_gui!` work unchanged.
- A parameter is its index in the *whole* table everywhere in the shell. Only the host counts by
  `exposed(kind)`; ids the instrument does not show are refused, also from automation.
- The processor is generic over a small trait `Sound` (the engine's calls), so its tests check what
  the engine is told without needing it to sound. Pitch wheel and the newest note's tuning
  expression are merged into one bend, because the engine has only one.
- Patterns reach the audio thread as a fixed-size copy taken with `try_lock`; if that fails they
  come with the next block.
- **Listen**, beside the groove, holds an A (Am on the guitars) so a pattern can be heard with both
  hands free. It stops when the window closes, and when the host silences everything.
- A key sounds while anybody holds it: the host, the mouse, Listen (`Holder`).
- What is begun with a pattern (a click, a drag, a menu, a name) is done to that pattern: it stays on
  show until then, even if automation picks another. `tests/script.rs` plays such things, one act a
  frame.
- The panels are pages: Playing, Amp & pedals and Dub desk (Upright has two: Playing, Amp & space).
  A test checks that everything `exposed` can be reached. Big Knob is the desk's stepped high-pass,
  THROW holds the echo send open.
- Drawing (`editor/stage/`): the board (where strings and frets are) is shared by drawing and mouse;
  one art file each; strings, fingers, hand and pedal on top. Upright's fingerboard has faint
  semitone lines and dots, or nobody could click a note. From Attack 62 % the hand holds a pick,
  from 38 % nails show; some styles say what it holds (a pick, a bow, nothing), and Knock
  hits the wood below the strings. The low string is at the bottom, as the player sees it and in
  tablature. Bowed notes are drawn down and up in turn: the
  engine always says down.
- A string swings 13 pixels (the guitars 7.5) each way at full level, on the 0.6th power of the
  level, so that it is still seen to move while it is heard. The blur has an edge, dark enough to
  show on a white pickguard. A string cut off comes to rest in about 0.1 s.
- The keys of the notes under the fingers are lit on the keyboard, also for one-finger chords and
  patterns.
- The arrow beside a pattern's name lists the patterns of all factory presets: by preset, and by
  category once there are more than ten. One goes into the slot on show as one undo step; nothing
  else of its preset comes along, nor is the groove turned on.
- Hiding a window takes everything out of the hand (`Waker::let_go`, called by `plugin_kit`'s `Gui`
  for all plugins): the release of the button would never arrive.
- `ui-kit` got, without a change for the others: shaded fills (`Shade`), `Painter::together` (thin
  things that move together are repainted as one area) and `Painter::still` (a picture painted once
  on an image of its own; the instrument is one, with the foam and the base of the pedal). Without
  `still`, moving strings cost two to three times as much in a rough measurement.
- `string-dev --play "45@0=2*80 57+60+64@2" --at 0.5` plays a score through the engine and shows the
  window as it looks at that moment, having followed it from the start: a film strip is a few calls.
  `--tell` prints the telemetry instead, `--live` plays the score over and over in real time. Also
  `--pretend CHORD` (made-up hands and strings), `--groove`, `--file`, `--presets`, `--page`,
  `--open`, `--bpm`.
