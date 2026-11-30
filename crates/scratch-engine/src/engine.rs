//! The record: a needle position driven by the motor, a running move and the hand.
//!
//! Position model, evaluated per output sample:
//!
//! ```text
//! base    = where the motor or the running move puts the record
//! target  = base + nudge + hand                (both offsets smoothed)
//! needle  = target followed through a critically damped spring ("weight")
//! output  = sample read at needle, band-limited for the needle speed, times the fader
//! ```
//!
//! Positions are in source samples, velocities in source samples per output sample.
//! Nothing in [`Engine::process`] allocates, locks or frees.

use crate::interp::Sinc;
use crate::moves::{CompiledMove, KeyMode};
use crate::sample::SampleData;
use std::sync::Arc;

/// Cue points addressable from the keyboard.
pub const MAX_CUES: usize = 24;

/// Time for the record to reach speed when a move lets go of it.
const RELEASE_TIME: f64 = 0.030;
/// Motor start and stop times.
const MOTOR_START_TIME: f64 = 0.12;
const MOTOR_STOP_TIME: f64 = 0.35;
/// Time the constant part of the motor torque alone would need to go from rest to full speed.
const SPIN_FLOOR_TIME: f64 = 1.5;
/// Fastest the fader can travel fully open <-> closed.
const FADER_TIME: f64 = 0.0015;
/// Crossfade used when the needle jumps.
const JUMP_FADE_TIME: f64 = 0.005;
const CONTROL_SMOOTH_TIME: f64 = 0.005;
/// Two cascaded one-poles; hides the steps of a 7-bit controller.
const OFFSET_SMOOTH_TIME: f64 = 0.008;
const DC_BLOCK_HZ: f64 = 10.0;
/// Spring time constant at Weight 0 and how much it grows by Weight 1.
pub(crate) const WEIGHT_MIN_TIME: f64 = 0.0005;
pub(crate) const WEIGHT_RANGE: f64 = 200.0;

/// Live, automatable controls. Set [`Engine::controls`] before each `process` call.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Controls {
    /// The record plays forward on its own whenever nothing holds it.
    pub motor: bool,
    /// Move playback rate multiplier.
    pub speed: f32,
    /// Scales how far moves push the record. Negative flips direction.
    pub depth: f32,
    /// 0 = fader always open, 1 = fader exactly as drawn in the move.
    pub cut: f32,
    /// 0 = light fingertips, 1 = heavy, slurred hand.
    pub weight: f32,
    /// Motor speed, 1.0 = normal.
    pub pitch: f32,
    /// -1..=1, slides the needle away by up to [`Program::nudge_range`].
    pub nudge: f32,
    /// -1..=1, pushes the record by up to [`Program::hand_range`].
    pub hand: f32,
    /// Linear output gain.
    pub volume: f32,
}

impl Default for Controls {
    fn default() -> Self {
        Self { motor: false, speed: 1.0, depth: 1.0, cut: 1.0, weight: 0.15, pitch: 1.0, nudge: 0.0, hand: 0.0, volume: 1.0 }
    }
}

/// Everything the audio thread needs that is edited rather than automated.
/// Built off the audio thread and swapped in whole.
pub struct Program {
    /// Cue positions in seconds.
    pub cues: Vec<f64>,
    pub moves: Vec<CompiledMove>,
    /// Lowest key of the cue zone; key `cue_base + i` jumps to cue `i`.
    pub cue_base: u8,
    /// Lowest key of the move zone; key `move_base + i` fires move `i`.
    pub move_base: u8,
    /// Seconds of audio covered by a full throw of the hand control.
    pub hand_range: f32,
    /// Seconds of audio covered by a full throw of the nudge control.
    pub nudge_range: f32,
    /// MIDI CC that pushes the record forward (0 = at rest, 127 = full throw), if any.
    pub hand_cc: Option<u8>,
    /// The pitch wheel drives the hand.
    pub bend_hand: bool,
}

impl Default for Program {
    fn default() -> Self {
        Self {
            cues: vec![0.0],
            moves: Vec::new(),
            cue_base: 36,
            move_base: 60,
            hand_range: 0.5,
            nudge_range: 1.0,
            hand_cc: Some(1),
            bend_hand: true,
        }
    }
}

