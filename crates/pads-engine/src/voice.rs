//! One sounding layer: a sample read at any pitch, or a synthesized drum, through the layer's
//! envelope, filter, drive, level and pan.
//!
//! ```text
//! source ─ × envelope · velocity ─ filter ─ drive ─ × level · pan · fade ─▶ the pad's sum
//! ```
//!
//! The envelope (attack, hold, decay, release) shapes what goes into the filter; the fades that
//! end a voice early (a choke, a steal, a mono cut, the filter's ring-out) act on its output.
//! Slowly moving values (pitch, cutoff, gains) are updated every [`CTRL`] frames counted from the
//! voice's start, so a voice sounds the same whatever the block sizes.

use crate::kit::{lp, pp, Source, LAYER_PARAMS, LAYER_SPECS, PAD_PARAMS};
use crate::tools::{db, pan_gains, Drive, Fall, Saturator};
use drum_synth::{Hit, Model};
use dsp_kit::filter::{one_pole_coef, OnePole, Svf, SvfCoefs};
use crate::interp::Interp;
use crate::macros::{turned, MACROS};
use sample_kit::SampleData;
use std::sync::Arc;

/// Frames between updates of the slowly moving values.
const CTRL: u32 = 16;
/// A synthesized drum is rendered this many frames at a time, counted from the voice's start,
/// so it sounds (and is found to be over) the same whatever the block sizes.
const CHUNK: usize = 16;
/// Fade-in when a sample starts inside the file, and fade-out when it stops inside it.
const FADE_IN: f64 = 0.001;
const FADE_OUT: f64 = 0.002;
/// Time constant of level and pan changes.
const GAIN_TIME: f64 = 0.005;
/// How long a resonant filter rings out (faded) after its input ends.
const TAIL: f64 = 0.03;
/// Above this resonance the filter rings long enough to need a ring-out.
const TAIL_RESONANCE: f32 = 0.25;
/// Pitch of a sample layer, all offsets summed, is held to ± this many semitones.
const MAX_SEMITONES: f64 = 48.0;
/// The pad decay scales a layer that plays out (decay at its maximum) as if it faded over its
/// whole length; for a synth layer that length is taken to be this many seconds.
const SYNTH_RING: f64 = 2.0;
/// Velocity to tone: how many octaves the filter moves at velocity 0 and full amount.
const VEL_TONE_OCTAVES: f32 = 4.0;
/// With the filter off, velocity to tone rolls the top off from here, by up to this many octaves.
const ROLL_OFF_TOP: f64 = 20_000.0;
const ROLL_OFF_OCTAVES: f32 = 7.0;
/// The filter envelope and pitch envelope have fallen by 95 % after their decay times.
const ENV_FALL: f64 = 3.0;
/// Gains closer than this to their target land on it.
const SNAP: f32 = 1e-6;

/// How one hit varies (humanize).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Variation {
    /// Sample layers: a gain and a pitch offset.
    pub gain: f32,
    pub semitones: f32,
    /// Synth layers: passed on in the [`Hit`].
    pub vary: f32,
    pub seed: u32,
}

impl Default for Variation {
    fn default() -> Self {
        Self { gain: 1.0, semitones: 0.0, vary: 0.0, seed: 0 }
    }
}

/// Host trims of a pad, applied on top of the kit (see [`crate::PadTrim`]); the voices take the
/// tune and decay.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Trim {
    pub tune: f32,
    pub decay: f32,
}

/// What a voice is started with.
pub(crate) struct Start<'a> {
    pub pad: usize,
    pub layer: usize,
    pub source: &'a Source,
    /// Sanitised.
    pub values: [f32; LAYER_PARAMS],
    pub pad_values: [f32; PAD_PARAMS],
    /// 0..=1, after the pad's velocity curve.
    pub velocity: f32,
    pub variation: Variation,
    /// Frames before it sounds.
    pub wait: u32,
    pub stamp: u64,
    pub trim: Trim,
    pub macros: &'a [f32; MACROS],
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind {
    Synth(Model),
    Sample,
}

const FILTER_LOW: u8 = 1;
const FILTER_HIGH: u8 = 2;
const FILTER_BAND: u8 = 3;

