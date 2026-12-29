//! The engine: notes, voices, pads, output buses, the room and the main bus.
//!
//! ```text
//! note_on ─ velocity curve ─ cut groups, mono ─ layer choice ─ one voice per layer (after its delay)
//!
//! voices of a pad ─ sum ─ drive ─ tilt ─ level · pan · trims ─┬─▶ its output bus
//!                                                             └─ × send ─▶ room
//! main bus = pads on output 1 + room · Controls::room ─ glue ─ grit ─ clip ─ (+ audition) ─ × volume
//! ```
//!
//! Other buses carry their pads' sums untouched. Pads without sounding voices cost nothing, and
//! with nothing sounding and the room's tail over the engine only clears what it wrote last.
//!
//! Note events change the voices at once; the sound starts at the beginning of the next
//! [`Engine::process`] call, so the plugin shell splits its blocks at events.
//!
//! Nothing in [`Engine::process`], the note calls or [`Engine::set_kit`] allocates, locks or
//! frees memory.

use crate::glue::Glue;
use crate::grit::Grit;
use crate::kits::factory_kit;
use crate::kit::{lp, pp, Kit, Layer, Source, BANK_PADS, LAYERS, LAYER_SPECS, OUTPUTS, PADS, PAD_PARAMS, PAD_SPECS};
use crate::room::RoomParams;
use crate::rooms::Rooms;
use crate::tools::{db, finite_or_zero, pan_gains, Clip, Clipper, Drive, Rng, Saturator};
use crate::voice::{Start, Trim, Variation, Voice};
use dsp_kit::filter::{one_pole_coef, OnePole};
use crate::interp::Interp;
use crate::macros::MACROS;
use drum_synth::Family;
use sample_kit::SampleData;
use std::sync::Arc;

/// Voices playing at once; a hit beyond this steals the quietest (then oldest) one.
pub const VOICES: usize = 64;
/// Extra voice slots where stolen and cut voices fade out while their replacements play.
const SPARE: usize = 16;
const POOL: usize = VOICES + SPARE;
/// Fade of a voice cut by a choke group, by a new hit on a mono pad, stolen, or by `all_off`.
const CHOKE_TIME: f64 = 0.008;
const MONO_TIME: f64 = 0.005;
const STEAL_TIME: f64 = 0.003;
const ALL_OFF_TIME: f64 = 0.010;
/// Hits of one played drum that ring over each other. A model of a cymbal is dear, and what a ride
/// still says of the seventh hit back is lost in the six after it; it leaves slowly all the same.
/// The synthesized ones cost next to nothing and are not counted.
const PLAYED_RINGING: usize = 6;
const PLAYED_FADE: f64 = 0.25;
/// Humanize at 1: level and pitch spread of a hit, and how late it can come.
const HUMANIZE_DB: f32 = 1.5;
const HUMANIZE_SEMITONES: f32 = 0.1;
const HUMANIZE_MS: f32 = 3.0;
/// Velocity curve: the velocity is raised to `VEL_CURVE_BASE ^ vel_curve`.
const VEL_CURVE_BASE: f32 = 3.0;
/// Tilt EQ: pivot and the gain at each end at full tone.
const TILT_HZ: f64 = 700.0;
const TILT_DB: f32 = 6.0;
/// The tilt's filter rests while the tone is flat. When an edit tilts a pad that is playing,
/// the filter first follows the signal this long (about 13 time constants), the pad still
/// flat, and only then the tone glides in: no step from a filter starting cold.
const TILT_WARM: f64 = 0.003;
/// Time constant of pad level, pan, send and tone changes, and of the volume and room level.
const PAD_GAIN_TIME: f64 = 0.005;
/// How long a pad's processing runs on after its last voice, for its filters to settle.
const PAD_RING: f64 = 0.005;
/// Fade of an audition that is replaced or stopped.
const AUDITION_FADE: f64 = 0.005;
/// Highest [`Controls::volume`] and [`PadTrim::level`].
pub const MAX_GAIN: f32 = 4.0;
/// Seeds of the random choices, restored by `reset`.
const PICK_SEED: u64 = 1;
const HUMAN_SEED: u64 = 2;

/// Host automation on top of the kit for one pad of bank A.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PadTrim {
    /// Linear gain, 0..=[`MAX_GAIN`].
    pub level: f32,
    /// Added to the pad's pan, -1..=1 (the sum is held to -1..=1).
    pub pan: f32,
    /// Semitones added to the pad's tune, -24..=24. Synth layers take it at the hit; sample
    /// layers follow it while they ring.
    pub tune: f32,
    /// Scales the pad's decay, 0.1..=4.
    pub decay: f32,
    /// The output it goes to, 1 to [`OUTPUTS`], whatever the kit says; 0 leaves that to the kit.
    pub output: u8,
}

impl Default for PadTrim {
    fn default() -> Self {
        Self { level: 1.0, pan: 0.0, tune: 0.0, decay: 1.0, output: 0 }
    }
}

impl PadTrim {
    /// The same trim with every value in range; NaN becomes the default.
    pub fn clamped(&self) -> Self {
        let d = Self::default();
        Self {
            level: fit(self.level, 0.0, MAX_GAIN, d.level),
            pan: fit(self.pan, -1.0, 1.0, d.pan),
            tune: fit(self.tune, -24.0, 24.0, d.tune),
            decay: fit(self.decay, 0.1, 4.0, d.decay),
            output: self.output.min(OUTPUTS as u8),
        }
    }
}