/// A snapshot for meters and playheads.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Telemetry {
    /// Needle position in seconds of the loaded sample.
    pub position: f64,
    /// Needle speed, 1.0 = normal forward playback.
    pub speed: f32,
    pub active_move: Option<usize>,
    /// Progress through the active move, 0..=1.
    pub phase: f32,
    /// Current fader opening, 0..=1.
    pub fader: f32,
    pub cue: usize,
}

#[derive(Clone, Copy)]
struct Active {
    index: usize,
    key: u8,
    phase: f64,
    held: bool,
}

/// The old read head, fading out after a jump.
#[derive(Clone, Copy)]
struct Tail {
    pos: f64,
    vel: f64,
    gain: f32,
}

#[derive(Clone, Copy)]
struct Smoothed {
    speed: f32,
    depth: f32,
    cut: f32,
    pitch: f32,
    volume: f32,
}

impl From<Controls> for Smoothed {
    fn from(c: Controls) -> Self {
        Self { speed: c.speed, depth: c.depth, cut: c.cut, pitch: c.pitch, volume: c.volume }
    }
}

pub struct Engine {
    sample_rate: f64,
    sinc: Sinc,
    sample: Option<Arc<SampleData>>,
    /// Sample rate of the loaded sample.
    source_rate: f64,
    /// Source samples per output sample at normal speed.
    ratio: f64,
    program: Arc<Program>,
    pub controls: Controls,
    smoothed: Smoothed,
    cue: usize,

    base: f64,
    base_vel: f64,
    anchor: f64,
    target_prev: f64,
    pos: f64,
    vel: f64,
    offset: [f64; 2],
    midi_hand: f32,
    active: Option<Active>,
    fader: f32,
    tail: Option<Tail>,
    spin_coef: f64,
    motor_was_on: bool,
    dc: [[f32; 2]; 2],
}

impl Engine {
    pub fn new(sample_rate: f64) -> Self {
        let controls = Controls::default();
        let mut engine = Self {
            sample_rate: 48_000.0,
            sinc: Sinc::new(),
            sample: None,
            source_rate: 48_000.0,
            ratio: 1.0,
            program: Arc::new(Program::default()),
            controls,
            smoothed: controls.into(),
            cue: 0,
            base: 0.0,
            base_vel: 0.0,
            anchor: 0.0,
            target_prev: 0.0,
            pos: 0.0,
            vel: 0.0,
            offset: [0.0; 2],
            midi_hand: 0.0,
            active: None,
            fader: 1.0,
            tail: None,
            spin_coef: 1.0,
            motor_was_on: false,
            dc: [[0.0; 2]; 2],
        };
        engine.set_sample_rate(sample_rate);
        engine
    }

    pub fn set_sample_rate(&mut self, sample_rate: f64) {
        let old_ratio = self.ratio;
        self.sample_rate = if sample_rate.is_finite() && sample_rate >= 1000.0 { sample_rate } else { 48_000.0 };
        self.ratio = self.source_rate / self.sample_rate;
        let rescale = self.ratio / old_ratio;
        self.vel *= rescale;
        self.base_vel *= rescale;
        self.spin_coef = self.coef(if self.controls.motor { MOTOR_START_TIME } else { MOTOR_STOP_TIME });
    }

    /// Replaces the sample and returns the previous one, so the caller can drop it off the audio
    /// thread. The needle goes back to the selected cue.
    pub fn set_sample(&mut self, sample: Option<Arc<SampleData>>) -> Option<Arc<SampleData>> {
        let old = std::mem::replace(&mut self.sample, sample);
        self.source_rate = self.sample.as_ref().map_or(self.sample_rate, |s| s.sample_rate());
        self.ratio = self.source_rate / self.sample_rate;
        self.active = None;
        self.tail = None;
        let start = self.program.cues.get(self.cue).copied().unwrap_or(0.0) * self.source_rate;
        self.park(start);
        old
    }

    /// Replaces cues, moves and settings; returns the previous program for dropping elsewhere.
    pub fn set_program(&mut self, program: Arc<Program>) -> Arc<Program> {
        let old = std::mem::replace(&mut self.program, program);
        if self.active.is_some_and(|a| a.index >= self.program.moves.len()) {
            self.release();
        }
        self.cue = self.cue.min(self.program.cues.len().saturating_sub(1));
        old
    }

