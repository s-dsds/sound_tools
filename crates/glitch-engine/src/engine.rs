//! The engine: which pads act, the tape, the rack and the mix.
//!
//! Per block:
//!
//! ```text
//! acting     pads held (pad_on), played by Controls::play, or fired by Chaos
//! sounding   per kind, the acting pad that started most recently
//! processed  rack(tape(input))      tape: a Repeater engine, always recording
//! output     input + a · mix · (processed · level − input)
//! ```
//!
//! `a` is 1 while anything acts or rings and returns to 0 a few ms after; at 0 the output is the
//! input, bit for bit. Chaos steps are evaluated exactly on their boundaries, so blocks are split
//! there, and into chunks of at most 256 frames.
//!
//! Nothing in [`Engine::process`] allocates, locks or frees.

use crate::chaos::{self, Firing, LANES};
use crate::pads::{factory_bank, tape, Bank, Kind, Pad, PADS};
use crate::rack::{safety, Ctx, Rack};
use dsp_kit::scope::Scope;
use repeater_engine::keys::BRAKE;
use repeater_engine::{Layout, DIVISIONS, RATE_KEYS, REFRESH};
use std::sync::Arc;

pub use repeater_engine::Transport;

/// Highest [`Controls::level`].
pub const MAX_LEVEL: f32 = 4.0;
/// Highest [`Controls::seed`].
pub const MAX_SEED: u32 = 99;
/// Tempos above this are treated as this.
pub const MAX_BPM: f64 = 1000.0;

/// Longest stretch processed in one go.
const CHUNK: usize = 256;
/// The output's wet/dry envelope.
const WET_ATTACK_TIME: f64 = 0.003;
const WET_RELEASE_TIME: f64 = 0.010;
/// Input samples are clamped to this before processing.
const MAX_SAMPLE: f32 = 1.0e6;
/// A frame this close (in steps) before a Chaos step boundary counts as on it, so a song
/// position reported a rounding error short of the boundary still starts the step there.
const STEP_SLACK: f64 = 1e-6;

/// The tape's keys: modifiers from key 0 (so Brake is key 5), no rate keys, and every key from
/// 6 up a tone key, so a Tape pad's tone is pressed as it is.
const TAPE_LAYOUT: Layout = Layout { mod_base: 0, rate_base: 255, rates: [0; RATE_KEYS], tone_base: 6 };
const BRAKE_KEY: u8 = BRAKE as u8;
/// A Tape pad's tone at this key or below is Off.
const TONE_OFF: f32 = 23.0;

/// Why a pad acts (bits of [`Engine::sources`]).
const HELD: u8 = 1;
const PLAYED: u8 = 2;
const FIRED: [u8; LANES] = [4, 8];
const BY_CHAOS: u8 = FIRED[0] | FIRED[1];

/// Live controls, all automatable by the host. Plain values; anything out of range is clamped
/// (see [`Controls::clamped`]). Set [`Engine::controls`] before `process`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Controls {
    /// 0..=1: dry/wet of everything.
    pub mix: f32,
    /// 0..=1: how strongly the rack tricks are applied (scales each one's own mix or depth).
    pub amount: f32,
    /// 0..=[`MAX_LEVEL`]: linear gain of the processed sound.
    pub level: f32,
    /// 0..=1: chance per step that Chaos fires a pad.
    pub chaos: f32,
    /// Index into [`DIVISIONS`]: Chaos's step length.
    pub chaos_rate: usize,
    /// 0..=[`MAX_SEED`]: which random sequence Chaos plays.
    pub seed: u32,
    /// A pad held by a host parameter, for hosts that cannot send notes to an effect.
    pub play: Option<usize>,
    /// Passed to the tape (see [`repeater_engine::Controls`]): 1..=2000 ms for the repeat
    /// period to slide when one Tape pad takes over from another.
    pub glide_ms: f32,
    /// Passed to the tape: 0..=1, inertia of tape-speed changes.
    pub weight: f32,
    /// Passed to the tape: 0..=1, crossfade length at each repeat boundary and gate edge.
    pub smooth: f32,
}

impl Default for Controls {
    fn default() -> Self {
        let tape = repeater_engine::Controls::default();
        Self {
            mix: 1.0,
            amount: 1.0,
            level: 1.0,
            chaos: 0.0,
            chaos_rate: 12,
            seed: 0,
            play: None,
            glide_ms: tape.glide_ms,
            weight: tape.weight,
            smooth: tape.smooth,
        }
    }
}