/// Master controls, all automatable by the host. Plain values; anything out of range is clamped
/// (see [`Controls::clamped`]). Set [`Engine::controls`] before `process`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Controls {
    /// Linear gain of the main output, 0..=[`MAX_GAIN`].
    pub volume: f32,
    /// 0..=1: level of the room returned to the main output.
    pub room: f32,
    /// 0..=1: from a booth to a large hall.
    pub room_size: f32,
    /// Seconds for the room's tail to fall by 60 dB, 0.1..=4.
    pub room_decay: f32,
    /// 0..=1: how much faster the top of the tail dies away.
    pub room_damp: f32,
    /// 0..=1: bus compression on the main output.
    pub glue: f32,
    /// 0..=1: how hot the main output goes onto tape: a hump in the lows, rounder peaks, less top.
    /// At 0 there is no tape.
    pub grit: f32,
    /// 0..=1: soft-clip drive on the main output.
    pub clip: f32,
    /// 0..=1: how much each hit varies: every layer comes 0..3 ms late, synth layers vary as
    /// their model does, sample layers by up to ±1.5 dB and ±10 cents. A club kick never does either.
    pub humanize: f32,
    /// Pads of bank A.
    pub trims: [PadTrim; BANK_PADS],
    /// -1..=1 each: what is inside the synthesized drums of bank A, see [`crate::MACRO_NAMES`].
    pub macros: [f32; MACROS],
}

impl Default for Controls {
    fn default() -> Self {
        Self {
            volume: 1.0,
            room: 0.2,
            room_size: 0.4,
            room_decay: 0.8,
            room_damp: 0.5,
            glue: 0.0,
            grit: 0.0,
            clip: 0.0,
            humanize: 0.0,
            trims: [PadTrim::default(); BANK_PADS],
            macros: [0.0; MACROS],
        }
    }
}

impl Controls {
    /// The same controls with every value brought into its range; NaN becomes the default.
    pub fn clamped(&self) -> Self {
        let d = Self::default();
        Self {
            volume: fit(self.volume, 0.0, MAX_GAIN, d.volume),
            room: fit(self.room, 0.0, 1.0, d.room),
            room_size: fit(self.room_size, 0.0, 1.0, d.room_size),
            room_decay: fit(self.room_decay, 0.1, 4.0, d.room_decay),
            room_damp: fit(self.room_damp, 0.0, 1.0, d.room_damp),
            glue: fit(self.glue, 0.0, 1.0, d.glue),
            grit: fit(self.grit, 0.0, 1.0, d.grit),
            clip: fit(self.clip, 0.0, 1.0, d.clip),
            humanize: fit(self.humanize, 0.0, 1.0, d.humanize),
            trims: self.trims.map(|t| t.clamped()),
            macros: self.macros.map(|m| fit(m, -1.0, 1.0, 0.0)),
        }
    }
}

fn fit(v: f32, lo: f32, hi: f32, default: f32) -> f32 {
    if v.is_nan() {
        default
    } else {
        v.clamp(lo, hi)
    }
}

/// A snapshot for meters and lights, updated at the end of each `process` call.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Telemetry {
    /// Peak level of each pad's output in the last block, 0..=1.
    pub pads: [f32; PADS],
    /// Voices sounding, including those fading out after a cut or a steal (so up to
    /// [`VOICES`] + 16 for a moment).
    pub voices: usize,
    /// Peak of the main output in the last block, left and right.
    pub peak: [f32; 2],
    /// Most gain reduction of the glue in the last block, in dB (0 or more), before its make-up.
    pub glue_reduction: f32,
}

impl Default for Telemetry {
    fn default() -> Self {
        Self { pads: [0.0; PADS], voices: 0, peak: [0.0; 2], glue_reduction: 0.0 }
    }
}

/// What the engine keeps of each pad between blocks.
struct PadState {
    /// The kit's values, sanitised.
    values: [f32; PAD_PARAMS],
    /// Voice slots playing this pad.
    voices: u128,
    /// Frames left of processing after the last voice ended.
    ring: usize,
    gain: [f32; 2],
    send: f32,
    tilt: [f32; 2],
    /// The smoothed values start at their targets on the pad's next block.
    fresh: bool,
    saturator: Saturator,
    tilt_low: [OnePole; 2],
    /// The tilt is flat and its filter idle (not following the signal).
    tilt_idle: bool,
    /// Frames left for the filter to follow the signal before the tilt may move from flat.
    tilt_warm: usize,
    /// Last layer played in round-robin and random modes.
    last_round: Option<usize>,
    last_random: Option<usize>,
}

impl PadState {
    fn new() -> Self {
        Self {
            values: PAD_SPECS.map(|s| s.default),
            voices: 0,
            ring: 0,
            gain: [1.0; 2],
            send: 0.0,
            tilt: [1.0; 2],
            fresh: true,
            saturator: Saturator::default(),
            tilt_low: [OnePole::default(); 2],
            tilt_idle: true,
            tilt_warm: 0,
            last_round: None,
            last_random: None,
        }
    }