pub(crate) struct Voice {
    pub active: bool,
    pub pad: usize,
    pub layer: usize,
    /// Start order: the higher, the newer.
    pub stamp: u64,
    /// Fading out early (choked, stolen, cut by a mono hit): no longer counts as playing.
    pub fading: bool,
    /// Output peak of the last block.
    pub peak: f32,
    sample_rate: f64,
    kind: Kind,
    lv: [f32; LAYER_PARAMS],
    pv: [f32; PAD_PARAMS],
    velocity: f32,
    variation: Variation,
    wait: u32,
    /// Frames sounded.
    age: u64,
    tick_left: u32,
    fresh: bool,
    /// Whether the slowly moving values must be worked out again at the next update: after a
    /// start or an edit, a new trim, or while an envelope moves the pitch or the filter.
    stale: bool,
    trim: Trim,

    data: Option<Arc<SampleData>>,
    start: usize,
    end: usize,
    pos: f64,
    reverse: bool,
    /// The file's sample rate over the engine's.
    ratio: f64,
    speed: f64,
    /// The interpolation kernel for `speed`.
    level: usize,
    fade_in: u32,
    fade_in_len: u32,
    /// Whether the slice ends inside the file (and so fades out).
    fade_out: bool,
    /// `1 / (speed · fade-out frames)`.
    fade_out_scale: f64,
    /// Length of the whole hit in frames, for scaling a layer that plays out.
    nominal: f64,

    synth: drum_synth::Voice,
    /// The drum's current chunk, and how much of it has been played.
    synth_buf: [[f32; CHUNK]; 2],
    synth_pos: usize,
    /// The drum ended within the current chunk.
    synth_ending: bool,

    attack: u64,
    hold: u64,
    plays_out: bool,
    decay: Fall,
    released: bool,
    release: Fall,
    /// Output fade of an early end: 1, then down to 0 by `choke_step` per frame.
    choke: f32,
    choke_step: f32,
    /// Frames left of the filter's ring-out, 0 when not ringing out.
    tail: u32,
    tail_len: u32,

    filter: u8,
    svf: [Svf; 2],
    coefs: SvfCoefs,
    roll: [OnePole; 2],
    roll_coef: Option<f32>,
    sat: Saturator,
    drive: Option<Drive>,
    /// Velocity and variation gain, before the filter.
    pre: f32,
    pre_target: f32,
    /// Level and pan, after the drive.
    gain: [f32; 2],
    target: [f32; 2],
    gain_coef: f32,
}

impl Voice {
    /// Allocates the synth voice; nothing else does.
    pub fn new(sample_rate: f64) -> Self {
        Self {
            active: false,
            pad: 0,
            layer: 0,
            stamp: 0,
            fading: false,
            peak: 0.0,
            sample_rate,
            kind: Kind::Sample,
            lv: [0.0; LAYER_PARAMS],
            pv: [0.0; PAD_PARAMS],
            velocity: 1.0,
            variation: Variation::default(),
            wait: 0,
            age: 0,
            tick_left: 0,
            fresh: true,
            stale: true,
            trim: Trim { tune: 0.0, decay: 1.0 },
            data: None,
            start: 0,
            end: 0,
            pos: 0.0,
            reverse: false,
            ratio: 1.0,
            speed: 1.0,
            level: 0,
            fade_in: 0,
            fade_in_len: 0,
            fade_out: false,
            fade_out_scale: 0.0,
            nominal: 0.0,
            synth: drum_synth::Voice::new(sample_rate),
            synth_buf: [[0.0; CHUNK]; 2],
            synth_pos: CHUNK,
            synth_ending: false,
            attack: 0,
            hold: 0,
            plays_out: true,
            decay: Fall::default(),
            released: false,
            release: Fall::default(),
            choke: 1.0,
            choke_step: 0.0,
            tail: 0,
            tail_len: 0,
            filter: 0,
            svf: [Svf::default(); 2],
            coefs: SvfCoefs::new(1000.0, 0.7, sample_rate),
            roll: [OnePole::default(); 2],
            roll_coef: None,
            sat: Saturator::default(),
            drive: None,
            pre: 1.0,
            pre_target: 1.0,
            gain: [1.0; 2],
            target: [1.0; 2],
            gain_coef: dsp_kit::smooth::coef(GAIN_TIME, sample_rate) as f32,
        }
    }

