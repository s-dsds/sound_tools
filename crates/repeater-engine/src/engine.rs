//! The repeater: a tape that records the input all the time, and a reader that repeats a slice
//! of it while keys are held.
//!
//! Positions are tape positions (frames since the tape was cleared), velocities are tape frames
//! per output frame. While repeating, per output frame:
//!
//! ```text
//! v        follows the target speed through the "weight" smoother
//! output   = tape at start + offset, faded by the gate, crossfaded with the last pass at a wrap
//! offset  += v
//! phase   += 1 / period                  (the period glides between rates)
//! ```
//!
//! When `phase` reaches 1 the pass ends (a "wrap"): the offset starts over and the per-repeat
//! progressions advance (decay, climb, ramp, scan, refresh). A slice is grabbed at the newest
//! frame, so the first forward pass reads the input as it arrives: it is the input itself, and
//! the repeats start with the second pass.
//!
//! Nothing in [`Engine::process`] allocates, locks or frees.

use crate::keys::{key_hz, Layout, Role, BRAKE, CHOP, DIVISIONS, DOUBLE_SPEED, FRESH, HALF_SPEED, REVERSE};
use dsp_kit::interp::Sinc;
use dsp_kit::scope::Scope;
use dsp_kit::smooth::{coef, follow};
use dsp_kit::tape::Tape;
use std::sync::Arc;

/// Seconds of input the tape remembers.
pub const TAPE_SECONDS: f64 = 20.0;
/// Most tape one pass may cover; a pass that would cover more ends early.
pub const MAX_WINDOW_SECONDS: f64 = 8.0;
/// Shortest repeat period, in frames.
pub const MIN_PERIOD_FRAMES: f64 = 16.0;
/// Longest repeat period, in seconds.
pub const MAX_PERIOD_SECONDS: f64 = 8.0;
/// Fastest tape speed, either way.
pub const MAX_SPEED: f64 = 16.0;
/// Highest [`Controls::level`].
pub const MAX_LEVEL: f32 = 4.0;
/// Farthest back, in repeats, a shuffled refresh can reach.
pub const MAX_SHUFFLE: u32 = 16;
/// Frames of tape per [`Scope`] bucket, as a time.
pub const SCOPE_BUCKET_SECONDS: f64 = 0.004;

/// Wet/dry ramp when repeating starts and stops.
const ATTACK_TIME: f64 = 0.002;
const RELEASE_TIME: f64 = 0.005;
/// Longest crossfade at a repeat boundary or gate edge.
const MAX_FADE_TIME: f64 = 0.020;
/// Time constant of tape-speed changes at Weight 0, and how much longer it gets at Weight 1.
const WEIGHT_MIN_TIME: f64 = 0.003;
const WEIGHT_RANGE: f64 = 300.0;
/// Shortest time constant while the Brake key is held.
const BRAKE_TIME: f64 = 0.35;
/// Tape kept on each side of a held slice, for the read kernel and the crossfade tails.
const GUARD_TIME: f64 = 0.5;
/// Below this tape speed the repeats fade out, as a stopping record does.
const SILENT_SPEED: f64 = 1.0 / 16.0;
/// Smoothed values land on their target once this close (speed in frames per frame, period
/// in octaves). Speed has to land exactly on 1 for the first pass to be the input bit for bit.
const SPEED_SNAP: f64 = 1e-6;
const PERIOD_SNAP: f64 = 1e-9;
/// Slack in the end-of-pass test, so whole-frame periods end on the frame they should despite
/// rounding in the phase sum.
const PHASE_SLACK: f64 = 1e-9;
/// A new pass starts this far into its first frame or more, or exactly on it.
const SUBFRAME_SLACK: f64 = 1e-6;
/// Input samples are clamped to this before recording.
const MAX_SAMPLE: f32 = 1.0e6;
/// Passes counted beyond this do not progress further (decay, climb, ramp saturate anyway).
const MAX_PROGRESSION: u32 = 4096;
/// Passes simulated when a late note is moved back onto the snap grid.
const MAX_CATCH_UP_PASSES: usize = 1024;