impl Controls {
    /// The same controls with every value brought into its range; NaN becomes the default.
    pub fn clamped(&self) -> Self {
        let d = Self::default();
        let fit = |v: f32, lo: f32, hi: f32, default: f32| if v.is_nan() { default } else { v.clamp(lo, hi) };
        Self {
            mix: fit(self.mix, 0.0, 1.0, d.mix),
            amount: fit(self.amount, 0.0, 1.0, d.amount),
            level: fit(self.level, 0.0, MAX_LEVEL, d.level),
            chaos: fit(self.chaos, 0.0, 1.0, d.chaos),
            chaos_rate: self.chaos_rate.min(DIVISIONS.len() - 1),
            seed: self.seed.min(MAX_SEED),
            play: self.play.filter(|&p| p < PADS),
            glide_ms: fit(self.glide_ms, 1.0, 2000.0, d.glide_ms),
            weight: fit(self.weight, 0.0, 1.0, d.weight),
            smooth: fit(self.smooth, 0.0, 1.0, d.smooth),
        }
    }
}

/// A snapshot for the pads' lights and meters. Updated at the end of each `process` call.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Telemetry {
    /// Bit i: pad i is acting (held, played by the Play control, or fired by Chaos).
    pub active: u32,
    /// The pads acting because Chaos fired them.
    pub chaos: u32,
    /// The acting pads being heard: the newest of each kind.
    pub sounding: u32,
    pub tape: repeater_engine::Telemetry,
    /// Output peak of the last block.
    pub peak: f32,
}

pub struct Engine {
    /// Set before each `process` call.
    pub controls: Controls,
    sample_rate: f64,
    bank: Bank,
    tape: repeater_engine::Engine,
    rack: Rack,

    /// Why each pad acts: bits of HELD, PLAYED and FIRED; 0 = not acting.
    sources: [u8; PADS],
    /// Press order: the higher, the more recent.
    stamps: [u64; PADS],
    next_stamp: u64,
    /// Beat each pad started on.
    starts: [f64; PADS],
    /// Pads pressed since the last block, whose start is the next block's first beat.
    unstarted: u32,
    /// The pad the Play control holds.
    played: Option<usize>,
    /// What each Chaos lane is playing.
    lanes: [Option<Firing>; LANES],
    /// Tone key and Brake held on the tape.
    tape_tone: Option<u8>,
    tape_brake: bool,

    /// Beats counted since `reset`, following the song position when there is one.
    clock: f64,
    /// The output's wet/dry envelope (`a`).
    wet: f32,
    wet_up: f32,
    wet_down: f32,
    /// The input of the chunk being processed.
    dry: [[f32; CHUNK]; 2],
    telemetry: Telemetry,
}

impl Engine {
    /// Allocates everything; nothing after this allocates. Starts with the factory bank.
    pub fn new(sample_rate: f64) -> Self {
        let sr = if sample_rate.is_finite() && sample_rate >= 1000.0 { sample_rate } else { 48_000.0 };
        let mut tape = repeater_engine::Engine::new(sr);
        tape.set_layout(TAPE_LAYOUT);
        Self {
            controls: Controls::default(),
            sample_rate: sr,
            bank: factory_bank(),
            tape,
            rack: Rack::new(sr),
            sources: [0; PADS],
            stamps: [0; PADS],
            next_stamp: 1,
            starts: [0.0; PADS],
            unstarted: 0,
            played: None,
            lanes: [None; LANES],
            tape_tone: None,
            tape_brake: false,
            clock: 0.0,
            wet: 0.0,
            wet_up: (1.0 / (WET_ATTACK_TIME * sr)) as f32,
            wet_down: (1.0 / (WET_RELEASE_TIME * sr)) as f32,
            dry: [[0.0; CHUNK]; 2],
            telemetry: Telemetry::default(),
        }
    }

    pub fn sample_rate(&self) -> f64 {
        self.sample_rate
    }

    pub fn bank(&self) -> &Bank {
        &self.bank
    }

    /// Replaces every pad (sanitised). Applies from the next `process` call, to acting pads too.
    pub fn set_bank(&mut self, bank: Bank) {
        self.bank = bank.map(|pad| pad.sanitized());
    }