    /// Starts playing a layer, replacing whatever this voice played. False (and inactive) when
    /// the layer has nothing to play: a sample still loading, an empty slice.
    pub fn start(&mut self, s: &Start) -> bool {
        let sr = self.sample_rate;
        self.lv = s.values;
        self.pv = s.pad_values;
        self.velocity = s.velocity;
        self.variation = s.variation;
        match s.source {
            Source::Synth(sound) => {
                let lv = &self.lv;
                let tune = self.pv[pp::TUNE] + lv[lp::TUNE] + lv[lp::FINE] / 100.0 + s.trim.tune;
                let velocity = 1.0 - lv[lp::VEL_LEVEL] * (1.0 - s.velocity);
                let hit = Hit { velocity, tune, vary: s.variation.vary, seed: s.variation.seed };
                // The pad decay scales the drum's own ring as well as the layer envelope, so it
                // can lengthen it too. Fixed for the hit; the envelope follows edits.
                self.synth.start(&turned(sound, s.macros).with_decay_scaled(self.pv[pp::DECAY] * s.trim.decay), hit);
                self.kind = Kind::Synth(sound.model);
                self.synth_pos = CHUNK;
                self.synth_ending = false;
                self.data = None;
                self.nominal = SYNTH_RING * sr;
            }
            Source::Sample { data: Some(data), .. } => {
                let Some(range) = s.source.frames() else {
                    self.stop();
                    return false;
                };
                let frames = data.frames();
                self.kind = Kind::Sample;
                self.reverse = self.lv[lp::REVERSE] >= 0.5;
                self.start = range.start;
                self.end = range.end;
                self.pos = if self.reverse { (range.end - 1) as f64 } else { range.start as f64 };
                self.ratio = data.sample_rate() / sr;
                // Fade where playback starts or stops inside the file, never at its own ends.
                let (starts_inside, ends_inside) = if self.reverse {
                    (range.end < frames, range.start > 0)
                } else {
                    (range.start > 0, range.end < frames)
                };
                self.fade_in_len = if starts_inside { (FADE_IN * sr).round().max(1.0) as u32 } else { 0 };
                self.fade_in = self.fade_in_len;
                self.fade_out = ends_inside;
                self.speed = self.ratio * (self.semitones(0.0, s.trim.tune) / 12.0).exp2();
                self.level = Interp::level(self.speed);
                self.nominal = range.len() as f64 / self.speed;
                self.data = Some(Arc::clone(data));
            }
            Source::Sample { data: None, .. } => {
                self.stop();
                return false;
            }
        }
        self.active = true;
        self.pad = s.pad;
        self.layer = s.layer;
        self.stamp = s.stamp;
        self.fading = false;
        self.peak = 0.0;
        self.wait = s.wait;
        self.age = 0;
        self.tick_left = 0;
        self.fresh = true;
        self.stale = true;
        self.decay.restart();
        self.released = false;
        self.release.restart();
        self.choke = 1.0;
        self.choke_step = 0.0;
        self.tail = 0;
        self.tail_len = 0;
        for f in &mut self.svf {
            f.reset();
        }
        for f in &mut self.roll {
            f.reset();
        }
        self.sat.reset();
        true
    }

    /// Ends the voice at once.
    pub fn stop(&mut self) {
        self.active = false;
        self.fading = false;
        // The engine's caller keeps every sample alive elsewhere: this only counts down.
        self.data = None;
    }

    /// Whether it plays this source (the same model, or the same sample data), so it can take
    /// on new parameter values from an edited kit.
    pub fn plays(&self, source: &Source) -> bool {
        match (self.kind, source) {
            (Kind::Synth(model), Source::Synth(sound)) => sound.model == model,
            (Kind::Sample, Source::Sample { data: Some(data), .. }) => {
                self.data.as_ref().is_some_and(|mine| Arc::ptr_eq(mine, data))
            }
            _ => false,
        }
    }

    /// New parameter values (sanitised) from an edited kit, heard from the next update. What was
    /// fixed at the start (velocity range, delay, direction) stays.
    pub fn update(&mut self, values: &[f32; LAYER_PARAMS], pad_values: &[f32; PAD_PARAMS]) {
        self.lv = *values;
        self.pv = *pad_values;
        self.stale = true;
    }