/// Live controls, all automatable by the host. Plain values as the DSP uses them; anything out
/// of range is clamped (see [`Controls::clamped`]). Set [`Engine::controls`] before `process`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Controls {
    /// Repeat without any key held (for hosts that cannot send notes to an effect).
    pub hold: bool,
    /// Division index (into [`DIVISIONS`]) used when no rate or tone key is held.
    pub rate: usize,
    /// Tape speed of what is repeated, 0.25..=4 (0.5 = an octave down, "half time").
    pub speed: f32,
    pub reverse: bool,
    /// Grab new audio every N repeats; 0 = never (keep repeating the same slice).
    pub refresh: u32,
    /// 0..=[`MAX_SHUFFLE`]: each refresh grabs the audio from up to this many repeats ago,
    /// picked at random (the same picks every time a note is played the same way). 0 = always
    /// the newest audio.
    pub shuffle: u32,
    /// 0.05..=1: the part of each repeat that sounds.
    pub gate: f32,
    /// 0..=1: each repeat is (1 - decay) times as loud as the one before.
    pub decay: f32,
    /// -12..=12 semitones added to the pitch per repeat.
    pub climb: f32,
    /// -1..=1: each repeat's period is 2^(-ramp) times the previous one (positive accelerates:
    /// the bouncing ball).
    pub ramp: f32,
    /// -2..=2: the slice start moves by scan * period per repeat (0.5 at speed 1 = a 2x
    /// time-stretch at the original pitch).
    pub scan: f32,
    /// 1..=2000 ms for the period to slide to a new rate when keys overlap (legato) or the Rate
    /// or tempo changes; 1 = immediate.
    pub glide_ms: f32,
    /// 0..=1: inertia of tape-speed changes (speed, reverse, half/double, brake). 0 = immediate,
    /// 1 = heavy platter.
    pub weight: f32,
    /// 0..=1: length of the crossfade at each repeat boundary and gate edge. 0 = hard cut.
    pub smooth: f32,
    /// 0..=1: how much of the repeats replaces the input while repeating.
    pub mix: f32,
    /// 0..=[`MAX_LEVEL`]: linear gain of the repeats.
    pub level: f32,
    /// 0 = off; otherwise key presses are aligned to a grid of this many beats.
    pub snap_beats: f32,
}

impl Default for Controls {
    fn default() -> Self {
        Self {
            hold: false,
            rate: 9,
            speed: 1.0,
            reverse: false,
            refresh: 0,
            shuffle: 0,
            gate: 1.0,
            decay: 0.0,
            climb: 0.0,
            ramp: 0.0,
            scan: 0.0,
            glide_ms: 1.0,
            weight: 0.0,
            smooth: 0.2,
            mix: 1.0,
            level: 1.0,
            snap_beats: 0.0,
        }
    }
}

impl Controls {
    /// The same controls with every value brought into its range; NaN becomes the default.
    pub fn clamped(&self) -> Self {
        let d = Self::default();
        let fit = |v: f32, lo: f32, hi: f32, default: f32| if v.is_nan() { default } else { v.clamp(lo, hi) };
        Self {
            hold: self.hold,
            rate: self.rate.min(DIVISIONS.len() - 1),
            speed: fit(self.speed, 0.25, 4.0, d.speed),
            reverse: self.reverse,
            refresh: self.refresh,
            shuffle: self.shuffle.min(MAX_SHUFFLE),
            gate: fit(self.gate, 0.05, 1.0, d.gate),
            decay: fit(self.decay, 0.0, 1.0, d.decay),
            climb: fit(self.climb, -12.0, 12.0, d.climb),
            ramp: fit(self.ramp, -1.0, 1.0, d.ramp),
            scan: fit(self.scan, -2.0, 2.0, d.scan),
            glide_ms: fit(self.glide_ms, 1.0, 2000.0, d.glide_ms),
            weight: fit(self.weight, 0.0, 1.0, d.weight),
            smooth: fit(self.smooth, 0.0, 1.0, d.smooth),
            mix: fit(self.mix, 0.0, 1.0, d.mix),
            level: fit(self.level, 0.0, MAX_LEVEL, d.level),
            snap_beats: fit(self.snap_beats, 0.0, 16.0, d.snap_beats),
        }
    }
}

