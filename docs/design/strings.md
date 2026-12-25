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
| `crates/amp-kit` | compressor, wah, fuzz, amps, cabinets, tape echo, spring tank, tremolo, desk filters | dsp-kit, bass-fx |
| `crates/string-engine` | `kind.rs`, `params.rs`, `patch.rs` (the contract, written), files, player, voices, rack, presets, offline render | all above |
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

## amp-kit

Block based, stereo or mono as noted, `set(&Settings)` glides over the next `process` call (blocks
<= 64 frames), `reset()`, `idle()`, `from_index` enums in the order of `params.rs`: same style as
`bass-fx` (read it first, reuse its half-band pair, `Phaser`, `Reverb`, `Output` and tools; make
private helpers public there rather than copying them).

- `Comp` (mono): amount 0..1 is one knob (threshold, ratio, make-up together); optical character.
- `Wah` (mono): pedal position 0..1 -> a resonant band/low-pass whose frequency *and* sharpness
  *and* gain move as in the inductor circuit; soft saturation of the inductor. Models: Weeper
  (vocal, classic), Shaft (wide, singing, hi-hat like on scratches), Clyde (smooth, dark), Auto Mu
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
  or latched style key, else the Style parameter; Touch turns very soft notes into Ghost/Scratch and
  very hard ones into Dig/Slap/Chuck (each instrument its own natural pair).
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
  do not strike. In "Patterns" mode the first eight pick patterns A-H from the next step on, the last
  one stops.
- **Grooves.** While on, held keys are fingered and the pattern strikes. Steps that would have
  begun before the key was pressed are skipped, but a key pressed up to 60 ms after a step plays it
  at once. Swing, Feel (negative: the pattern runs ahead, using the steps it knows are coming),
  Vary (seeded by Seed and song position), Ghosts. Song sync follows the host's beat exactly also
  when the song jumps or loops; without a running transport it free-runs from the key.
- **Walk** (basses): four to the bar from the chord, as in `Degree::Walk`.
- **Wheel, pressure, bend**: to the targets in `params::play::TARGETS`.

### The sound

Strings -> pickup or body -> `rack.rs` in this fixed order: Comp, Wah/Fuzz (either way round),
Phaser, Amp + Direct, Cab, Tremolo, Echo and Spring (sends), Desk, Room, Weight, Output.

### API

```rust
pub struct Engine;
impl Engine {
    pub fn new(kind: Kind, sample_rate: f64, max_block: usize) -> Self;   // allocates
    pub fn set_values(&mut self, values: &Values);      // every block, cheap when nothing changed
    pub fn set_grooves(&mut self, grooves: &Grooves);   // copies, no allocation
    pub fn note_on(&mut self, key: u8, velocity: f32);  // now: the caller splits blocks at events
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
}
pub fn render(patch: &Patch, sample_rate: f64, notes: &[RenderNote], bpm: f64, seconds: f64) -> [Vec<f32>; 2];
pub fn factory_patches(kind: Kind) -> &'static [Patch];   // about 24 each, each with useful patterns
impl Patch { pub fn to_json(&self) -> String; pub fn from_json(kind: Kind, bytes: &[u8]) -> Result<Patch, PatchError>; }
```

Files: `{"format": "dsds.strings", "kind": "roots", "version": 1, "name", "category", "values":
{"wah_pedal": 0.4}, "grooves": [{"name", "grid": "1/16", "steps": [...]}]}`; only exposed
parameters; lenient like `bass-engine/src/file.rs`; a patch of another instrument is an error.

Speed: one bass note under 3 % of a core with its default rack, six strings strummed under 6 %.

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