    /// Replaces one pad (sanitised); out-of-range indices are ignored.
    pub fn set_pad(&mut self, index: usize, pad: Pad) {
        if let Some(slot) = self.bank.get_mut(index) {
            *slot = pad.sanitized();
        }
    }

    /// The tape's min/max history, for drawing. Shared with the UI thread.
    pub fn scope(&self) -> Arc<Scope> {
        self.tape.scope()
    }

    pub fn telemetry(&self) -> Telemetry {
        self.telemetry
    }

    // ---- pads ---------------------------------------------------------------------------------

    /// Holds pad `index` (ignored if out of range). Takes effect at the next `process` call.
    pub fn pad_on(&mut self, index: usize) {
        if index < PADS {
            self.sources[index] |= HELD;
            self.stamp(index);
            self.unstarted |= 1 << index;
        }
    }

    pub fn pad_off(&mut self, index: usize) {
        if index < PADS {
            self.sources[index] &= !HELD;
        }
    }

    /// Releases every held pad. The Play control and Chaos keep playing theirs.
    pub fn all_off(&mut self) {
        for source in &mut self.sources {
            *source &= !HELD;
        }
    }

    /// Releases everything, silences every tail at once, clears the tape and restarts the
    /// free-running beat count.
    pub fn reset(&mut self) {
        self.tape.reset();
        self.tape.controls.hold = false;
        self.tape_tone = None;
        self.tape_brake = false;
        self.rack.reset();
        self.sources = [0; PADS];
        self.unstarted = 0;
        self.played = None;
        self.lanes = [None; LANES];
        self.clock = 0.0;
        self.wet = 0.0;
        self.telemetry = Telemetry::default();
    }

    // ---- audio --------------------------------------------------------------------------------

    /// Processes `left.len().min(right.len())` frames in place: the buffers hold the input and
    /// receive the output. While nothing acts or rings the output is the input, bit for bit.
    pub fn process(&mut self, left: &mut [f32], right: &mut [f32], transport: Transport) {
        let frames = left.len().min(right.len());
        if frames == 0 {
            return;
        }
        let c = self.controls.clamped();
        let bpm = if transport.bpm.is_finite() && transport.bpm > 0.0 { transport.bpm.min(MAX_BPM) } else { 120.0 };
        let dbeat = bpm / (60.0 * self.sample_rate);
        let song = transport.beat.filter(|beat| beat.is_finite());
        let clock = song.unwrap_or(self.clock);
        self.start_presses(clock);
        self.follow_play(c.play, clock);

        let step = DIVISIONS[c.chaos_rate].1;
        let eligible = self.bank.iter().enumerate().filter(|(_, pad)| pad.chaos).fold(0u32, |bits, (i, _)| bits | 1 << i);
        let chaos = if eligible != 0 { c.chaos } else { 0.0 };
        let mut winners = [None; Kind::ALL.len()];
        let mut pos = 0;
        while pos < frames {
            let at = clock + pos as f64 * dbeat;
            let mut end = frames.min(pos + CHUNK);
            let mut lanes = [None; LANES];
            if chaos > 0.0 {
                let k = step_of(at, step);
                lanes = chaos::lanes(c.seed, k as i64, chaos, eligible);
                end = next_step(clock, dbeat, step, k, pos, end);
            }
            self.fire(lanes, step);
            winners = self.winners();
            self.drive_tape(&c, winners[Kind::Tape.index()]);
            for kind in &Kind::ALL[1..] {
                match winners[kind.index()] {
                    Some(p) => self.rack.assign(*kind, &self.bank[p].values, self.starts[p]),
                    None => self.rack.release(*kind),
                }
            }
            let ctx = Ctx { sample_rate: self.sample_rate, bpm, clock: at, dbeat, song: song.is_some(), amount: c.amount };
            let transport = Transport { bpm, beat: song.map(|beat| beat + pos as f64 * dbeat) };
            self.render(&mut left[pos..end], &mut right[pos..end], &c, &ctx, transport);
            pos = end;
        }
        self.clock = clock + frames as f64 * dbeat;

        let bits = |test: &dyn Fn(u8) -> bool| {
            self.sources.iter().enumerate().filter(|(_, &s)| test(s)).fold(0u32, |bits, (i, _)| bits | 1 << i)
        };
        let peak = left[..frames].iter().chain(&right[..frames]).fold(0.0f32, |peak, x| peak.max(x.abs()));
        self.telemetry = Telemetry {
            active: bits(&|s| s != 0),
            chaos: bits(&|s| s & BY_CHAOS != 0),
            sounding: winners.iter().flatten().fold(0, |bits, &p| bits | 1 << p),
            tape: self.tape.telemetry(),
            peak,
        };
    }