/// What the host says about time, per block.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Transport {
    /// Tempo; anything not positive and finite counts as 120.
    pub bpm: f64,
    /// Song position in beats at the first frame of the block, when the host is playing and
    /// reports it.
    pub beat: Option<f64>,
}

impl Default for Transport {
    fn default() -> Self {
        Self { bpm: 120.0, beat: None }
    }
}

/// What sets the repeat rate.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Source {
    /// Not engaged.
    #[default]
    None,
    /// A division (index into [`DIVISIONS`]): from the newest rate key held, or from
    /// [`Controls::rate`] when none is.
    Division(usize),
    /// The newest key held is this tone key.
    Tone(u8),
}

/// A snapshot for meters and the tape display. Updated at the end of each `process` call.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Telemetry {
    /// Repeating right now (including the release fade).
    pub active: bool,
    /// Tape position of the newest input frame recorded.
    pub head: u64,
    /// Tape position where the current slice starts.
    pub window_start: f64,
    /// Frames of tape one pass covers.
    pub window_len: f64,
    /// Tape position being played.
    pub read_pos: f64,
    /// Frames per repeat right now (after glide and ramp). Shows the rate a key would get while
    /// idle.
    pub period: f64,
    /// 0..1 through the current repeat.
    pub phase: f32,
    /// Repeats since the slice was grabbed.
    pub pass: u32,
    pub source: Source,
    /// Bit i set = `MODIFIERS[i]` key held.
    pub modifiers: u8,
    /// Current loudness of the repeats (decay times gate), for a meter.
    pub gain: f32,
    /// Current tape speed, signed (1 = normal forward).
    pub speed: f32,
}

/// Everything a block needs from the controls, keys and transport, resolved once per block.
#[derive(Clone, Copy)]
struct Block {
    engaged: bool,
    hold: bool,
    modifiers: u8,
    source: Source,
    /// Period the source asks for, before the ramp, and its log2.
    period: f64,
    log_period: f64,
    glide: f64,
    /// Signed tape velocity before the climb (speed, reverse, half/double).
    speed: f64,
    brake: bool,
    vel_coef: f64,
    /// Octaves per repeat.
    climb: f64,
    ramp: f64,
    scan: f64,
    refresh: u32,
    shuffle: u32,
    gate: f64,
    /// Loudness kept from one repeat to the next.
    keep: f32,
    smooth: f64,
    mix: f32,
    level: f32,
    snap: f64,
    bpm: f64,
    beat: Option<f64>,
}

/// What the per-repeat progressions make of the current pass.
#[derive(Clone, Copy, Default)]
struct PassTargets {
    /// Target tape velocity, climb applied.
    vel: f64,
    /// Period multiplier from the ramp.
    scale: f64,
    /// Loudness from the decay.
    amp: f32,
}

/// The previous pass, still reading while it fades out.
#[derive(Clone, Copy)]
struct Tail {
    pos: f64,
    vel: f64,
    gain: f32,
    step: f32,
    amp: f32,
}

pub struct Engine {
    /// Set before each `process` call.
    pub controls: Controls,
    sample_rate: f64,
    layout: Layout,
    sinc: Sinc,
    tape: Tape,
    scope: Arc<Scope>,
    /// Keys held, oldest first.
    held: [u8; 128],
    held_count: usize,

    max_period: f64,
    max_window: f64,
    guard: f64,
    max_fade: f64,
    attack_step: f32,
    release_step: f32,

    /// The reader is playing: repeating, or fading out after release.
    running: bool,
    /// Engaged, and the slice for this engagement has been grabbed.
    latched: bool,
    /// Frames left until a grab that waits for the snap grid.
    wait: Option<u64>,
    /// Wet/dry engage envelope.
    envelope: f32,

    /// Slice start, tape position.
    start: f64,
    offset: f64,
    /// `offset` at the start of the pass.
    pass_start: f64,
    phase: f64,
    pass: u32,
    /// Shuffled grabs since the slice was first grabbed.
    grabs: u32,
    vel: f64,
    /// Period before the ramp (gliding), and its log2.
    log_period: f64,
    period_base: f64,
    /// Gate envelope of the current pass.
    gate_gain: f32,
    targets: PassTargets,
    tail: Option<Tail>,