    /// Back to rest once its voices are over.
    fn rest(&mut self) {
        self.ring = 0;
        self.fresh = true;
        self.saturator.reset();
        for f in &mut self.tilt_low {
            f.reset();
        }
        self.tilt_idle = true;
        self.tilt_warm = 0;
    }
}

/// A file being previewed.
struct Audition {
    data: Arc<SampleData>,
    pos: f64,
    speed: f64,
    level: usize,
}

impl Audition {
    /// The next frame; None once the file is over.
    fn next(&mut self, interp: &Interp) -> Option<[f32; 2]> {
        let channels = self.data.channels();
        let frames = self.data.frames();
        if self.pos >= frames as f64 {
            return None;
        }
        let frame = if self.speed == 1.0 {
            let i = self.pos as usize;
            let l = channels[0][i];
            [l, channels.get(1).map_or(l, |c| c[i])]
        } else {
            interp.read(channels, self.pos, self.level)
        };
        self.pos += self.speed;
        Some(frame)
    }
}

pub struct Engine {
    /// Set before each `process` call.
    pub controls: Controls,
    sample_rate: f64,
    max_block: usize,
    kit: Arc<Kit>,
    pads: Vec<PadState>,
    voices: Vec<Voice>,
    interp: Interp,
    /// Per output: left and right, `max_block` frames each.
    buses: Vec<[Vec<f32>; 2]>,
    /// Whether each bus was written this block, and how many frames to clear before the next.
    written: [bool; OUTPUTS],
    dirty: [usize; OUTPUTS],
    rendered: usize,
    pad_sum: [Vec<f32>; 2],
    send: [Vec<f32>; 2],
    wet: [Vec<f32>; 2],
    room: Rooms,
    room_gain: f32,
    glue: Glue,
    grit: Grit,
    clipper: Clipper,
    volume: f32,
    audition: Option<Audition>,
    /// The faded end of a replaced audition, and how much of it is left to play.
    audition_tail: [Vec<f32>; 2],
    audition_tail_len: usize,
    audition_tail_pos: usize,
    pick: Rng,
    human: Rng,
    stamp: u64,
    tilt_coef: f32,
    tilt_warm: usize,
    pad_gain_coef: f32,
    pad_ring: usize,
    telemetry: Telemetry,
}

impl Engine {
    /// Allocates everything; nothing after this allocates. Starts with the factory kit.
    /// `max_block` is the most frames a `process` call renders.
    pub fn new(sample_rate: f64, max_block: usize) -> Self {
        let sr = if sample_rate.is_finite() && sample_rate >= 1000.0 { sample_rate } else { 48_000.0 };
        let max_block = max_block.max(1);
        let buffer = || [vec![0.0f32; max_block], vec![0.0f32; max_block]];
        let tail = (AUDITION_FADE * sr).ceil() as usize;
        Self {
            controls: Controls::default(),
            sample_rate: sr,
            max_block,
            kit: Arc::new(factory_kit()),
            pads: (0..PADS).map(|_| PadState::new()).collect(),
            voices: (0..POOL).map(|_| Voice::new(sr)).collect(),
            interp: Interp::new(),
            buses: (0..OUTPUTS).map(|_| buffer()).collect(),
            written: [false; OUTPUTS],
            dirty: [0; OUTPUTS],
            rendered: 0,
            pad_sum: buffer(),
            send: buffer(),
            wet: buffer(),
            room: Rooms::new(sr, max_block),
            room_gain: 0.0,
            glue: Glue::new(sr),
            grit: Grit::new(sr),
            clipper: Clipper::default(),
            volume: 1.0,
            audition: None,
            audition_tail: [vec![0.0; tail], vec![0.0; tail]],
            audition_tail_len: 0,
            audition_tail_pos: 0,
            pick: Rng::new(PICK_SEED),
            human: Rng::new(HUMAN_SEED),
            stamp: 0,
            tilt_coef: one_pole_coef(TILT_HZ, sr),
            tilt_warm: (TILT_WARM * sr).ceil() as usize,
            pad_gain_coef: dsp_kit::smooth::coef(PAD_GAIN_TIME, sr) as f32,
            pad_ring: (PAD_RING * sr).round() as usize,
            telemetry: Telemetry::default(),
        }
        .with_kit_values()
    }

    fn with_kit_values(mut self) -> Self {
        self.load_pad_values();
        self
    }

    pub fn sample_rate(&self) -> f64 {
        self.sample_rate
    }

    pub fn max_block(&self) -> usize {
        self.max_block
    }

    pub fn kit(&self) -> &Arc<Kit> {
        &self.kit
    }

    pub fn telemetry(&self) -> Telemetry {
        self.telemetry
    }