    pub fn program(&self) -> &Arc<Program> {
        &self.program
    }

    pub fn has_sample(&self) -> bool {
        self.sample.is_some()
    }

    /// Stops everything and puts the needle on the selected cue.
    pub fn reset(&mut self) {
        self.active = None;
        self.tail = None;
        self.midi_hand = 0.0;
        self.dc = [[0.0; 2]; 2];
        self.smoothed = self.controls.into();
        let start = self.program.cues.get(self.cue).copied().unwrap_or(0.0) * self.source_rate;
        self.park(start);
    }

    pub fn telemetry(&self) -> Telemetry {
        Telemetry {
            position: self.pos / self.source_rate,
            speed: (self.vel / self.ratio) as f32,
            active_move: self.active.map(|a| a.index),
            phase: self.active.map_or(0.0, |a| a.phase as f32),
            fader: self.fader,
            cue: self.cue,
        }
    }

    /// True when the output is silent and will stay so until something is triggered.
    pub fn is_idle(&self) -> bool {
        self.sample.is_none()
            || (self.active.is_none()
                && self.tail.is_none()
                && !self.controls.motor
                && self.vel.abs() < 1e-6 * self.ratio
                && (self.offset_target() - self.offset[1]).abs() < 1e-3
                && self.dc[0][1].abs() + self.dc[1][1].abs() < 1e-6)
    }

    // ---- triggers -----------------------------------------------------------------------------

    pub fn note_on(&mut self, key: u8) {
        let program = Arc::clone(&self.program);
        let in_zone = |base: u8, len: usize| key.checked_sub(base).map(usize::from).filter(|&i| i < len);
        if let Some(i) = in_zone(program.move_base, program.moves.len()) {
            self.start_move(i, key);
        } else if let Some(i) = in_zone(program.cue_base, program.cues.len().min(MAX_CUES)) {
            self.select_cue(i);
        }
    }

    pub fn note_off(&mut self, key: u8) {
        let Some(active) = &mut self.active else { return };
        if active.key != key {
            return;
        }
        active.held = false;
        if self.program.moves[active.index].mode == KeyMode::Gate {
            self.release();
        }
    }

    /// Raw MIDI: notes, the hand CC and the pitch wheel.
    pub fn midi(&mut self, data: [u8; 3]) {
        let [status, d1, d2] = data;
        match status & 0xF0 {
            0x90 if d2 > 0 => self.note_on(d1),
            0x80 | 0x90 => self.note_off(d1),
            0xB0 => match d1 {
                // All sound off, all notes off.
                120 | 123 => self.stop_move(),
                // Unipolar: a wheel or fader at rest (0) leaves the record alone.
                cc if Some(cc) == self.program.hand_cc => self.midi_hand = f32::from(d2.min(127)) / 127.0,
                _ => {}
            },
            0xE0 if self.program.bend_hand => {
                let value = (i32::from(d2) << 7 | i32::from(d1)) - 8192;
                self.midi_hand = (value as f32 / 8191.0).clamp(-1.0, 1.0);
            }
            _ => {}
        }
    }

    /// Makes cue `index` the current one and moves the needle (or the running move) onto it.
    pub fn select_cue(&mut self, index: usize) {
        let Some(&seconds) = self.program.cues.get(index) else { return };
        self.cue = index;
        let target = seconds * self.source_rate;
        if self.active.is_some() {
            self.jump_by(target - self.anchor);
        } else {
            self.jump_by(target - self.base);
            if !self.controls.motor {
                self.base_vel = 0.0;
            }
        }
    }

    /// Moves the needle to an absolute position in seconds, click-free.
    pub fn seek(&mut self, seconds: f64) {
        if seconds.is_finite() {
            self.jump_by(seconds * self.source_rate - self.base);
        }
    }

    pub fn start_move(&mut self, index: usize, key: u8) {
        self.begin_move(index, key, true);
    }

    /// Like [`Engine::start_move`], but the move starts from wherever the needle is, even if it
    /// would normally jump to the cue first.
    pub fn start_move_here(&mut self, index: usize, key: u8) {
        self.begin_move(index, key, false);
    }