    telemetry: Telemetry,
}

impl Engine {
    /// Allocates everything (the tape is [`TAPE_SECONDS`] long); nothing after this allocates.
    pub fn new(sample_rate: f64) -> Self {
        let sr = if sample_rate.is_finite() && sample_rate >= 1000.0 { sample_rate } else { 48_000.0 };
        let capacity = (TAPE_SECONDS * sr).ceil() as usize;
        let bucket = (sr * SCOPE_BUCKET_SECONDS).round().max(1.0) as u32;
        let buckets = capacity.div_ceil(bucket as usize) + 1;
        let controls = Controls::default();
        let mut engine = Self {
            controls,
            sample_rate: sr,
            layout: Layout::default(),
            sinc: Sinc::new(),
            tape: Tape::new(capacity),
            scope: Arc::new(Scope::new(bucket, buckets)),
            held: [0; 128],
            held_count: 0,
            max_period: MAX_PERIOD_SECONDS * sr,
            max_window: MAX_WINDOW_SECONDS * sr,
            guard: GUARD_TIME * sr,
            max_fade: MAX_FADE_TIME * sr,
            attack_step: (1.0 / (ATTACK_TIME * sr)) as f32,
            release_step: (1.0 / (RELEASE_TIME * sr)) as f32,
            running: false,
            latched: false,
            wait: None,
            envelope: 0.0,
            start: 0.0,
            offset: 0.0,
            pass_start: 0.0,
            phase: 0.0,
            pass: 0,
            grabs: 0,
            vel: 0.0,
            log_period: 0.0,
            period_base: 1.0,
            gate_gain: 1.0,
            targets: PassTargets::default(),
            tail: None,
            telemetry: Telemetry::default(),
        };
        let block = engine.block(&Transport::default());
        engine.log_period = block.log_period;
        engine.period_base = block.period;
        engine
    }

    pub fn sample_rate(&self) -> f64 {
        self.sample_rate
    }

    pub fn layout(&self) -> Layout {
        self.layout
    }

    /// Takes effect at the next `process` call; held keys take their new roles.
    pub fn set_layout(&mut self, layout: Layout) {
        self.layout = layout;
    }

    /// The tape's min/max history, for drawing. Shared with the UI thread.
    pub fn scope(&self) -> Arc<Scope> {
        Arc::clone(&self.scope)
    }

    pub fn telemetry(&self) -> Telemetry {
        self.telemetry
    }

    // ---- keys ---------------------------------------------------------------------------------

    pub fn note_on(&mut self, key: u8) {
        if key > 127 {
            return;
        }
        self.note_off(key);
        self.held[self.held_count] = key;
        self.held_count += 1;
    }

    pub fn note_off(&mut self, key: u8) {
        if let Some(i) = self.held[..self.held_count].iter().position(|&k| k == key) {
            self.held.copy_within(i + 1..self.held_count, i);
            self.held_count -= 1;
        }
    }

    pub fn all_notes_off(&mut self) {
        self.held_count = 0;
    }

    /// Drops all notes, stops repeating at once and clears the tape.
    pub fn reset(&mut self) {
        self.all_notes_off();
        self.halt();
        self.tape.clear();
        self.scope.clear();
        self.telemetry = Telemetry::default();
    }

    // ---- audio --------------------------------------------------------------------------------

    /// Processes `left.len().min(right.len())` frames in place: the buffers hold the input and
    /// receive the output. While idle the output is the input, bit for bit.
    pub fn process(&mut self, left: &mut [f32], right: &mut [f32], transport: Transport) {
        let frames = left.len().min(right.len());
        if frames == 0 {
            return;
        }
        let b = self.block(&transport);
        if self.running {
            self.targets = self.pass_targets(&b, self.pass);
        }
        let beat_step = b.bpm / (60.0 * self.sample_rate);
        for i in 0..frames {
            let dry = [sanitize(left[i]), sanitize(right[i])];
            if self.tape.push(dry[0], dry[1]) {
                self.scope.write(self.tape.head() - 1, dry[0], dry[1]);
            }
            let now = self.tape.head().saturating_sub(1) as f64;
            if !b.engaged {
                self.latched = false;
                self.wait = None;
            } else if !self.latched {
                self.approach(&b, now, b.beat.map(|beat| beat + i as f64 * beat_step));
            }
            if self.running {
                let [l, r] = self.render(&b, now, dry);
                left[i] = l;
                right[i] = r;
            }
        }
        let state = [self.start, self.offset, self.pass_start, self.phase, self.vel, self.log_period];
        if !state.iter().all(|v| v.is_finite()) {
            self.halt();
        }
        self.update_telemetry(&b);
    }