    // ---- internals ----------------------------------------------------------------------------

    fn stamp(&mut self, pad: usize) {
        self.stamps[pad] = self.next_stamp;
        self.next_stamp += 1;
    }

    fn start_presses(&mut self, clock: f64) {
        let mut bits = std::mem::take(&mut self.unstarted);
        while bits != 0 {
            self.starts[bits.trailing_zeros() as usize] = clock;
            bits &= bits - 1;
        }
    }

    fn follow_play(&mut self, play: Option<usize>, clock: f64) {
        if play == self.played {
            return;
        }
        if let Some(p) = self.played {
            self.sources[p] &= !PLAYED;
        }
        if let Some(p) = play {
            self.sources[p] |= PLAYED;
            self.stamp(p);
            self.starts[p] = clock;
        }
        self.played = play;
    }

    /// Makes the Chaos lanes play `now`; `step` is the step length in beats.
    fn fire(&mut self, now: [Option<Firing>; LANES], step: f64) {
        if now == self.lanes {
            return;
        }
        for (lane, (old, new)) in self.lanes.iter().zip(&now).enumerate() {
            if let (Some(old), true) = (old, old != new) {
                self.sources[old.pad] &= !FIRED[lane];
            }
        }
        // Older firings are pressed first, so the most recent one ends up newest.
        let order = match now {
            [Some(a), Some(b)] if b.step < a.step => [1, 0],
            _ => [0, 1],
        };
        for lane in order {
            if let (Some(f), true) = (now[lane], now[lane] != self.lanes[lane]) {
                self.sources[f.pad] |= FIRED[lane];
                self.stamp(f.pad);
            }
        }
        self.lanes = now;
        // A pad only Chaos plays started on its latest firing, however playback got here.
        for f in now.iter().flatten() {
            if self.sources[f.pad] & !BY_CHAOS == 0 {
                let latest = now.iter().flatten().filter(|g| g.pad == f.pad).map(|g| g.step).max().unwrap_or(f.step);
                self.starts[f.pad] = latest as f64 * step;
            }
        }
    }

    /// Per kind, the acting pad that started most recently.
    fn winners(&self) -> [Option<usize>; Kind::ALL.len()] {
        let shadowed = self.shadowed();
        let mut best: [Option<usize>; Kind::ALL.len()] = [None; Kind::ALL.len()];
        for p in 0..PADS {
            if self.sources[p] == 0 || shadowed == Some(p) {
                continue;
            }
            let k = self.bank[p].kind.index();
            if best[k].is_none_or(|b| self.stamps[p] > self.stamps[b]) {
                best[k] = Some(p);
            }
        }
        best
    }

    /// When both lanes play pads of the same kind that only Chaos plays, the one fired earlier,
    /// whatever order they were pressed in: what sounds then depends on the song position alone.
    fn shadowed(&self) -> Option<usize> {
        let [Some(a), Some(b)] = self.lanes else { return None };
        let only_chaos = |p: usize| self.sources[p] & !BY_CHAOS == 0;
        if a.pad == b.pad || self.bank[a.pad].kind != self.bank[b.pad].kind || !only_chaos(a.pad) || !only_chaos(b.pad) {
            return None;
        }
        // On the same step, lane 1 counts as the later one.
        Some(if a.step > b.step { b.pad } else { a.pad })
    }