    /// Plays `kit` from now on and returns the previous one, for the caller to drop off the
    /// audio thread (always `Some`).
    ///
    /// Sounding voices keep what they play. A voice whose pad and layer slot still holds the
    /// same kind of source (the same drum model, or the same sample data) takes on the new
    /// parameter values, so a knob turned while a cymbal rings is heard on it; a muted layer's
    /// voices fade out; a voice whose slot changed just plays out.
    ///
    /// # Samples must never be freed here
    ///
    /// The engine clones the `Arc<SampleData>` of a kit or an audition into its voices and drops
    /// those clones whenever they end, at times the caller cannot see (a sample's last frame, a
    /// choke, a filter's ring-out starting, an audition reaching its end, an empty file passed
    /// to [`Engine::audition`]). So the caller keeps a registry of every sample it has ever put
    /// in a kit or passed to `audition`, and drops one, off the audio thread, only once
    /// [`Arc::strong_count`] is 1: the engine can only clone a sample from a copy it already
    /// holds, so once it holds none it never will again, and the count cannot rise behind the
    /// caller's back.
    #[must_use = "the previous kit must be dropped off the audio thread"]
    pub fn set_kit(&mut self, kit: Arc<Kit>) -> Option<Arc<Kit>> {
        let old = std::mem::replace(&mut self.kit, kit);
        self.load_pad_values();
        for v in self.voices.iter_mut().filter(|v| v.active) {
            let Some(layer) = &self.kit.pads[v.pad].layers[v.layer] else { continue };
            if !v.plays(&layer.source) {
                continue;
            }
            if layer.mute {
                v.fade(CHOKE_TIME);
            } else {
                v.update(&layer_values(layer), &self.pads[v.pad].values);
            }
        }
        Some(old)
    }

    fn load_pad_values(&mut self) {
        self.room.choose(self.kit.room);
        for (state, pad) in self.pads.iter_mut().zip(&self.kit.pads) {
            state.values = std::array::from_fn(|i| PAD_SPECS[i].sanitize(pad.values[i]));
        }
    }

    /// Previews a file on the main output (after the glue and clip, before the volume), from its
    /// start at its own pitch; `None` (or an empty file) stops. Returns the previous file, if
    /// one was still playing; a replaced or stopped file fades out over 5 ms. The caller keeps
    /// every file it passes here in its registry, as explained at [`Engine::set_kit`]: the
    /// engine may drop its copy at any time (when the file ends), and drops an empty file at
    /// once.
    #[must_use = "the previous file must be dropped off the audio thread"]
    pub fn audition(&mut self, sample: Option<Arc<SampleData>>) -> Option<Arc<SampleData>> {
        let previous = self.audition.take();
        if let Some(mut old) = previous.as_ref().map(|a| Audition { data: Arc::clone(&a.data), pos: a.pos, speed: a.speed, level: a.level }) {
            // Its next few ms, faded, play on after it is handed back.
            let len = self.audition_tail[0].len();
            let mut written = 0;
            for i in 0..len {
                let Some([l, r]) = old.next(&self.interp) else { break };
                let fade = 1.0 - (i + 1) as f32 / (len + 1) as f32;
                self.audition_tail[0][i] = l * fade;
                self.audition_tail[1][i] = r * fade;
                written = i + 1;
            }
            self.audition_tail_len = written;
            self.audition_tail_pos = 0;
        }
        self.audition = sample.filter(|s| s.frames() > 0).map(|data| {
            let speed = data.sample_rate() / self.sample_rate;
            Audition { data, pos: 0.0, speed, level: Interp::level(speed) }
        });
        previous.map(|a| a.data)
    }

    // ---- notes --------------------------------------------------------------------------------

    /// Hits `pad` (0..64) at `velocity` (0..=1; 0, NaN or a pad out of range do nothing). Its
    /// linked pad, if any, is hit too.
    pub fn note_on(&mut self, pad: usize, velocity: f32) {
        if pad >= PADS || !(velocity > 0.0) {
            return;
        }
        let velocity = velocity.min(1.0);
        let variation = self.variation();
        // The voices of this hit start from here on: neither pad's cut silences them.
        let hit = self.stamp + 1;
        self.trigger(pad, velocity, &variation, hit);
        if let Some(link) = self.link(pad) {
            self.trigger(link, velocity, &variation, hit);
        }
    }

    /// Releases `pad` and its linked pad: gated sample layers fade out over their release.
    pub fn note_off(&mut self, pad: usize) {
        if pad >= PADS {
            return;
        }
        let link = self.link(pad);
        for v in self.voices.iter_mut().filter(|v| v.active) {
            if v.pad == pad || Some(v.pad) == link {
                v.release();
            }
        }
    }

    /// Stops `pad` and its linked pad now, whatever their layers: every voice fades out over a
    /// choke's few milliseconds (a hand on the cymbal). The room rings on.
    pub fn choke_pad(&mut self, pad: usize) {
        if pad >= PADS {
            return;
        }
        let link = self.link(pad);
        for v in self.voices.iter_mut().filter(|v| v.active) {
            if v.pad == pad || Some(v.pad) == link {
                v.release();
                v.fade(CHOKE_TIME);
            }
        }
    }

    /// Releases every gated layer and fades every voice out quickly. The room rings on.
    pub fn all_off(&mut self) {
        for v in self.voices.iter_mut().filter(|v| v.active) {
            v.release();
            v.fade(ALL_OFF_TIME);
        }
    }

    /// Silences everything at once (voices, room, audition) and forgets the random choices, so
    /// what follows plays as from a fresh engine.
    pub fn reset(&mut self) {
        for v in &mut self.voices {
            v.stop();
        }
        for state in &mut self.pads {
            state.voices = 0;
            state.rest();
            state.last_round = None;
            state.last_random = None;
        }
        for (bus, dirty) in self.buses.iter_mut().zip(&mut self.dirty) {
            bus[0][..*dirty].fill(0.0);
            bus[1][..*dirty].fill(0.0);
            *dirty = 0;
        }
        self.written = [false; OUTPUTS];
        self.rendered = 0;
        self.room.clear();
        self.room_gain = 0.0;
        self.glue.reset();
        self.grit.reset();
        self.clipper.reset();
        self.volume = self.controls.clamped().volume;
        self.audition = None;
        self.audition_tail_len = 0;
        self.audition_tail_pos = 0;
        self.pick = Rng::new(PICK_SEED);
        self.human = Rng::new(HUMAN_SEED);
        self.stamp = 0;
        self.telemetry = Telemetry::default();
    }