    // ---- internals ----------------------------------------------------------------------------

    fn block(&self, transport: &Transport) -> Block {
        let c = self.controls.clamped();
        let sr = self.sample_rate;
        let bpm = if transport.bpm.is_finite() && transport.bpm > 0.0 { transport.bpm } else { 120.0 };
        let mut modifiers = 0u8;
        let mut keyed = None;
        let mut any = false;
        for &key in &self.held[..self.held_count] {
            match self.layout.role(key) {
                Some(Role::Modifier(i)) => modifiers |= 1 << i,
                Some(Role::Rate(d)) => keyed = Some(Source::Division(d)),
                Some(Role::Tone) => keyed = Some(Source::Tone(key)),
                None => continue,
            }
            any = true;
        }
        let source = keyed.unwrap_or(Source::Division(c.rate));
        let period = match source {
            Source::Tone(key) => sr / key_hz(key),
            Source::Division(d) => DIVISIONS[d.min(DIVISIONS.len() - 1)].1 * 60.0 / bpm * sr,
            Source::None => DIVISIONS[c.rate].1 * 60.0 / bpm * sr,
        };
        let period = period.clamp(MIN_PERIOD_FRAMES, self.max_period);
        let has = |m: usize| modifiers & (1 << m) != 0;
        let mut speed = f64::from(c.speed);
        if has(HALF_SPEED) {
            speed *= 0.5;
        }
        if has(DOUBLE_SPEED) {
            speed *= 2.0;
        }
        if c.reverse != has(REVERSE) {
            speed = -speed;
        }
        let weight_time = WEIGHT_MIN_TIME * WEIGHT_RANGE.powf(f64::from(c.weight));
        let vel_time = if has(BRAKE) { weight_time.max(BRAKE_TIME) } else { weight_time };
        Block {
            engaged: c.hold || any,
            hold: c.hold,
            modifiers,
            source,
            period,
            log_period: period.log2(),
            glide: if c.glide_ms <= 1.0 { 1.0 } else { coef(f64::from(c.glide_ms) / 4000.0, sr) },
            speed,
            brake: has(BRAKE),
            vel_coef: coef(vel_time, sr),
            climb: f64::from(c.climb) / 12.0,
            ramp: f64::from(c.ramp),
            scan: f64::from(c.scan),
            refresh: if has(FRESH) { 1 } else { c.refresh },
            shuffle: c.shuffle,
            gate: f64::from(c.gate) * if has(CHOP) { 0.5 } else { 1.0 },
            keep: 1.0 - c.decay,
            smooth: f64::from(c.smooth),
            mix: c.mix,
            level: c.level,
            snap: f64::from(c.snap_beats),
            bpm,
            beat: transport.beat.filter(|beat| beat.is_finite()),
        }
    }

    fn pass_targets(&self, b: &Block, pass: u32) -> PassTargets {
        let n = pass.min(MAX_PROGRESSION);
        let vel = if b.brake { 0.0 } else { (b.speed * (b.climb * f64::from(n)).exp2()).clamp(-MAX_SPEED, MAX_SPEED) };
        PassTargets { vel, scale: (-b.ramp * f64::from(n)).exp2(), amp: b.keep.powi(n as i32) }
    }

    /// Frames per repeat for the current pass.
    fn period(&self) -> f64 {
        (self.period_base * self.targets.scale).clamp(MIN_PERIOD_FRAMES, self.max_period)
    }

