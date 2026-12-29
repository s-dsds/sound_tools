# Growl: a bass synth for drum'n'bass, dubstep and brostep

One instrument that covers reeses, neuro basses, rollers, classic dubstep wobbles, "yoi" growls,
screeches and metal, with a sub that stays solid underneath. Plugin id `com.dsds.growl`.

What makes it more than another wavetable synth:

1. **The wobble lane.** A pattern in which every step has its own wobble speed, shape and range
   (1/4 at half depth, then 1/8T, then a 1/16 "mouth"...). It is one modulation source, "Wobble".
   Twelve keys from C6 (84) play the wobble speed live with the right hand.
2. **Resample.** One click renders the current sound and turns it into a wavetable in Osc 1 with
   the effects reset: the neuro workflow, without leaving the plugin.
3. **A sub that survives.** Sub routed "Clean", a low split that keeps everything under ~90 Hz mono
   and out of the effects.
4. **Everything moves.** 32 matrix slots, any source on any continuous parameter including effect
   parameters and synced rates, with live rings on the knobs.

## Layout

| Crate | Job | Depends on |
| --- | --- | --- |
| `crates/wavetable` | tables, factory tables, import, the oscillator | dsp-kit |
| `crates/bass-fx` | filters, distortions, squash, other effects, oversampling | dsp-kit |
| `crates/bass-engine` | `params.rs`, `patch.rs` (the contract, written), patch files, modulation, voices, rack, factory patches, offline render | the three above |
| `plugins/growl` | CLAP shell, core, editor | all |

House rules, all crates: nothing on the audio thread allocates, locks (try_lock only), frees or
panics; no `unsafe` outside the plugin shell; test names are sentences; NaN and infinities never get
stuck in state (flush to 0); output does not depend on the host's block size and hardly on the
sample rate (test 44.1/48/96 kHz); comments say why, in plain English; no new external crates.
Module files stay under ~600 lines. All values an engine takes are clamped, never trusted.

## wavetable

```rust
pub const FRAME: usize = 2048;       // samples in a frame
pub const MAX_FRAMES: usize = 256;

/// Band-limited versions of up to 256 frames, one per octave of pitch. Immutable.
pub struct Wavetable;
impl Wavetable {
    /// Any length; padded to whole frames, at most MAX_FRAMES. Each frame loses its DC. Loudness
    /// is evened for the whole table (peak 1), not per frame. Allocates.
    pub fn new(name: &str, samples: &[f32]) -> Self;
    pub fn name(&self) -> &str;
    pub fn frames(&self) -> usize;
    /// The wave at `pos` 0..=1 (interpolated between frames), for drawing.
    pub fn draw(&self, pos: f32, out: &mut [f32]);
}
pub struct FactoryTable { pub key: &'static str, pub name: &'static str, pub category: &'static str }
pub fn factory_tables() -> &'static [FactoryTable];
/// Built on first use, then shared by every instance in the process. Not for the audio thread.
pub fn factory(key: &str) -> Option<Arc<Wavetable>>;

pub mod import {
    /// Any mono recording to frames of FRAME samples. A file with a Serum-style `clm ` chunk or a
    /// whole number of 2048-sample frames is cut as it is; anything else is pitch-tracked and
    /// resampled so a frame holds one cycle, phases aligned so morphing does not cancel.
    pub fn from_audio(samples: &[f32], sample_rate: f64, cycle: Cycle) -> Vec<f32>;
    pub enum Cycle { Auto, Frames(usize), Hz(f64) }   // Hz: the pitch is known (resampling a note)
    /// The frame size in a WAV file's `clm ` chunk: `from_audio` only sees samples, so the caller
    /// asks this first and passes `Cycle::Frames(n)`, or `Cycle::Auto` when it is None.
    pub fn frame_size(file: &[u8]) -> Option<usize>;
}

pub enum Warp { /* the 14 of params::osc::WARPS, same order */ }  impl Warp { pub fn from_index(usize) -> Self }
pub enum FmMode { Phase, Ring, Am }        impl FmMode { pub fn from_index(usize) -> Self }

/// What the oscillator should reach by the end of the block.
#[derive(Clone, Copy)]
pub struct OscTarget { pub hz: f32, pub pos: f32, pub warp: Warp, pub warp_amount: f32,
    pub fm_mode: FmMode, pub fm: f32, pub unison: u8, pub detune: f32, pub spread: f32, pub gain: [f32; 2] }

pub struct Osc;  // up to 9 unison copies, no heap
impl Osc {
    pub fn new(sample_rate: f64) -> Self;          // the rate it runs at (already oversampled)
    /// Starts a note. `phase` 0..1, `random` 0..=1, `seed` picks the randomness. Unison copies are
    /// spread in phase so 1-voice and 9-voice hits both start without a click or a flam.
    pub fn start(&mut self, target: &OscTarget, phase: f32, random: f32, seed: u32);
    /// Renders a short control block (<= 64 frames), ramping every continuous value from the last
    /// target to this one. ADDS stereo to `out`; writes the mono sum before gain to `mono` (the FM
    /// source for others). `fm` is the modulator's mono, or None.
    pub fn render(&mut self, table: &Wavetable, target: &OscTarget, fm: Option<&[f32]>, out: [&mut [f32]; 2], mono: &mut [f32]);
}
```