    fn begin_move(&mut self, index: usize, key: u8, honor_cue: bool) {
        let Some(mv) = self.program.moves.get(index) else { return };
        let (from_cue, start) = (mv.from_cue, f64::from(mv.motion_at(0.0)) * self.throw(mv));
        if from_cue && honor_cue {
            if let Some(&seconds) = self.program.cues.get(self.cue) {
                self.jump_by(seconds * self.source_rate - self.base);
            }
        }
        self.anchor = self.base - start;
        self.active = Some(Active { index, key, phase: 0.0, held: true });
    }

    /// Lets go of the record immediately.
    pub fn stop_move(&mut self) {
        if self.active.is_some() {
            self.release();
        }
    }

    // ---- audio --------------------------------------------------------------------------------

    /// Renders `left.len().min(right.len())` frames. `bpm` drives move timing.
    pub fn process(&mut self, left: &mut [f32], right: &mut [f32], bpm: f64) {
        let frames = left.len().min(right.len());
        let (left, right) = (&mut left[..frames], &mut right[..frames]);
        let Some(sample) = self.sample.clone() else {
            left.fill(0.0);
            right.fill(0.0);
            return;
        };
        let program = Arc::clone(&self.program);
        let channels = sample.channels();
        let c = self.controls;

        if c.motor != self.motor_was_on {
            self.motor_was_on = c.motor;
            self.spin_coef = self.coef(if c.motor { MOTOR_START_TIME } else { MOTOR_STOP_TIME });
        }
        let bpm = if bpm.is_finite() { bpm.clamp(20.0, 999.0) } else { 120.0 };
        let phase_scale = bpm / (60.0 * self.sample_rate);
        let k_ctl = self.coef(CONTROL_SMOOTH_TIME) as f32;
        let k_off = self.coef(OFFSET_SMOOTH_TIME);
        let fader_step = (1.0 / (FADER_TIME * self.sample_rate)) as f32;
        let tail_step = (1.0 / (JUMP_FADE_TIME * self.sample_rate)) as f32;
        let dc_r = (1.0 - std::f64::consts::TAU * DC_BLOCK_HZ / self.sample_rate) as f32;
        // Spring stiffness per sample; the clamp keeps the integrator stable at low sample rates.
        let spring_time = WEIGHT_MIN_TIME * WEIGHT_RANGE.powf(f64::from(c.weight.clamp(0.0, 1.0)));
        let w = (1.0 / (spring_time * self.sample_rate)).min(0.5);
        let offset_target = self.offset_target();
        let motor_vel_scale = if c.motor { self.ratio } else { 0.0 };
        let max_free_vel = 4.0 * self.ratio;
        let spin_floor = self.ratio / (SPIN_FLOOR_TIME * self.sample_rate);

        for i in 0..frames {
            let s = &mut self.smoothed;
            s.speed += (c.speed - s.speed) * k_ctl;
            s.depth += (c.depth - s.depth) * k_ctl;
            s.cut += (c.cut - s.cut) * k_ctl;
            s.pitch += (c.pitch - s.pitch) * k_ctl;
            s.volume += (c.volume - s.volume) * k_ctl;
            let s = *s;
            self.offset[0] += (offset_target - self.offset[0]) * k_off;
            self.offset[1] += (self.offset[0] - self.offset[1]) * k_off;

            let mut gate = 1.0f32;
            if let Some(mut a) = self.active {
                let mv = &program.moves[a.index];
                let throw = f64::from(mv.stroke_s) * self.source_rate * f64::from(s.depth);
                a.phase += phase_scale * f64::from(s.speed.max(0.0)) / f64::from(mv.length_beats);
                let mut finished = false;
                if a.phase >= 1.0 {
                    if a.held && mv.mode != KeyMode::OneShot {
                        a.phase = a.phase.fract();
                        // The record cannot teleport: a move that ends elsewhere carries on from there.
                        self.anchor += f64::from(mv.net) * throw;
                    } else {
                        a.phase = 1.0;
                        finished = true;
                    }
                }
                self.base = self.anchor + f64::from(mv.motion_at(a.phase)) * throw;
                gate = 1.0 - s.cut.clamp(0.0, 1.0) * (1.0 - mv.fader_at(a.phase));
                self.active = Some(a);
                if finished {
                    self.active = None;
                    self.base_vel = self.vel.clamp(-max_free_vel, max_free_vel);
                    self.spin_coef = self.coef(RELEASE_TIME);
                }
            } else {
                // Exponential approach plus a constant pull, so the platter reaches its speed (and
                // a full stop) in finite time instead of creeping forever.
                let diff = f64::from(s.pitch) * motor_vel_scale - self.base_vel;
                let step = diff * self.spin_coef;
                self.base_vel += step + (diff - step).clamp(-spin_floor, spin_floor);
                self.base += self.base_vel;
            }

            let target = self.base + self.offset[1];
            let target_vel = target - self.target_prev;
            self.target_prev = target;
            self.vel += w * w * (target - self.pos) + 2.0 * w * (target_vel - self.vel);
            self.pos += self.vel;

            let [mut l, mut r] = self.sinc.read(channels, self.pos, self.vel);
            if let Some(tail) = &mut self.tail {
                let [tl, tr] = self.sinc.read(channels, tail.pos, tail.vel);
                l += (tl - l) * tail.gain;
                r += (tr - r) * tail.gain;
                tail.pos += tail.vel;
                tail.gain -= tail_step;
                if tail.gain <= 0.0 {
                    self.tail = None;
                }
            }

            // A record held still reads a constant; block it before the fader can chop it into clicks.
            for (state, x) in self.dc.iter_mut().zip([&mut l, &mut r]) {
                let y = *x - state[0] + dc_r * state[1];
                state[0] = *x;
                state[1] = if y.abs() < 1e-20 { 0.0 } else { y };
                *x = y;
            }

            self.fader += (gate - self.fader).clamp(-fader_step, fader_step);
            let gain = self.fader * s.volume;
            left[i] = l * gain;
            right[i] = r * gain;
        }

        if !(self.pos.is_finite() && self.vel.is_finite() && self.base.is_finite()) {
            self.reset();
        }
    }