    /// Tape one pass covers at the target speed.
    fn window(&self) -> f64 {
        (self.period() * self.targets.vel.abs()).min(self.max_window)
    }

    /// Crossfade length for a pass of `period` frames.
    fn fade(&self, b: &Block, period: f64) -> f64 {
        b.smooth * self.max_fade.min(0.5 * period)
    }

    /// Engaged but not grabbed yet: grabs now, or counts down to the snap grid.
    fn approach(&mut self, b: &Block, now: f64, beat: Option<f64>) {
        match self.wait {
            Some(frames) if frames > 1 && !b.hold => self.wait = Some(frames - 1),
            Some(_) => {
                self.wait = None;
                self.engage(b, now, 0);
            }
            None => {
                let late = if b.hold { 0 } else { self.lateness(b, beat) };
                if late < 0 {
                    self.wait = Some(late.unsigned_abs());
                } else {
                    self.engage(b, now, late.unsigned_abs());
                }
            }
        }
    }

    /// Frames since the nearest snap grid point; negative: frames until it. 0 without snap.
    fn lateness(&self, b: &Block, beat: Option<f64>) -> i64 {
        match beat {
            Some(beat) if b.snap > 0.0 => {
                let grid = (beat / b.snap).round() * b.snap;
                ((beat - grid) * 60.0 / b.bpm * self.sample_rate).round() as i64
            }
            _ => 0,
        }
    }

    /// Grabs the slice for a new engagement, `late` frames after it should have happened.
    fn engage(&mut self, b: &Block, now: f64, late: u64) {
        self.latched = true;
        let oldest = self.tape.oldest() as f64;
        let late = if late as f64 <= now - oldest { late as f64 } else { 0.0 };
        // Still fading out from the last engagement: that reader becomes the tail.
        let was_running = self.running;
        let outgoing = if was_running { self.outgoing() } else { None };
        if !was_running {
            self.running = true;
            self.envelope = 0.0;
        }
        self.log_period = b.log_period;
        self.period_base = b.period;
        self.pass = 0;
        self.grabs = 0;
        self.targets = self.pass_targets(b, 0);
        // The input goes by at full speed: that is what a brake begins to slow.
        self.vel = if b.brake { b.speed } else { self.targets.vel };
        let at = now - late;
        self.start = self.grab_point(at, oldest);
        let fade = self.fade(b, self.period());
        self.tail = fading(outgoing, fade);
        self.begin_pass(at, was_running && fade >= 1.0);
        if late > 0.0 {
            self.catch_up(b, now, oldest, late);
        }
    }

    /// Where a slice grabbed when tape position `at` is the newest starts: there going forward;
    /// going backward one window earlier, so the slice is the audio that just went by.
    fn grab_point(&self, at: f64, oldest: f64) -> f64 {
        if self.targets.vel < 0.0 {
            (at - self.window()).max(oldest)
        } else {
            at
        }
    }

    /// Starts a pass when tape position `at` is the newest. Backward passes start at the end of
    /// the window, or at `at` if the window reaches past it.
    fn begin_pass(&mut self, at: f64, fade_in: bool) {
        self.pass_start = if self.targets.vel < 0.0 { self.window().min(at - self.start).max(0.0) } else { 0.0 };
        self.offset = self.pass_start;
        self.phase = 0.0;
        self.gate_gain = if fade_in { 0.0 } else { 1.0 };
    }

    /// The current pass as a tail (see [`fading`]), if it is sounding.
    fn outgoing(&self) -> Option<Tail> {
        (self.gate_gain > 0.0).then_some(Tail {
            pos: self.start + self.offset,
            vel: self.vel,
            gain: self.gate_gain,
            step: 0.0,
            amp: self.targets.amp,
        })
    }