- Phase FM depth: 100 % is an index of about 4π·(perceptual curve), enough for screaming metal.
- Warps must be continuous in the amount (0 % is exactly the unwarped wave) and musical over the
  whole range. Sync: up to 16x. Formant: windowed fast read, holds formants while the pitch moves.
- Aliasing: choose the mip level from the *effective* read speed (warp slope included), crossfade
  between levels. The engine runs oscillators at 2x.
- Unison: detune law spreads copies unevenly (as a supersaw does); constant loudness from 1 to 9;
  the centre copy stays centred; mono sum must not hollow out.
- Factory tables, at least 40, all from formulas (no samples), 64+ frames when it helps, in
  categories: **Analog** (saw→square, PWM, saw stacks, sine→saw), **Growl** (moving formants over
  rich spectra: "yoi", "yah", "wow", "rrr", talking robots), **Vocal** (vowel sweeps from a glottal
  source through formant tracks), **Reese** (baked-in beating saws), **Metal** (FM pairs with
  moving index and inharmonic-feeling partials), **Digital** (bit patterns, folded sines, PD
  resonance à la CZ), **Harsh** (screech, tear, laser). These make or break the brostep sounds:
  spectral movement between frames must be large, smooth and characterful, with strong 300 Hz–4 kHz
  formants when played at F1 (43.65 Hz).
- Speed target: 9 unison copies of one oscillator, warped, under 1.5 % of a core at 96 kHz.

## bass-fx

Everything stereo, in place, block based: `fn process(&mut self, l: &mut [f32], r: &mut [f32])`
after `fn set(&mut self, &Settings)`. Continuous values glide from the previous settings to the new
ones over the next `process` call (blocks are <= 64 frames); `reset()` clears all state and makes the
next `set` jump. Settings structs mirror `params.rs` (same names, same units, same meaning as the
hints there); enums come with `from_index` in label order. Units: `Filter` (all 16 of
`params::FILTERS`), `Dist`, `Squash`, `Hyper`, `Phaser`, `Shifter`, `Eq`, `Delay` (time in seconds),
`Reverb`, `Split` (Linkwitz-Riley crossover: low mono, high), `Output` (width, pump gain applied by
the caller, clip, safety limiter), `Down2`/`Up2` (steep, low-latency half-band pair, stereo).

- **Ladders** are zero-delay-feedback with saturation inside the loop, self-oscillate at 100 %,
  survive cutoff sweeps of 8 octaves in 5 ms without clicks or blow-ups, and `morph` gives back the
  low end that resonance eats. **Acid** squelches (diode character, resonance that thins).
  **Scream** has distortion in the feedback path and howls. **Vowel** morphs A E I O U smoothly with
  cutoff shifting the formants (800 Hz is neutral). **Comb** cutoff is the comb's pitch. **Phaser**
  has 8+ stages with sharp resonance.
- `Dist` oversamples 4x inside; loudness stays within ±3 dB from drive 0 to 100 % on a bass at
  -12 dBFS; dry and wet are phase aligned so Mix never combs.
- `Squash` is the famous three-band up-and-down compressor (crossovers near 88 Hz and 2.5 kHz,
  very steep ratios both ways). Silence must stay silent: upward gain is capped and gated.
- `Shifter` is a true single-sideband shifter. `Phaser` kind "Barber pole" rises forever.
- `Output`: never above 0 dBFS (sample peak) whatever comes in.
- As built: `Split::process(l, r, low)` leaves the highs in place and writes the mono lows to `low`;
  `Output` applies `volume` (dB) itself, before the clip; `Squash::gains()` is in dB; `Squash` time
  is a multiplier, higher is slower. Drive tops out at 48 dB for the clippers, 30 dB for the folders,
  14 dB for Rectify. `Dist`, `Shifter`, `Squash` and `Output` turn phases even when dry (levels stay
  flat); the others leave the dry sound bit for bit. Self-oscillating filters let go once their
  input has been silent for 0.25 s, so nothing drones on after the last note.