    // ---- internals ----------------------------------------------------------------------------

    /// Where nudge and hand want the needle, relative to the base, in source samples.
    fn offset_target(&self) -> f64 {
        let c = &self.controls;
        let hand = f64::from((c.hand + self.midi_hand).clamp(-1.0, 1.0));
        (f64::from(c.nudge.clamp(-1.0, 1.0)) * f64::from(self.program.nudge_range)
            + hand * f64::from(self.program.hand_range))
            * self.source_rate
    }

    fn coef(&self, seconds: f64) -> f64 {
        1.0 - (-1.0 / (seconds * self.sample_rate)).exp()
    }

    /// Full displacement of `mv` at motion value 1, in source samples, at the current depth.
    fn throw(&self, mv: &CompiledMove) -> f64 {
        f64::from(mv.stroke_s) * self.source_rate * f64::from(self.smoothed.depth)
    }

    fn release(&mut self) {
        self.active = None;
        let limit = 4.0 * self.ratio;
        self.base_vel = self.vel.clamp(-limit, limit);
        self.spin_coef = self.coef(RELEASE_TIME);
    }

    /// Shifts the whole platter state by `delta` source samples, crossfading from the old spot.
    fn jump_by(&mut self, delta: f64) {
        if !delta.is_finite() || delta == 0.0 {
            return;
        }
        if delta.abs() >= 1.0 && self.sample.is_some() {
            self.tail = Some(Tail { pos: self.pos, vel: self.vel, gain: 1.0 });
        }
        self.base += delta;
        self.anchor += delta;
        self.pos += delta;
        self.target_prev += delta;
    }