    /// The key was released: a gated sample fades out over its release time.
    pub fn release(&mut self) {
        self.released = true;
        if matches!(self.kind, Kind::Synth(_)) {
            self.synth.release();
        }
    }

    /// Fades out over `seconds` (or sooner, if it already is), and no longer counts as playing.
    /// A voice that has not sounded yet just ends.
    pub fn fade(&mut self, seconds: f64) {
        if !self.active {
            return;
        }
        if self.age == 0 {
            self.stop();
            return;
        }
        self.fading = true;
        let step = (1.0 / (seconds * self.sample_rate).max(1.0)) as f32;
        self.choke_step = self.choke_step.max(step);
        if matches!(self.kind, Kind::Synth(_)) {
            self.synth.choke(seconds as f32);
        }
    }

    /// How loud it is for choosing a voice to steal: its last block's peak, or infinite while
    /// it has not sounded yet (a fresh hit, or one waiting for its delay).
    pub fn loudness(&self) -> f32 {
        if self.age == 0 {
            f32::INFINITY
        } else {
            self.peak
        }
    }

    /// Pitch of a sample layer in semitones, `envelope` included.
    fn semitones(&self, envelope: f64, trim_tune: f32) -> f64 {
        let lv = &self.lv;
        let st = f64::from(self.pv[pp::TUNE] + lv[lp::TUNE] + trim_tune + self.variation.semitones)
            + f64::from(lv[lp::FINE]) / 100.0
            + envelope;
        st.clamp(-MAX_SEMITONES, MAX_SEMITONES)
    }

    /// Updates the slowly moving values for the frames to come.
    fn control(&mut self, trim: &Trim) {
        let sr = self.sample_rate;
        let lv = self.lv;
        self.trim = *trim;
        // The pitch and filter envelopes move with time: then every update counts.
        self.stale = (self.kind == Kind::Sample && lv[lp::PITCH_ENV] != 0.0)
            || (lv[lp::FILTER] != 0.0 && lv[lp::FILTER_ENV] != 0.0);
        let frames = |ms: f32| f64::from(ms) * 1e-3 * sr;
        let t = self.age as f64 / sr;
        // Envelope.
        self.attack = if lv[lp::ATTACK] <= LAYER_SPECS[lp::ATTACK].min { 0 } else { frames(lv[lp::ATTACK]).round() as u64 };
        self.hold = frames(lv[lp::HOLD]).round() as u64;
        let scale = f64::from(self.pv[pp::DECAY] * trim.decay);
        let curve = lv[lp::CURVE];
        if lv[lp::DECAY] >= LAYER_SPECS[lp::DECAY].max {
            // Once the decay has begun it runs on: playing out again would jump back up.
            self.plays_out = scale >= 1.0 && !self.decay.started();
            if !self.plays_out {
                self.decay.set(scale * self.nominal, curve);
            }
        } else {
            self.plays_out = false;
            self.decay.set(frames(lv[lp::DECAY]) * scale, curve);
        }
        self.release.set(frames(lv[lp::RELEASE]), curve);
        // Pitch.
        if self.kind == Kind::Sample {
            let depth = f64::from(lv[lp::PITCH_ENV]);
            let envelope = if depth != 0.0 { depth * (-ENV_FALL * t / (f64::from(lv[lp::PITCH_DECAY]) * 1e-3)).exp() } else { 0.0 };
            self.speed = self.ratio * (self.semitones(envelope, trim.tune) / 12.0).exp2();
            self.level = Interp::level(self.speed);
            self.fade_out_scale = 1.0 / (self.speed * FADE_OUT * sr);
        }
        // Filter.
        let v = self.velocity;
        self.filter = lv[lp::FILTER] as u8;
        self.roll_coef = None;
        if self.filter != 0 {
            let depth = f64::from(lv[lp::FILTER_ENV]);
            let mut octaves =
                if depth != 0.0 { depth * (-ENV_FALL * t / (f64::from(lv[lp::FILTER_DECAY]) * 1e-3)).exp() } else { 0.0 };
            // Soft hits close a low- or band-pass and raise a high-pass.
            let shift = f64::from(lv[lp::VEL_TONE] * (v - 1.0) * VEL_TONE_OCTAVES);
            octaves += if self.filter == FILTER_HIGH { -shift } else { shift };
            let cutoff = f64::from(lv[lp::CUTOFF]) * octaves.exp2();
            let q = 0.5 * 24f64.powf(f64::from(lv[lp::RESONANCE]));
            self.coefs = SvfCoefs::new(cutoff, q, sr);
        } else if lv[lp::VEL_TONE] > 0.0 && v < 1.0 {
            let cutoff = ROLL_OFF_TOP * f64::from(-lv[lp::VEL_TONE] * (1.0 - v) * ROLL_OFF_OCTAVES).exp2();
            self.roll_coef = Some(one_pole_coef(cutoff, sr));
        }
        self.drive = Drive::new(lv[lp::DRIVE]);
        // Gains.
        self.pre_target = match self.kind {
            Kind::Sample => v.powf(2.0 * lv[lp::VEL_LEVEL]) * self.variation.gain,
            // The velocity went to the model.
            Kind::Synth(_) => 1.0,
        };
        let level = db(lv[lp::LEVEL]);
        let [l, r] = pan_gains(lv[lp::PAN]);
        self.target = [level * l, level * r];
        if self.fresh {
            self.fresh = false;
            self.pre = self.pre_target;
            self.gain = self.target;
        }
    }