    /// After the pass count went up: grabs afresh every `refresh` passes (or when the slice has
    /// fallen off the tape), otherwise moves the slice by the scan. Updates the pass targets.
    fn advance_slice(&mut self, b: &Block, at: f64, oldest: f64, period: f64) {
        let refresh = b.refresh > 0 && self.pass >= b.refresh;
        if !refresh {
            self.start = (self.start + b.scan * period).min(at);
        }
        // While the tape is filling up nothing is overwritten; after that, keep clear of the
        // frames about to go.
        let floor = if oldest > 0.0 { oldest + self.guard } else { 0.0 };
        if refresh || self.start < floor {
            self.pass = 0;
            self.targets = self.pass_targets(b, 0);
            self.start = self.grab_point(at, oldest);
            if refresh && b.shuffle > 0 {
                // Counted from the key press, so the same performance shuffles the same way.
                self.grabs = self.grabs.wrapping_add(1);
                let back = f64::from(pick(self.grabs) % (b.shuffle + 1)) * self.period();
                self.start = (self.start - back).max(floor);
            }
        } else {
            self.targets = self.pass_targets(b, self.pass);
        }
    }

    /// Ends the pass and starts the next; `now` is the newest frame, read first by the new pass.
    fn wrap(&mut self, b: &Block, now: f64, period: f64) {
        // Part of a frame the new pass is already into, so periods that are not whole frames
        // keep their timing.
        let over = if self.phase >= 1.0 { (self.phase - 1.0) * period } else { 0.0 };
        let over = if over < SUBFRAME_SLACK { 0.0 } else { over };
        let outgoing = self.outgoing();
        self.pass = self.pass.saturating_add(1);
        self.advance_slice(b, now, self.tape.oldest() as f64, period);
        // The same fade as the new pass's fade-in, so the two always sum to one.
        let fade = self.fade(b, self.period());
        self.tail = fading(outgoing, fade);
        self.begin_pass(now, fade >= 1.0);
        if over > 0.0 {
            self.phase = over / self.period();
            self.offset += self.targets.vel * over;
        }
    }

    /// Places a grab made `late` frames ago where it would be now.
    fn catch_up(&mut self, b: &Block, now: f64, oldest: f64, late: f64) {
        let mut left = late;
        for _ in 0..MAX_CATCH_UP_PASSES {
            let period = self.period();
            if left < period {
                break;
            }
            left -= period;
            self.pass = self.pass.saturating_add(1);
            let at = now - left;
            self.advance_slice(b, at, oldest, period);
            self.begin_pass(at, false);
        }
        let period = self.period();
        let left = left % period;
        self.phase = left / period;
        if b.brake {
            // Slowing down since the grab: the sum of all speeds since this pass began.
            let keep = 1.0 - b.vel_coef;
            let (then, now) = (b.speed * keep.powf(late - left), b.speed * keep.powf(late));
            self.offset = self.pass_start + (then - now) * keep / b.vel_coef;
            self.vel = now;
        } else {
            self.offset = self.pass_start + self.targets.vel * left;
            self.vel = self.targets.vel;
        }
    }

    /// One output frame while the reader runs.
    fn render(&mut self, b: &Block, now: f64, dry: [f32; 2]) -> [f32; 2] {
        self.envelope = if self.latched {
            (self.envelope + self.attack_step).min(1.0)
        } else {
            (self.envelope - self.release_step).max(0.0)
        };
        if self.log_period != b.log_period {
            self.log_period = follow(self.log_period, b.log_period, b.glide, PERIOD_SNAP);
            self.period_base = if self.log_period == b.log_period { b.period } else { self.log_period.exp2() };
        }
        let mut period = self.period();
        if self.phase >= 1.0 - PHASE_SLACK || (self.offset - self.pass_start).abs() >= self.max_window {
            self.wrap(b, now, period);
            period = self.period();
        }
        self.vel = follow(self.vel, self.targets.vel, b.vel_coef, SPEED_SNAP);

        let fade = self.fade(b, period);
        let step = if fade >= 1.0 { (1.0 / fade) as f32 } else { 1.0 };
        self.gate_gain = if self.phase < b.gate {
            (self.gate_gain + step).min(1.0)
        } else {
            (self.gate_gain - step).max(0.0)
        };

        let mut wet = [0.0f32; 2];
        let gain = self.gate_gain * self.targets.amp * motion(self.vel);
        if gain > 0.0 {
            let [l, r] = self.tape.read(&self.sinc, (self.start + self.offset).min(now), self.vel);
            wet = [l * gain, r * gain];
        }
        let mut tail_done = false;
        if let Some(tail) = &mut self.tail {
            tail.gain -= tail.step;
            if tail.gain > 0.0 {
                let gain = tail.gain * tail.amp * motion(tail.vel);
                let [l, r] = self.tape.read(&self.sinc, tail.pos.min(now), tail.vel);
                wet[0] += l * gain;
                wet[1] += r * gain;
                tail.pos += tail.vel;
            } else {
                tail_done = true;
            }
        }
        if tail_done {
            self.tail = None;
        }

        let amount = self.envelope * b.mix;
        let out = [mix(dry[0], wet[0] * b.level, amount), mix(dry[1], wet[1] * b.level, amount)];

        self.offset += self.vel;
        self.phase += 1.0 / period;
        if !self.latched && self.envelope <= 0.0 {
            self.stop();
        } else {
            self.tape.protect(self.protection(b));
        }
        out
    }