    /// Hard-sets the needle to `position` (source samples), at rest.
    fn park(&mut self, position: f64) {
        self.base = position;
        self.anchor = position;
        self.base_vel = 0.0;
        self.target_prev = position + self.offset[1];
        self.pos = self.target_prev;
        self.vel = 0.0;
        self.fader = 1.0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::moves::factory_moves;

    const SR: f64 = 48_000.0;

    fn sine_sample(seconds: f64, rate: f64) -> Arc<SampleData> {
        let n = (seconds * rate) as usize;
        let data: Vec<f32> = (0..n).map(|i| (std::f64::consts::TAU * 440.0 * i as f64 / rate).sin() as f32 * 0.5).collect();
        Arc::new(SampleData::new(vec![data.clone(), data], rate))
    }

    fn program() -> Arc<Program> {
        Arc::new(Program {
            cues: vec![1.0, 2.0, 3.0],
            moves: factory_moves().iter().map(|m| m.compile()).collect(),
            ..Program::default()
        })
    }

    fn engine() -> Engine {
        let mut e = Engine::new(SR);
        e.set_program(program());
        e.set_sample(Some(sine_sample(5.0, 44_100.0)));
        e
    }

    fn run(e: &mut Engine, seconds: f64) -> Vec<f32> {
        let mut out = Vec::new();
        let mut left = [0.0f32; 64];
        let mut right = [0.0f32; 64];
        for _ in 0..(seconds * SR / 64.0).ceil() as usize {
            e.process(&mut left, &mut right, 120.0);
            assert!(left.iter().chain(&right).all(|v| v.is_finite() && v.abs() < 4.0));
            out.extend_from_slice(&left);
        }
        out
    }

    fn peak(x: &[f32]) -> f32 {
        x.iter().fold(0.0, |m, v| m.max(v.abs()))
    }

    #[test]
    fn silent_without_sample_or_motion() {
        let mut e = Engine::new(SR);
        assert!(e.is_idle());
        assert_eq!(peak(&run(&mut e, 0.1)), 0.0);
        let mut e = engine();
        assert!(peak(&run(&mut e, 0.2)) < 1e-4);
        assert!(e.is_idle());
    }

    #[test]
    fn motor_plays_at_normal_speed_and_pitch() {
        let mut e = engine();
        e.controls.motor = true;
        run(&mut e, 1.0);
        let before = e.telemetry().position;
        let out = run(&mut e, 1.0);
        let t = e.telemetry();
        assert!((t.position - before - 1.0).abs() < 2e-3, "advanced {}", t.position - before);
        assert!((t.speed - 1.0).abs() < 1e-3);
        assert!((peak(&out) - 0.5).abs() < 0.01);
        // 440 Hz in, 440 Hz out despite the 44.1k -> 48k rate difference.
        let crossings = out.windows(2).filter(|w| w[0] <= 0.0 && w[1] > 0.0).count();
        assert!((crossings as i64 - 440).abs() <= 2, "{crossings} cycles");

        e.controls.pitch = 0.5;
        run(&mut e, 1.5);
        assert!((e.telemetry().speed - 0.5).abs() < 1e-3);
        e.controls.motor = false;
        run(&mut e, 1.5);
        assert!(e.telemetry().speed.abs() < 1e-6, "the platter comes to a complete stop");
        assert!(e.is_idle());
    }

    #[test]
    fn a_move_scratches_and_comes_back() {
        let mut e = engine();
        e.note_on(36 + 1); // cue 2 at 2.0 s
        e.note_on(60); // Baby
        assert_eq!(e.telemetry().active_move, Some(0));
        e.note_off(60);
        // One beat at 120 bpm is 0.5 s.
        let out = run(&mut e, 0.25);
        let mid = e.telemetry();
        assert!(mid.position > 2.1, "needle should be ahead of the cue mid-move: {}", mid.position);
        assert!(peak(&out) > 0.2);
        run(&mut e, 0.5);
        let end = e.telemetry();
        assert_eq!(end.active_move, None);
        assert!((end.position - 2.0).abs() < 5e-3, "back on the cue: {}", end.position);
        run(&mut e, 0.5);
        assert!(e.is_idle());
    }

    #[test]
    fn loop_repeats_while_held_and_gate_stops_on_release() {
        let mut e = engine();
        e.note_on(60);
        run(&mut e, 1.6);
        assert_eq!(e.telemetry().active_move, Some(0), "still looping while held");
        e.note_off(60);
        run(&mut e, 0.5);
        assert_eq!(e.telemetry().active_move, None);

        let mut defs = factory_moves();
        defs[0].mode = KeyMode::Gate;
        let mut e = engine();
        e.set_program(Arc::new(Program { moves: defs.iter().map(|m| m.compile()).collect(), ..Program::default() }));
        e.note_on(60);
        run(&mut e, 0.1);
        e.note_off(60);
        assert_eq!(e.telemetry().active_move, None);
    }

    #[test]
    fn depth_speed_and_cut_change_the_move() {
        let travel = |depth: f32, speed: f32| {
            let mut e = engine();
            e.controls.depth = depth;
            e.controls.speed = speed;
            run(&mut e, 0.05);
            e.note_on(60);
            run(&mut e, 0.25 / f64::from(speed));
            e.telemetry().position - 1.0
        };
        let normal = travel(1.0, 1.0);
        assert!((normal - 0.170).abs() < 0.01, "Baby throws 170 ms: {normal}");
        assert!((travel(2.0, 1.0) - 2.0 * normal).abs() < 0.02);
        assert!((travel(-1.0, 1.0) + normal).abs() < 0.01);
        assert!((travel(1.0, 2.0) - normal).abs() < 0.01);

        // Transform gates the sound; with Cut at 0 the fader stays open.
        let level = |cut: f32| {
            let mut e = engine();
            e.controls.cut = cut;
            run(&mut e, 0.05);
            e.note_on(60 + 3);
            let out = run(&mut e, 0.9);
            out.iter().map(|v| v * v).sum::<f32>()
        };
        assert!(level(1.0) < 0.75 * level(0.0));
    }

    #[test]
    fn jumps_are_click_free() {
        let mut e = engine();
        e.controls.motor = true;
        let mut last = *run(&mut e, 0.3).last().unwrap();
        let mut worst = 0.0f32;
        for step in 0..40 {
            e.note_on(36 + (step % 3) as u8);
            for v in run(&mut e, 0.02) {
                worst = worst.max((v - last).abs());
                last = v;
            }
        }
        // A 440 Hz sine at 0.5 moves at most ~0.03 per sample; a hard cut would jump by up to 1.0.
        assert!(worst < 0.05, "largest sample-to-sample step {worst}");
        assert_eq!(e.telemetry().cue, 0);
    }

    #[test]
    fn a_move_started_here_ignores_its_cue() {
        let from_cue = |here: bool| {
            let mut e = engine();
            assert!(e.program().moves[0].from_cue, "Baby starts from the cue");
            e.seek(4.0);
            run(&mut e, 0.05);
            if here {
                e.start_move_here(0, 60);
            } else {
                e.start_move(0, 60);
            }
            run(&mut e, 0.05);
            e.telemetry().position
        };
        assert!((from_cue(false) - 1.0).abs() < 0.3, "jumped to the first cue, at 1 s");
        assert!((from_cue(true) - 4.0).abs() < 0.3, "stayed at the needle");
    }

    #[test]
    fn hand_and_nudge_move_the_needle() {
        let mut e = engine();
        e.controls.hand = 1.0;
        let out = run(&mut e, 0.5);
        assert!(peak(&out) > 0.05, "pushing the record makes sound");
        assert!((e.telemetry().position - 1.5).abs() < 5e-3);
        e.controls.hand = 0.0;
        e.controls.nudge = -0.25;
        run(&mut e, 0.5);
        assert!((e.telemetry().position - 0.75).abs() < 5e-3);

        e.controls.nudge = 0.0;
        e.midi([0xE0, 0x7F, 0x7F]); // pitch wheel fully up
        run(&mut e, 0.5);
        assert!((e.telemetry().position - 1.5).abs() < 5e-3);
        e.midi([0xE0, 0, 0x40]); // centred
        run(&mut e, 0.5);
        assert!((e.telemetry().position - 1.0).abs() < 5e-3);
        e.midi([0xB0, 1, 127]); // mod wheel is the default hand CC
        run(&mut e, 0.5);
        assert!((e.telemetry().position - 1.5).abs() < 5e-3);
        e.midi([0xB0, 1, 0]);
        run(&mut e, 0.5);
        assert!((e.telemetry().position - 1.0).abs() < 5e-3);
    }

    #[test]
    fn survives_program_and_sample_swaps_mid_move() {
        let mut e = engine();
        e.note_on(60 + 5);
        run(&mut e, 0.1);
        e.set_program(Arc::new(Program::default()));
        assert_eq!(e.telemetry().active_move, None);
        run(&mut e, 0.1);
        e.set_program(program());
        e.note_on(62);
        run(&mut e, 0.1);
        assert!(e.set_sample(None).is_some());
        assert_eq!(peak(&run(&mut e, 0.1)), 0.0);
        e.note_on(200);
        e.note_off(3);
        e.select_cue(99);
        e.start_move(99, 0);
        e.seek(f64::NAN);
    }
}