- Off units cost nothing: the caller skips them; `idle()` says when a tail (delay, reverb, comb) is
  below -100 dB so it can stop.

## bass-engine

```rust
/// Everything the audio thread needs besides values. Compiled from a Patch off the audio thread.
pub struct Program;  impl Program { pub fn new(patch: &Patch) -> Self }
pub struct Engine { pub values: Values, /* plain, unmodulated; the caller writes them any time */ .. }
impl Engine {
    pub fn new(sample_rate: f64, max_block: usize) -> Self;
    #[must_use] pub fn set_program(&mut self, program: Arc<Program>) -> Arc<Program>;  // never frees
    pub fn note_on(&mut self, key: u8, velocity: f32);   pub fn note_off(&mut self, key: u8);
    pub fn choke(&mut self, key: u8);  pub fn all_notes_off(&mut self);  pub fn all_off(&mut self);
    pub fn pitch_bend(&mut self, -1..=1);  pub fn mod_wheel(&mut self, 0..=1);  pub fn pressure(&mut self, 0..=1);
    /// `beat` is the song position in beats at the next frame, None when the host has none or is
    /// stopped (then an internal clock runs on at `bpm`, restarted by the first note of a phrase).
    pub fn transport(&mut self, bpm: f64, beat: Option<f64>);
    pub fn process(&mut self, left: &mut [f32], right: &mut [f32]);   // overwrites
    pub fn telemetry(&self) -> Telemetry;   // Copy
    pub fn reset(&mut self);
}
pub struct Telemetry {
    pub sources: [f32; Source::COUNT],      // newest voice
    pub modulated: [f32; PARAMS],           // normalized positions after modulation (rings)
    pub lfo_phase: [f32; LFOS], pub wobble_step: u8, pub wobble_phase: f32, pub seq_step: u8,
    pub wobble_key: Option<u8>, pub voices: u8, pub peak: [f32; 2], pub squash_gain: [f32; 3],
    pub scope: [f32; 512],                  // the output, starting at a note cycle, for drawing
}
pub fn render(patch: &Patch, sample_rate: f64, notes: &[RenderNote], bpm: f64, seconds: f64) -> [Vec<f32>; 2];
pub fn resample(patch: &Patch) -> Patch;    // point 2 above; about 2 s of the held F1, one frame per cycle
pub fn factory_patches() -> &'static [Patch];
impl Patch { init(), to_json(), from_json(&[u8]) -> Result<..> (lenient), sanitize(), builder helpers }
```

- Control rate: every 32 frames at the host rate on a grid counted from the engine's own clock, so
  block sizes and event times change nothing; values ramp inside the grid step. Envelopes and
  LFOs that jump (square, one-shot) must land sharp but click-free: under 1 ms.
- Oscillator order: noise, sub, osc 3, 2, 1 (FM flows down; see `FM_SOURCES`). Voices at 2x, then
  half-band down, then the effects at the host rate.
- Mono: last-note priority with return to the held note; glide in pitch space with constant time.
  Note stealing and retriggers never click. A kick-tight bass note starts within 1 ms of its frame.
- Phase-locked: with Phase Random 0 %, the same MIDI gives bit-identical audio each time from a
  reset, and song-locked LFOs match wherever playback starts.
- Per-voice modulation for `per_voice()` parameters. Others use the newest voice's sources.
  Modulating LFO rate/phase/smooth and matrix chains (LFO 2 → LFO 1 rate) works: sources are
  evaluated in a fixed order, a source that comes later contributes last step's value.
- Changing LFO rate mid-cycle keeps the phase (no jumps); Song mode with a constant rate is locked
  to `beat / length`; with a modulated or wobble-key rate, phase runs on and re-locks smoothly
  when the rate settles on a value again.
- Rate keys: C6..B6 = 1/1, 1/2, 1/4., 1/4, 1/4T, 1/8., 1/8, 1/8T, 1/16, 1/16T, 1/32, 1/64. While one is held the
  wobble lane plays that speed with the current step's shape and range. They make no note.
- CPU target: a mono patch with 3 oscillators × 7 unison, 2 filters and 6 effects under 6 % of a core;
  silence costs ~0.