    /// The pad `pad` links to, if any (never itself).
    fn link(&self, pad: usize) -> Option<usize> {
        let link = self.pads[pad].values[pp::LINK] as usize;
        (link != 0 && link - 1 != pad && link <= PADS).then(|| link - 1)
    }

    /// How the next hit varies, from the humanize amount.
    fn variation(&mut self) -> (Variation, f32) {
        let h = fit(self.controls.humanize, 0.0, 1.0, 0.0);
        if h == 0.0 {
            return (Variation::default(), 0.0);
        }
        let r = &mut self.human;
        let variation = Variation {
            gain: db(HUMANIZE_DB * h * r.bipolar()),
            semitones: HUMANIZE_SEMITONES * h * r.bipolar(),
            vary: h,
            seed: r.next_u32(),
        };
        (variation, HUMANIZE_MS * h * r.unit())
    }

    /// Plays one pad (not its link). Voices stamped `hit` or later belong to the same hit and
    /// are not cut.
    fn trigger(&mut self, pad: usize, velocity: f32, &(variation, offset_ms): &(Variation, f32), hit: u64) {
        let values = self.pads[pad].values;
        let curve = values[pp::VEL_CURVE];
        let velocity = if curve == 0.0 { velocity } else { velocity.powf(VEL_CURVE_BASE.powf(curve)).clamp(0.0, 1.0) };
        let midi = (velocity * 127.0).round().clamp(1.0, 127.0);

        // Cut groups and mono: fade what this hit silences, before it starts.
        let cut = values[pp::CUT];
        let mono = values[pp::VOICES] == 0.0;
        for v in self.voices.iter_mut().filter(|v| v.active && !v.fading && v.stamp < hit) {
            if mono && v.pad == pad {
                v.fade(MONO_TIME);
            } else if cut != 0.0 && self.pads[v.pad].values[pp::CUT_BY] == cut {
                v.fade(CHOKE_TIME);
            }
        }

        // Which layers play.
        let kit = Arc::clone(&self.kit);
        let layers = &kit.pads[pad].layers;
        let mut matching = [0usize; LAYERS];
        let mut count = 0;
        for (i, layer) in layers.iter().enumerate() {
            let Some(layer) = layer else { continue };
            let lo = LAYER_SPECS[lp::VEL_LO].sanitize(layer.values[lp::VEL_LO]);
            let hi = LAYER_SPECS[lp::VEL_HI].sanitize(layer.values[lp::VEL_HI]);
            if !layer.mute && (lo.min(hi)..=lo.max(hi)).contains(&midi) {
                matching[count] = i;
                count += 1;
            }
        }
        let state = &mut self.pads[pad];
        let chosen: &[usize] = match (values[pp::MODE] as usize, count) {
            (_, 0) => &[],
            (1, _) => {
                // The next matching layer after the last one played.
                let next = state.last_round.and_then(|last| matching[..count].iter().position(|&i| i > last)).unwrap_or(0);
                state.last_round = Some(matching[next]);
                std::slice::from_ref(&matching[next])
            }
            (2, 1) => {
                state.last_random = Some(matching[0]);
                &matching[..1]
            }
            (2, _) => {
                // Never the same layer twice in a row.
                let skip = state.last_random.and_then(|last| matching[..count].iter().position(|&i| i == last));
                let mut k = self.pick.below(count - usize::from(skip.is_some()));
                if skip.is_some_and(|s| k >= s) {
                    k += 1;
                }
                state.last_random = Some(matching[k]);
                std::slice::from_ref(&matching[k])
            }
            _ => &matching[..count],
        };
        let trim = self.trim(pad);
        let macros = if pad < BANK_PADS { self.controls.macros.map(|m| fit(m, -1.0, 1.0, 0.0)) } else { [0.0; MACROS] };
        for &i in chosen {
            let Some(layer) = &layers[i] else { continue };
            // A sample still loading (or an empty slice) plays nothing: it must not take a slot.
            if !layer.source.is_synth() && layer.source.frames().is_none() {
                continue;
            }
            if matches!(&layer.source, Source::Synth(s) if s.model.family() == Family::Played) {
                self.thin_out(pad, i);
            }
            let values = layer_values(layer);
            // A drum whose hits are all the same also comes on time.
            let exact = matches!(&layer.source, Source::Synth(s) if s.model.is_exact());
            let (variation, offset_ms) = if exact { (Variation::default(), 0.0) } else { (variation, offset_ms) };
            let delay_ms = values[lp::DELAY] + offset_ms;
            let wait = (f64::from(delay_ms) * 1e-3 * self.sample_rate).round() as u32;
            self.stamp += 1;
            let start = Start {
                pad,
                layer: i,
                source: &layer.source,
                values,
                pad_values: self.pads[pad].values,
                velocity,
                variation,
                wait,
                stamp: self.stamp,
                trim,
                macros: &macros,
            };
            let slot = self.free_slot();
            let previous = self.voices[slot].pad;
            self.pads[previous].voices &= !(1u128 << slot);
            if self.voices[slot].start(&start) {
                self.pads[pad].voices |= 1u128 << slot;
            }
        }
    }