    /// Envelope gain of the next frame; None once it is over.
    #[inline]
    fn envelope(&mut self) -> Option<f32> {
        let age = self.age;
        self.age += 1;
        let mut a = if age < self.attack {
            (age + 1) as f32 / self.attack as f32
        } else if age < self.attack + self.hold || self.plays_out {
            1.0
        } else if self.decay.done() {
            return None;
        } else {
            self.decay.next()
        };
        if self.released && self.kind == Kind::Sample && self.lv[lp::GATE] >= 0.5 {
            if self.release.done() {
                return None;
            }
            a *= self.release.next();
        }
        Some(a)
    }

    /// The next frame of the sample and its fades; None once the slice is over.
    #[inline]
    fn read(&mut self, interp: &Interp) -> Option<[f32; 2]> {
        let data = self.data.as_ref()?;
        let inside = if self.reverse { self.pos >= self.start as f64 } else { self.pos < self.end as f64 };
        if !inside {
            return None;
        }
        let channels = data.channels();
        let [mut l, mut r] = if self.speed == 1.0 && self.pos.fract() == 0.0 {
            // Exactly the file.
            let i = self.pos as usize;
            let l = channels[0][i];
            [l, channels.get(1).map_or(l, |c| c[i])]
        } else {
            interp.read(channels, self.pos, self.level)
        };
        let mut fade = 1.0f64;
        if self.fade_in > 0 {
            fade = f64::from(self.fade_in_len - self.fade_in + 1) / f64::from(self.fade_in_len + 1);
            self.fade_in -= 1;
        }
        if self.fade_out {
            let left = if self.reverse { self.pos - self.start as f64 + 1.0 } else { self.end as f64 - self.pos };
            fade *= (left * self.fade_out_scale).min(1.0);
        }
        if fade < 1.0 {
            l *= fade as f32;
            r *= fade as f32;
        }
        if self.reverse {
            self.pos -= self.speed;
        } else {
            self.pos += self.speed;
        }
        Some([l, r])
    }

    /// Starts the filter's ring-out if it rings, or ends the voice.
    fn source_over(&mut self) {
        if self.tail > 0 {
            return;
        }
        let rings = self.filter != 0 && self.lv[lp::RESONANCE] > TAIL_RESONANCE;
        if rings && !self.fading {
            self.tail_len = (TAIL * self.sample_rate).round().max(1.0) as u32;
            self.tail = self.tail_len;
            self.data = None;
        } else {
            self.stop();
        }
    }