    /// Sets the tape up for the Tape pad that sounds, if any, and holds or releases its keys.
    fn drive_tape(&mut self, c: &Controls, pad: Option<usize>) {
        let controls = &mut self.tape.controls;
        let (tone, brake) = match pad {
            Some(p) => {
                let v = self.bank[p].values;
                *controls = repeater_engine::Controls {
                    hold: true,
                    rate: v[tape::RATE] as usize,
                    speed: v[tape::SPEED],
                    reverse: v[tape::REVERSE] >= 0.5,
                    refresh: REFRESH[v[tape::REFRESH] as usize],
                    shuffle: v[tape::SHUFFLE] as u32,
                    gate: v[tape::GATE],
                    decay: v[tape::DECAY],
                    climb: v[tape::CLIMB],
                    ramp: v[tape::RAMP],
                    scan: v[tape::SCAN],
                    glide_ms: c.glide_ms,
                    weight: c.weight,
                    smooth: c.smooth,
                    mix: 1.0,
                    level: 1.0,
                    snap_beats: 0.0,
                };
                ((v[tape::TONE] > TONE_OFF).then_some(v[tape::TONE] as u8), v[tape::BRAKE] >= 0.5)
            }
            // The last pad's settings stay for the release.
            None => {
                controls.hold = false;
                controls.glide_ms = c.glide_ms;
                controls.weight = c.weight;
                controls.smooth = c.smooth;
                (None, false)
            }
        };
        if tone != self.tape_tone {
            if let Some(key) = self.tape_tone {
                self.tape.note_off(key);
            }
            if let Some(key) = tone {
                self.tape.note_on(key);
            }
            self.tape_tone = tone;
        }
        if brake != self.tape_brake {
            if brake {
                self.tape.note_on(BRAKE_KEY);
            } else {
                self.tape.note_off(BRAKE_KEY);
            }
            self.tape_brake = brake;
        }
    }

    /// One chunk, in place.
    fn render(&mut self, left: &mut [f32], right: &mut [f32], c: &Controls, ctx: &Ctx, transport: Transport) {
        let n = left.len();
        let busy = self.sources.iter().any(|&s| s != 0) || self.tape.telemetry().active || self.rack.busy();
        if !busy && self.wet == 0.0 {
            // Idle: the tape records and passes the input through untouched.
            self.tape.process(left, right, transport);
            return;
        }
        self.dry[0][..n].copy_from_slice(left);
        self.dry[1][..n].copy_from_slice(right);
        self.tape.process(left, right, transport);
        if self.rack.busy() {
            for x in left.iter_mut().chain(right.iter_mut()) {
                *x = sanitize(*x);
            }
            self.rack.process(left, right, ctx);
        }
        let [dry_l, dry_r] = &self.dry;
        let mut wet = self.wet;
        for (i, (l, r)) in left.iter_mut().zip(right.iter_mut()).enumerate() {
            wet = if busy { (wet + self.wet_up).min(1.0) } else { (wet - self.wet_down).max(0.0) };
            let k = wet * c.mix;
            *l = blend(sanitize(dry_l[i]), safety(*l * c.level), k);
            *r = blend(sanitize(dry_r[i]), safety(*r * c.level), k);
        }
        self.wet = wet;
    }
}

/// The Chaos step that beat `beat` is on, for steps of `step` beats.
#[inline]
fn step_of(beat: f64, step: f64) -> f64 {
    (beat / step + STEP_SLACK).floor()
}

/// First frame after `pos` (at most `end`) that is on a later Chaos step than `k`. Frame `i` is
/// at beat `clock + i * dbeat`.
fn next_step(clock: f64, dbeat: f64, step: f64, k: f64, pos: usize, end: usize) -> usize {
    let frame_step = |i: usize| step_of(clock + i as f64 * dbeat, step);
    let guess = ((k + 1.0 - STEP_SLACK) * step - clock) / dbeat;
    let mut i = if guess.is_finite() { guess.ceil().clamp(pos as f64 + 1.0, end as f64) as usize } else { end };
    // Rounding can put the guess a frame off either way.
    while i > pos + 1 && frame_step(i - 1) > k {
        i -= 1;
    }
    while i < end && frame_step(i) <= k {
        i += 1;
    }
    i
}

/// `dry` moved `amount` of the way to `wet`; exactly `wet` at 1.
#[inline]
fn blend(dry: f32, wet: f32, amount: f32) -> f32 {
    if amount >= 1.0 {
        wet
    } else {
        dry + amount * (wet - dry)
    }
}

#[inline]
fn sanitize(x: f32) -> f32 {
    if x.is_finite() {
        x.clamp(-MAX_SAMPLE, MAX_SAMPLE)
    } else {
        0.0
    }
}

#[cfg(test)]
mod tests;