    fn trim(&self, pad: usize) -> Trim {
        let t = if pad < BANK_PADS { self.controls.trims[pad].clamped() } else { PadTrim::default() };
        Trim { tune: t.tune, decay: t.decay }
    }

    /// Lets the oldest hit of a played drum go when [`PLAYED_RINGING`] of them sound.
    fn thin_out(&mut self, pad: usize, layer: usize) {
        let ringing = |v: &&mut Voice| v.active && !v.fading && v.pad == pad && v.layer == layer;
        if self.voices.iter_mut().filter(ringing).count() >= PLAYED_RINGING {
            if let Some(v) = self.voices.iter_mut().filter(ringing).min_by_key(|v| v.stamp) {
                v.fade(PLAYED_FADE);
            }
        }
    }

    /// A slot for a new voice: a free one while fewer than [`VOICES`] play, after stealing one
    /// otherwise.
    fn free_slot(&mut self) -> usize {
        let playing = self.voices.iter().filter(|v| v.active && !v.fading).count();
        if playing >= VOICES {
            // The quietest voice, the oldest of equals; those yet to sound last.
            let victim = self
                .voices
                .iter()
                .enumerate()
                .filter(|(_, v)| v.active && !v.fading)
                .min_by(|(_, a), (_, b)| {
                    (a.loudness(), a.stamp).partial_cmp(&(b.loudness(), b.stamp)).unwrap_or(std::cmp::Ordering::Equal)
                })
                .map(|(k, _)| k);
            if let Some(k) = victim {
                self.voices[k].fade(STEAL_TIME);
            }
        }
        if let Some(k) = self.voices.iter().position(|v| !v.active) {
            return k;
        }
        // Every slot busy: end the quietest of those fading out.
        let k = self
            .voices
            .iter()
            .enumerate()
            .min_by(|(_, a), (_, b)| {
                (!a.fading, a.loudness(), a.stamp)
                    .partial_cmp(&(!b.fading, b.loudness(), b.stamp))
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
            .map_or(0, |(k, _)| k);
        self.voices[k].stop();
        k
    }

    // ---- audio --------------------------------------------------------------------------------

    /// Renders `frames` (at most `max_block`; more are not rendered) into the buses. Read them
    /// with [`Engine::bus`]. `frames == 0` does nothing at all.
    pub fn process(&mut self, frames: usize) {
        if frames == 0 {
            return;
        }
        let n = frames.min(self.max_block);
        let c = self.controls.clamped();
        for (b, bus) in self.buses.iter_mut().enumerate() {
            let d = std::mem::take(&mut self.dirty[b]);
            bus[0][..d].fill(0.0);
            bus[1][..d].fill(0.0);
        }
        self.written = [false; OUTPUTS];
        self.rendered = n;
        self.telemetry.pads = [0.0; PADS];

        let feed_room = c.room > 0.0 || self.room_gain > 0.0;
        let sent = self.render_pads(n, &c, feed_room);
        self.render_room(n, &c, feed_room, sent);
        self.render_main(n, &c);
        self.telemetry.voices = self.voices.iter().filter(|v| v.active).count();
    }

    /// Every pad with voices, into its bus and the room's send. Returns whether anything was sent.
    fn render_pads(&mut self, n: usize, c: &Controls, feed_room: bool) -> bool {
        let Self {
            pads,
            voices,
            interp,
            buses,
            written,
            dirty,
            pad_sum,
            send,
            telemetry,
            pad_gain_coef,
            tilt_coef,
            tilt_warm,
            pad_ring,
            ..
        } = self;
        let mut sent = false;
        let frames = n;
        for (p, state) in pads.iter_mut().enumerate() {
            if state.voices == 0 && state.ring == 0 {
                continue;
            }
            let trim = if p < BANK_PADS { c.trims[p] } else { PadTrim::default() };
            let voice_trim = Trim { tune: trim.tune, decay: trim.decay };
            let [sum_l, sum_r] = &mut *pad_sum;
            let (sum_l, sum_r) = (&mut sum_l[..n], &mut sum_r[..n]);
            sum_l.fill(0.0);
            sum_r.fill(0.0);
            let mut mask = state.voices;
            // Where the last voice ended: the processing runs on from there for a fixed number
            // of frames, so where it stops does not depend on the block size.
            let mut covered = 0;
            while mask != 0 {
                let k = mask.trailing_zeros() as usize;
                mask &= mask - 1;
                let v = &mut voices[k];
                covered = covered.max(v.render([&mut *sum_l, &mut *sum_r], interp, &voice_trim));
                if !v.active {
                    state.voices &= !(1u128 << k);
                }
            }
            let n = if state.voices != 0 {
                state.ring = *pad_ring;
                n
            } else {
                let from = if covered > 0 { (covered, *pad_ring) } else { (0, state.ring) };
                let end = n.min(from.0 + from.1);
                state.ring = from.1 - (end - from.0);
                end
            };

            // The pad's processing.
            let pv = state.values;
            let out = if trim.output > 0 { usize::from(trim.output) } else { pv[pp::OUTPUT] as usize }.clamp(1, OUTPUTS) - 1;
            let level = db(pv[pp::LEVEL]) * trim.level;
            let [pan_l, pan_r] = pan_gains((pv[pp::PAN] + trim.pan).clamp(-1.0, 1.0));
            let gain = [level * pan_l, level * pan_r];
            let send_gain = if feed_room && out == 0 { pv[pp::SEND] } else { 0.0 };
            let tone = pv[pp::TONE];
            let tilt = [db(-TILT_DB * tone), db(TILT_DB * tone)];
            if state.fresh {
                state.fresh = false;
                state.gain = gain;
                state.send = send_gain;
                state.tilt = tilt;
            }
            let drive = Drive::new(pv[pp::DRIVE]);
            let k = *pad_gain_coef;
            let tilt_coef = *tilt_coef;
            let sending = send_gain > 0.0 || state.send > 0.0;
            let [bus_l, bus_r] = &mut buses[out];
            let [send_l, send_r] = &mut *send;
            if sending && !sent {
                send_l[..frames].fill(0.0);
                send_r[..frames].fill(0.0);
                sent = true;
            }
            // Stage by stage over the block, each only where it does something; every frame
            // goes through the same operations as it would one frame at a time.
            if let Some(d) = &drive {
                for (l, r) in sum_l[..n].iter_mut().zip(sum_r[..n].iter_mut()) {
                    *l = state.saturator.tick(0, *l, d);
                    *r = state.saturator.tick(1, *r, d);
                }
            }
            const FLAT: [f32; 2] = [1.0, 1.0];
            if state.tilt == FLAT && tilt == FLAT {
                // Flat: nothing to do, and its filter rests.
                state.tilt_idle = true;
                state.tilt_warm = 0;
            } else {
                if state.tilt_idle {
                    state.tilt_idle = false;
                    for f in &mut state.tilt_low {
                        f.reset();
                    }
                    // A pad that starts tilted starts with its filter at rest on silence, as
                    // it should be; one that was flat while it played must warm it up first.
                    if state.tilt != tilt {
                        state.tilt_warm = *tilt_warm;
                    }
                }
                for (l, r) in sum_l[..n].iter_mut().zip(sum_r[..n].iter_mut()) {
                    if state.tilt_warm > 0 {
                        state.tilt_warm -= 1;
                    } else if state.tilt != tilt {
                        for (g, t) in state.tilt.iter_mut().zip(tilt) {
                            *g = follow(*g, t, k);
                        }
                    }
                    for (ch, v) in [l, r].into_iter().enumerate() {
                        let low = state.tilt_low[ch].low(tilt_coef, *v);
                        if state.tilt != FLAT {
                            *v = low * state.tilt[0] + (*v - low) * state.tilt[1];
                        }
                    }
                }
                for f in &mut state.tilt_low {
                    f.flush();
                }
            }
            let mut peak = 0.0f32;
            if state.gain == gain && !sending {
                let [gl, gr] = gain;
                for (((l, r), bl), br) in sum_l[..n].iter().zip(&sum_r[..n]).zip(bus_l[..n].iter_mut()).zip(bus_r[..n].iter_mut()) {
                    let yl = safe(l * gl);
                    let yr = safe(r * gr);
                    *bl += yl;
                    *br += yr;
                    peak = peak.max(yl.abs()).max(yr.abs());
                }
            } else if state.gain == gain && state.send == send_gain {
                let ([gl, gr], s) = (gain, send_gain);
                for i in 0..n {
                    let yl = safe(sum_l[i] * gl);
                    let yr = safe(sum_r[i] * gr);
                    bus_l[i] += yl;
                    bus_r[i] += yr;
                    send_l[i] += yl * s;
                    send_r[i] += yr * s;
                    peak = peak.max(yl.abs()).max(yr.abs());
                }
            } else {
                for i in 0..n {
                    if state.gain != gain {
                        for (g, t) in state.gain.iter_mut().zip(gain) {
                            *g = follow(*g, t, k);
                        }
                    }
                    let yl = safe(sum_l[i] * state.gain[0]);
                    let yr = safe(sum_r[i] * state.gain[1]);
                    bus_l[i] += yl;
                    bus_r[i] += yr;
                    if sending {
                        state.send = follow(state.send, send_gain, k);
                        send_l[i] += yl * state.send;
                        send_r[i] += yr * state.send;
                    }
                    peak = peak.max(yl.abs()).max(yr.abs());
                }
            }
            written[out] = true;
            dirty[out] = dirty[out].max(n);
            telemetry.pads[p] = if peak.is_finite() { peak.min(1.0) } else { 0.0 };
            if state.voices == 0 && state.ring == 0 {
                state.rest();
            }
        }
        sent
    }

    /// The room on the send, added to the main bus.
    fn render_room(&mut self, n: usize, c: &Controls, feed_room: bool, sent: bool) {
        if !feed_room {
            if !self.room.idle() {
                self.room.clear();
            }
            self.room_gain = 0.0;
            return;
        }
        if !sent {
            if self.room.idle() {
                self.room_gain = c.room;
                return;
            }
            self.send[0][..n].fill(0.0);
            self.send[1][..n].fill(0.0);
        }
        if self.room.idle() {
            // Nothing rings that a jump in level would cut into.
            self.room_gain = c.room;
        }
        let params = RoomParams { size: c.room_size, decay: c.room_decay, damp: c.room_damp };
        let [send_l, send_r] = &self.send;
        let [wet_l, wet_r] = &mut self.wet;
        if !self.room.process([&send_l[..n], &send_r[..n]], [&mut wet_l[..n], &mut wet_r[..n]], &params) {
            self.room_gain = c.room;
            return;
        }
        let [main_l, main_r] = &mut self.buses[0];
        let coef = self.pad_gain_coef;
        let mut g = self.room_gain;
        for i in 0..n {
            g = follow(g, c.room, coef);
            main_l[i] += wet_l[i] * g;
            main_r[i] += wet_r[i] * g;
        }
        self.room_gain = g;
        self.written[0] = true;
        self.dirty[0] = n;
    }

    /// Glue, grit, clip, audition and volume on the main bus.
    ///
    /// The glue, the tape, the clipper and the volume glide carry state from frame to frame; when nothing
    /// was written they still go through the silent frames (or are already where silence would
    /// leave them), so the output does not depend on the block size.
    fn render_main(&mut self, n: usize, c: &Controls) {
        let clip = Clip::new(c.clip);
        if clip.is_none() {
            self.clipper.reset();
        }
        if !self.written[0] && (self.grit.rings() || (clip.is_some() && !self.clipper.at_rest())) {
            // What comes last still sounds: the bus is silent up to here, so pass that through.
            self.written[0] = true;
            self.dirty[0] = n;
        }
        let [main_l, main_r] = &mut self.buses[0];
        let (main_l, main_r) = (&mut main_l[..n], &mut main_r[..n]);
        if self.written[0] {
            self.glue.process(main_l, main_r, c.glue);
            self.grit.process(main_l, main_r, c.grit);
            if self.grit.rings() {
                // The tape goes on where the last pad ended within the block.
                self.dirty[0] = n;
            }
            if let Some(clip) = clip {
                for (l, r) in main_l.iter_mut().zip(main_r.iter_mut()) {
                    *l = self.clipper.tick(0, *l, &clip);
                    *r = self.clipper.tick(1, *r, &clip);
                }
            }
        } else {
            self.glue.rest(n, c.glue);
            self.grit.rest();
        }

        if self.audition.is_some() || self.audition_tail_pos < self.audition_tail_len {
            for i in 0..n {
                if self.audition_tail_pos < self.audition_tail_len {
                    main_l[i] += self.audition_tail[0][self.audition_tail_pos];
                    main_r[i] += self.audition_tail[1][self.audition_tail_pos];
                    self.audition_tail_pos += 1;
                }
                if let Some(a) = &mut self.audition {
                    match a.next(&self.interp) {
                        Some([l, r]) => {
                            main_l[i] += l;
                            main_r[i] += r;
                        }
                        // Over: the caller still holds the file, so this only counts down.
                        None => self.audition = None,
                    }
                }
            }
            self.written[0] = true;
            self.dirty[0] = n;
        }

        let coef = self.pad_gain_coef;
        let mut g = self.volume;
        if !self.written[0] {
            for _ in 0..n {
                if g == c.volume {
                    break;
                }
                g = follow(g, c.volume, coef);
            }
        } else if !(g == 1.0 && c.volume == 1.0) {
            for (l, r) in main_l.iter_mut().zip(main_r.iter_mut()) {
                g = follow(g, c.volume, coef);
                *l *= g;
                *r *= g;
            }
        }
        self.volume = g;

        let mut peak = [0.0f32; 2];
        if self.written[0] {
            for (l, r) in main_l.iter_mut().zip(main_r.iter_mut()) {
                // A last guard: whatever went wrong upstream, the output is a bounded number.
                *l = safe(*l);
                *r = safe(*r);
                peak = [peak[0].max(l.abs()), peak[1].max(r.abs())];
            }
        }
        self.telemetry.peak = peak;
        self.telemetry.glue_reduction = self.glue.peak_reduction;
    }

    /// The frames just rendered on output `index` (0 is the main output): silence when nothing
    /// was written there; empty for an index out of range.
    pub fn bus(&self, index: usize) -> (&[f32], &[f32]) {
        match self.buses.get(index) {
            Some([l, r]) => (&l[..self.rendered], &r[..self.rendered]),
            None => (&[], &[]),
        }
    }

    /// Whether anything was written to output `index` in the last block.
    pub fn bus_active(&self, index: usize) -> bool {
        self.written.get(index).copied().unwrap_or(false)
    }
}

/// A layer's values, sanitised.
fn layer_values(layer: &Layer) -> [f32; crate::kit::LAYER_PARAMS] {
    std::array::from_fn(|i| LAYER_SPECS[i].sanitize(layer.values[i]))
}

/// One step of a smoothed gain toward its target, landing on it when close (or when the step
/// has become too small to change an `f32`).
#[inline]
fn follow(value: f32, target: f32, coef: f32) -> f32 {
    let next = value + (target - value) * coef;
    if (next - target).abs() <= 1e-6 || next == value {
        target
    } else {
        next
    }
}

/// Finite and within ±16 (+24 dBFS).
#[inline]
fn safe(x: f32) -> f32 {
    finite_or_zero(x).clamp(-16.0, 16.0)
}

#[cfg(test)]
mod tests;