- `Telemetry` may be large: fill it at most ~100 times a second.

How it came out, where the above leaves room:

- Events, knobs and the song position count from the next grid line (at most 32 frames late).
  `process` takes blocks of any length. `Engine::is_idle()` says the engine sleeps (no voice, no
  tail): `process` then only clears. `reset` keeps program and values.
- Mono starts a new voice for every note, also when it returns to a held key, while the old one
  fades out over 3 ms; Legato slides the one voice. A phrase starts with a note while no other key
  is down.
- `RenderNote { beat, beats, key, velocity }`: times in beats; rate keys work in it too.
- Knobs, wheels and pressure glide with 4 ms; lists and switches step. Effects being switched, and
  a new effect order, fade over 4 ms.
- Everything else that switches under a sounding note (wavetable, route, FM source, sub shape, filter
  on/off and kind) crossfades over 4 ms, old and new side by side; a further change waits for the end
  of the fade. The input of a unit that comes on fades in as well, so its delay line holds no edge.
- `set_program` keeps the program before, and a waiting one, for such fades: what it returns is one
  it has no more use for, not always the last one played. A program can so be held for some calls.
- A lane step starts its wobble anew, also in phase after a rate key was let go; the smooth
  re-lock is for changes of rate inside a step. Players start over when the engine wakes.
- A new Rate of the Steps leaves the current step on until the next edge of the new grid, and goes
  on from there at the place the song position gives.
- A centered connection rests on the knob while Rise or a Wobble Depth below 100 % holds its
  source back.
- "Rate Shift" moves the lane's speeds by whole entries of the list, keeping the phase like a rate
  key; a held rate key plays its own speed. "Sub Owns Lows" drops what the effects bus has under the
  split. A distortion's "Low Cut" is in its wet path only; 20 Hz is off. The clip has a second, gentle
  stage after the way back down, so its ceiling (3 dB lower at 100 %) holds.
- After `all_off` notes come up again over 4 ms from silence.
- LFO Smooth is the average of the curve around the phase (no lag, no state, so it stays locked).
- Over "Open" and "Closed" steps a rate key wobbles as a sine, or it would do nothing.
- The clean bus passes a split of its own: its low end adds up with the rest as without a split.
- The pump closes in the 3 ms before the beat.
- `curve::bend`, `Curve::eval`, `WobbleStep::eval` are what the engine plays: draw with them.
  `program::table(&TableRef)` gives the playable table; user tables are compiled once and shared.
- Levels: a source at Level x plays at 0.7·x² of full scale; "Both" sends 0.7 to each filter.

### Added in round five, all off in the older presets

- **Quality** ("Master Quality", Classic or Clean). Clean keeps drives, warps, driven filters and FM from folding: what is no
  harmonic of the note stays 80 dB or more under it in the tests, for more than twice the work. It also takes the lows
  out of the sides after the clip.
- **Ready-made lanes** (`lanes.rs`): the parameter "Wobble Lane" plays one of 15 patterns in place of the patch's own, and
  may be switched while notes sound.
- **Squash**: Catch hears 3 ms ahead for the spike at the start of a note, and makes the plugin that much late; Release Tilt
  keeps the top down.
- **Bands**: each distortion can be told to work on the low middle, the middle or the highs only.
- **Filters** Zap (all-passes that turn every pulse into a chirp) and Notch row. **Tables**: six more, in the group Clean.
- **Presets**: 24 in the groups Neuro Clean, Growl Clean and Melodic Clean, behind the older ones. `tests/unchanged.rs` holds
  the older ones as they were.

### Patch file

JSON, `"format": "dsds.growl", "version": 1`; values by parameter key (missing = default, unknown
ignored), user tables as base64 of 16-bit samples (own small encoder). A broken field falls back to
its default; only a wrong `format` is an error. Extension `.growl`.

## The plugin

Same structure as `plugins/glitch` and `plugins/pads` (read them). Every parameter of
`params::table()` is a CLAP parameter with its id, name and key; the `module` path groups them
("Osc 1", "Filter 2", "Effects/Delay") through an additional optional field in plugin-kit. Notes via CLAP and
MIDI (pitch wheel, CC 1, channel pressure, CC 64 sustain, CC 120/123) and `clap.note-expression`
tuning/pressure if clack offers it. Note names for the rate keys. Undo/redo, preset browser
(factory by category + user folder `~/.local/share/dsds/growl/`), save, init, randomize-with-taste,
resample, wavetable import by file drop.