    /// Adds the next `out[0].len()` frames to `out`. Returns how many frames it covered: all of
    /// them, or up to where it ended.
    pub fn render(&mut self, out: [&mut [f32]; 2], interp: &Interp, trim: &Trim) -> usize {
        let [out_l, out_r] = out;
        let n = out_l.len().min(out_r.len());
        self.peak = 0.0;
        if !self.active {
            return 0;
        }
        let mut i = (self.wait as usize).min(n);
        self.wait -= i as u32;
        if i == n {
            return n;
        }
        let mut peak = 0.0f32;
        while i < n && self.active {
            if self.tick_left == 0 {
                // Worked out again only when something it depends on changed: the same inputs
                // give the same values.
                if self.stale || self.trim != *trim {
                    self.control(trim);
                }
                self.tick_left = CTRL;
            }
            let end = n.min(i + self.tick_left as usize);
            let done = self.span(i, end, out_l, out_r, interp, &mut peak);
            self.tick_left -= (done - i) as u32;
            i = done;
        }
        self.peak = peak;
        i
    }

    /// Renders frames `from..to` in one go when none of them needs anything frame by frame: a
    /// sample at its own rate and pitch, or the drum's current chunk, with the envelope at full
    /// and no filter, drive, fade, glide, choke or ring-out. The same arithmetic as the frame-by-
    /// frame path in the same order, so the same output. False (nothing done) otherwise.
    #[inline]
    fn plain_span(&mut self, from: usize, to: usize, out_l: &mut [f32], out_r: &mut [f32], peak: &mut f32) -> bool {
        let count = to - from;
        if self.tail != 0
            || self.tail_len != 0
            || self.choke_step != 0.0
            || self.filter != 0
            || self.roll_coef.is_some()
            || self.drive.is_some()
            || self.pre != self.pre_target
            || self.gain != self.target
        {
            return false;
        }
        // The envelope holds at 1 over every frame.
        let age = self.age;
        if age < self.attack || !(self.plays_out || age + count as u64 <= self.attack + self.hold) {
            return false;
        }
        if self.released && self.kind == Kind::Sample && self.lv[lp::GATE] >= 0.5 {
            return false;
        }
        // Envelope (1) times velocity, then level and pan (times a fade of 1).
        let (a, gl, gr) = (self.pre, self.gain[0], self.gain[1]);
        match self.kind {
            Kind::Sample => {
                if self.reverse || self.fade_in != 0 || self.speed != 1.0 || self.pos.fract() != 0.0 {
                    return false;
                }
                let Some(data) = &self.data else { return false };
                let first = self.pos as usize;
                let end = first + count;
                if end > self.end {
                    return false;
                }
                if self.fade_out && ((self.end - (end - 1)) as f64 * self.fade_out_scale).min(1.0) < 1.0 {
                    return false;
                }
                let channels = data.channels();
                let l = &channels[0][first..end];
                let r = channels.get(1).map_or(l, |c| &c[first..end]);
                mix(l, r, a, [gl, gr], &mut out_l[from..to], &mut out_r[from..to], peak);
                self.pos += count as f64;
            }
            Kind::Synth(_) => {
                if self.synth_pos == CHUNK {
                    if self.synth_ending {
                        return false;
                    }
                    let [l, r] = &mut self.synth_buf;
                    self.synth.render(l, r);
                    self.synth_ending = !self.synth.active();
                    self.synth_pos = 0;
                }
                let (first, end) = (self.synth_pos, self.synth_pos + count);
                if end > CHUNK {
                    return false;
                }
                let [l, r] = &self.synth_buf;
                mix(&l[first..end], &r[first..end], a, [gl, gr], &mut out_l[from..to], &mut out_r[from..to], peak);
                self.synth_pos = end;
            }
        }
        self.age += count as u64;
        for f in &mut self.svf {
            f.flush();
        }
        for f in &mut self.roll {
            f.flush();
        }
        true
    }

    /// The drum's next frame.
    #[inline]
    fn synth_frame(&mut self) -> [f32; 2] {
        if self.synth_pos == CHUNK {
            let [l, r] = &mut self.synth_buf;
            self.synth.render(l, r);
            self.synth_ending = !self.synth.active();
            self.synth_pos = 0;
        }
        let k = self.synth_pos;
        self.synth_pos += 1;
        [self.synth_buf[0][k], self.synth_buf[1][k]]
    }