    /// While the slice stays put, keeps the tape from recording over it.
    fn protection(&self, b: &Block) -> Option<(u64, u64)> {
        (self.latched && b.refresh == 0 && b.scan == 0.0).then(|| {
            let start = (self.start - self.guard).max(0.0) as u64;
            (start, (self.start + self.max_window + self.guard).ceil() as u64)
        })
    }

    fn stop(&mut self) {
        self.running = false;
        self.tail = None;
        self.tape.protect(None);
    }

    /// Stops the reader at once and forgets its state; held keys grab afresh.
    fn halt(&mut self) {
        self.stop();
        self.latched = false;
        self.wait = None;
        self.envelope = 0.0;
        self.start = 0.0;
        self.offset = 0.0;
        self.pass_start = 0.0;
        self.phase = 0.0;
        self.pass = 0;
        self.vel = 0.0;
        self.gate_gain = 1.0;
        if !self.log_period.is_finite() {
            self.log_period = 0.0;
            self.period_base = 1.0;
        }
    }

    fn update_telemetry(&mut self, b: &Block) {
        let head = self.tape.head().saturating_sub(1);
        let source = if b.engaged { b.source } else { Source::None };
        self.telemetry = if self.running {
            Telemetry {
                active: true,
                head,
                window_start: self.start,
                window_len: self.window(),
                read_pos: (self.start + self.offset).min(head as f64),
                period: self.period(),
                phase: self.phase as f32,
                pass: self.pass,
                source,
                modifiers: b.modifiers,
                gain: self.gate_gain * self.targets.amp * motion(self.vel),
                speed: self.vel as f32,
            }
        } else {
            Telemetry { head, period: b.period, source, modifiers: b.modifiers, ..Telemetry::default() }
        };
    }
}

/// `tail` set to fade out over `fade` frames; none when there is no fade (a hard cut).
fn fading(tail: Option<Tail>, fade: f64) -> Option<Tail> {
    tail.filter(|_| fade >= 1.0).map(|tail| Tail { step: (1.0 / fade) as f32, ..tail })
}

#[inline]
/// A well-mixed number for the `n`th shuffled grab.
fn pick(n: u32) -> u32 {
    let mut z = n.wrapping_mul(0x9E37_79B9).wrapping_add(0x7F4A_7C15);
    z = (z ^ (z >> 16)).wrapping_mul(0x85EB_CA6B);
    z = (z ^ (z >> 13)).wrapping_mul(0xC2B2_AE35);
    (z ^ (z >> 16)) >> 8
}

fn sanitize(x: f32) -> f32 {
    if x.is_finite() {
        x.clamp(-MAX_SAMPLE, MAX_SAMPLE)
    } else {
        0.0
    }
}

/// Loudness of a tape moving at `vel`: full down to [`SILENT_SPEED`], fading to nothing at rest.
#[inline]
fn motion(vel: f64) -> f32 {
    (vel.abs() / SILENT_SPEED).min(1.0) as f32
}

/// `dry` moved `amount` of the way to `wet`; exactly `dry` at 0 and exactly `wet` at 1.
#[inline]
fn mix(dry: f32, wet: f32, amount: f32) -> f32 {
    if amount >= 1.0 {
        wet
    } else {
        dry + amount * (wet - dry)
    }
}

#[cfg(test)]
mod tests;