    /// Renders frames `from..to`; returns where it stopped (earlier if the voice ended).
    #[inline]
    fn span(&mut self, from: usize, to: usize, out_l: &mut [f32], out_r: &mut [f32], interp: &Interp, peak: &mut f32) -> usize {
        if self.plain_span(from, to, out_l, out_r, peak) {
            return to;
        }
        let synth = matches!(self.kind, Kind::Synth(_));
        let drive = self.drive;
        let roll = self.roll_coef;
        let coefs = self.coefs;
        let filter = self.filter;
        let gain_coef = self.gain_coef;
        for j in from..to {
            // Source and envelope. Where the source ends, the filter may ring on from this very
            // frame (fed silence), so no frame is skipped.
            let [l, r] = 'source: {
                if self.tail > 0 {
                    break 'source [0.0; 2];
                }
                if synth && self.synth_ending && self.synth_pos == CHUNK {
                    self.synth_ending = false;
                    self.source_over();
                    if !self.active {
                        return j;
                    }
                    break 'source [0.0; 2];
                }
                let Some(env) = self.envelope() else {
                    self.source_over();
                    if !self.active {
                        return j;
                    }
                    break 'source [0.0; 2];
                };
                let src = if synth {
                    self.synth_frame()
                } else {
                    match self.read(interp) {
                        Some(frame) => frame,
                        None => {
                            self.source_over();
                            if !self.active {
                                return j;
                            }
                            break 'source [0.0; 2];
                        }
                    }
                };
                if self.pre != self.pre_target {
                    self.pre += (self.pre_target - self.pre) * gain_coef;
                    if (self.pre - self.pre_target).abs() <= SNAP {
                        self.pre = self.pre_target;
                    }
                }
                let a = env * self.pre;
                [src[0] * a, src[1] * a]
            };
            // Filter and drive.
            let mut frame = [l, r];
            if filter != 0 {
                for (c, x) in frame.iter_mut().enumerate() {
                    let o = self.svf[c].tick(&coefs, *x);
                    *x = match filter {
                        FILTER_LOW => o.low,
                        FILTER_HIGH => o.high,
                        FILTER_BAND => o.band_unity(),
                        _ => *x,
                    };
                }
            } else if let Some(k) = roll {
                for (c, x) in frame.iter_mut().enumerate() {
                    *x = self.roll[c].low(k, *x);
                }
            }
            if let Some(d) = &drive {
                for (c, x) in frame.iter_mut().enumerate() {
                    *x = self.sat.tick(c, *x, d);
                }
            }
            // Level, pan and the fades that end a voice early.
            if self.gain != self.target {
                for c in 0..2 {
                    self.gain[c] += (self.target[c] - self.gain[c]) * gain_coef;
                    if (self.gain[c] - self.target[c]).abs() <= SNAP {
                        self.gain[c] = self.target[c];
                    }
                }
            }
            let mut fade = 1.0f32;
            if self.choke_step > 0.0 {
                self.choke -= self.choke_step;
                if self.choke <= 0.0 {
                    self.stop();
                    return j;
                }
                fade = self.choke;
            }
            if self.tail > 0 {
                fade *= self.tail as f32 / self.tail_len as f32;
                self.tail -= 1;
            }
            let yl = frame[0] * (self.gain[0] * fade);
            let yr = frame[1] * (self.gain[1] * fade);
            out_l[j] += yl;
            out_r[j] += yr;
            *peak = peak.max(yl.abs()).max(yr.abs());
            if self.tail_len > 0 && self.tail == 0 {
                self.stop();
                return j + 1;
            }
        }
        for f in &mut self.svf {
            f.flush();
        }
        for f in &mut self.roll {
            f.flush();
        }
        to
    }
}

/// Adds `(x · a) · gain` of each side to `out`, and raises `peak` to the largest result.
#[inline]
fn mix(l: &[f32], r: &[f32], a: f32, gain: [f32; 2], out_l: &mut [f32], out_r: &mut [f32], peak: &mut f32) {
    let mut most = *peak;
    for (((l, r), ol), or) in l.iter().zip(r).zip(out_l.iter_mut()).zip(out_r.iter_mut()) {
        let yl = (l * a) * gain[0];
        let yr = (r * a) * gain[1];
        *ol += yl;
        *or += yr;
        most = most.max(yl.abs()).max(yr.abs());
    }
    *peak = most;
}
