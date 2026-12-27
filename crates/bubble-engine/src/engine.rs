//! Notes in, sound out.
//!
//! The way of the sound: the generator runs all the time; keys open its tones onto a bus; the bus
//! goes through the scanner, the percussion joins it, then come swell pedal, valves and tone, and
//! last the rotary speaker. Everything that is not worked out for each frame is worked out in
//! `steer`, every [`GRID`] frames counted from the reset.

use crate::combo::{self, Table, Voicing};
use crate::glide::{Chance, Glide};
use crate::keys::{Key, Touch};
use crate::params::{self, Values, BARS};
use crate::preamp::Preamp;
use crate::rotary::Rotary;
use crate::scanner::Scanner;
use crate::telemetry::Telemetry;
use crate::wheels::{self, WHEELS};
use crate::GRID;

/// Where the output begins to bend, and it never reaches 1.
const KNEE: f32 = 0.75;
/// Seconds of silence after which the way of the sound is no longer walked.
const SLEEP: f64 = 0.3;

/// The generator: a phase for every tone, one turn being 2^32.
pub(crate) struct Tones {
    pub combo: bool,
    pub sr: f32,
    /// At the last point of the grid, and by how much they move with each frame.
    pub base: [u32; combo::TONES],
    pub speed: [u32; combo::TONES],
    /// Which tables a tone of the combo plays.
    pub group: [u8; combo::TONES],
    pub voicing: Voicing,
    deep: Box<Table>,
    round: Box<Table>,
}

impl Tones {
    #[inline(always)]
    pub fn wheel(&self, wheel: u8) -> &Table {
        if wheel < 12 {
            &self.deep
        } else {
            &self.round
        }
    }

    /// The phase `at` frames after the last point of the grid, and its speed.
    #[inline(always)]
    pub fn phase(&self, tone: u8, offset: u32, away: u32, at: usize) -> (u32, u32) {
        let speed = self.speed[usize::from(tone)].wrapping_add(away);
        (self.base[usize::from(tone)].wrapping_add(offset).wrapping_add(speed.wrapping_mul(at as u32)), speed)
    }
}

pub struct Engine {
    pub(crate) sr: f64,
    /// The parameters, by their place in `params::TABLE`. Written by the owner at any time, read
    /// at the next point of the grid.
    pub values: Values,
    /// The same as last read, in range.
    pub(crate) v: Values,
    pub(crate) seen: Option<Values>,
    pub(crate) clock: usize,
    pub(crate) tones: Tones,
    /// The oscillators of the combo in units of 2^-32 of a turn, never wrapped, for the dividers.
    pub(crate) masters: [u64; 12],
    pub(crate) master_speed: [u64; 12],
    pub(crate) wander: [f64; 12],
    pub(crate) shake: f64,
    pub(crate) keys: Vec<Key>,
    pub(crate) touch: Touch,
    pub(crate) levels: [Glide; BARS],
    pub(crate) reed: Glide,
    pub(crate) leaks: [Glide; WHEELS],
    pub(crate) leaking: [f32; WHEELS],
    /// How much of each tone all keys together put on the busbars.
    pub(crate) carried: [f32; combo::TONES],
    /// Semitones: tuning and bend together. `tuned` is what the speeds were made for.
    pub(crate) bend: f32,
    pub(crate) pitch: Glide,
    pub(crate) tuned: Option<f32>,
    /// Rings from 1 down once struck, for all keys together.
    pub(crate) ring: f32,
    pub(crate) struck: Glide,
    pub(crate) loading: Glide,
    pub(crate) volume: Glide,
    /// Closes for a moment while the organ behind the keyboard is changed.
    pub(crate) gate: Glide,
    pub(crate) scanner: Scanner,
    pub(crate) preamp: Preamp,
    pub(crate) rotary: Rotary,
    pub(crate) chance: Chance,
    /// Frames nothing has been heard for, and whether that is long enough.
    pub(crate) quiet: usize,
    pub(crate) asleep: bool,
    peak: [f32; 2],
}

impl Engine {
    /// Allocates everything it will ever need.
    pub fn new(sample_rate: f64) -> Self {
        let sr = if sample_rate.is_finite() { sample_rate.clamp(8000.0, 768_000.0) } else { 48_000.0 };
        let table = |wheel: usize| combo::table(wheels::harmonics(wheel).iter().map(|h| (h.0, f64::from(h.1))));
        let quick = Glide::new(0.008, sr);
        let mut engine = Self {
            sr,
            values: params::defaults(),
            v: params::defaults(),
            seen: None,
            clock: 0,
            tones: Tones {
                combo: false,
                sr: sr as f32,
                base: [0; combo::TONES],
                speed: [0; combo::TONES],
                group: [0; combo::TONES],
                voicing: Voicing::new(sr),
                deep: table(0),
                round: table(WHEELS - 1),
            },
            masters: [0; 12],
            master_speed: [0; 12],
            wander: [0.0; 12],
            shake: 0.0,
            keys: (0..128).map(|_| Key::new(sr)).collect(),
            touch: Touch::default(),
            levels: [quick; BARS],
            reed: quick,
            leaks: [quick; WHEELS],
            leaking: [0.0; WHEELS],
            carried: [0.0; combo::TONES],
            bend: 0.0,
            pitch: Glide::new(0.004, sr),
            tuned: None,
            ring: 0.0,
            struck: quick,
            // Resistors do not take their time; this is only slow enough not to click.
            loading: Glide::new(0.0015, sr),
            volume: quick,
            gate: Glide::new(0.0012, sr),
            scanner: Scanner::new(sr),
            preamp: Preamp::new(sr),
            rotary: Rotary::new(sr),
            chance: Chance::new(),
            quiet: 0,
            asleep: false,
            peak: [0.0; 2],
        };
        engine.reset();
        engine
    }

    pub fn sample_rate(&self) -> f64 {
        self.sr
    }

    /// Silence at once, and everything where it was at the start: the same notes then sound the
    /// same to the last bit. The parameters stay.
    pub fn reset(&mut self) {
        self.clock = 0;
        self.seen = None;
        self.keys.iter_mut().for_each(Key::silence);
        self.chance = Chance::new();
        // The wheels stand anywhere, but always there.
        for base in &mut self.tones.base {
            *base = (self.chance.next() * 4_294_967_000.0) as u32;
        }
        for (master, wander) in self.masters.iter_mut().zip(&mut self.wander) {
            *master = (self.chance.next() * 1e18) as u64;
            *wander = f64::from(self.chance.next());
        }
        self.tones.speed.fill(0);
        self.master_speed.fill(0);
        self.shake = 0.0;
        self.bend = 0.0;
        self.tuned = None;
        self.ring = 0.0;
        self.scanner.reset();
        self.preamp.reset();
        self.rotary.reset();
        self.quiet = 0;
        self.asleep = false;
        self.peak = [0.0; 2];
    }

    // ---- playing ------------------------------------------------------------------------------

    /// A key goes down, `velocity` 0..=1.
    pub fn note_on(&mut self, key: u8, velocity: f32) {
        if key > 127 {
            return;
        }
        // The parameters may have been set after the last point of the grid, or never yet.
        if self.seen.is_none() {
            self.read_values(true);
        }
        let first = !self.keys.iter().any(|k| k.down);
        if first {
            // The percussion was charged while no key was down.
            self.ring = 1.0;
        }
        self.quiet = 0;
        self.asleep = false;
        let velocity = if velocity.is_finite() { velocity.clamp(0.0, 1.0) } else { 1.0 };
        self.keys[usize::from(key)].press(key, velocity, &self.tones, &self.touch, &mut self.chance);
    }

    pub fn note_off(&mut self, key: u8) {
        if let Some(k) = self.keys.get_mut(usize::from(key)) {
            k.release(&self.touch, &mut self.chance);
        }
    }

    /// Ends a note at once, whatever its release.
    pub fn choke(&mut self, key: u8) {
        if let Some(k) = self.keys.get_mut(usize::from(key)) {
            k.choke(&mut self.chance);
        }
    }

    pub fn all_notes_off(&mut self) {
        (0..128).for_each(|key| self.note_off(key));
    }

    /// Silence within a few milliseconds.
    pub fn all_off(&mut self) {
        (0..128).for_each(|key| self.choke(key));
    }

    /// The volume of one sounding note, 1 being as played (a note expression).
    pub fn note_volume(&mut self, key: u8, gain: f32) {
        if let Some(k) = self.keys.get_mut(usize::from(key)).filter(|_| gain.is_finite()) {
            k.set_volume(gain.clamp(0.0, 4.0));
        }
    }

    /// The tuning of one sounding note in semitones: its tones then leave the generator's.
    pub fn note_tuning(&mut self, key: u8, semitones: f32) {
        if let Some(k) = self.keys.get_mut(usize::from(key)).filter(|_| semitones.is_finite()) {
            k.tuning = semitones.clamp(-120.0, 120.0);
        }
    }

    /// The pitch wheel, -1..=1: it changes the speed of the motor.
    pub fn pitch_bend(&mut self, bend: f32) {
        self.bend = if bend.is_finite() { bend.clamp(-1.0, 1.0) } else { 0.0 };
    }

    /// What there is to draw; the peaks start anew.
    pub fn telemetry(&mut self) -> Telemetry {
        let rotors = self.rotary.rotors();
        Telemetry {
            peak: std::mem::take(&mut self.peak),
            place: rotors.map(|r| r.place as f32),
            speed: rotors.map(|r| (r.speed * self.sr) as f32),
            scanner: self.scanner.place(),
            percussion: if self.v[params::PERC_ON] >= 0.5 && !self.tones.combo { self.ring } else { 0.0 },
            keys: self.keys.iter().enumerate().fold(0, |bits, (i, k)| bits | u128::from(k.down) << i),
            sounding: !self.asleep && self.keys.iter().any(|k| k.sounding),
        }
    }

    // ---- sound --------------------------------------------------------------------------------

    /// Renders over what `left` and `right` hold. Any length.
    pub fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        let frames = left.len().min(right.len());
        let mut done = 0;
        while done < frames {
            if self.clock == 0 {
                self.steer();
            }
            let n = (GRID - self.clock).min(frames - done);
            self.piece(&mut left[done..done + n], &mut right[done..done + n]);
            self.clock = (self.clock + n) % GRID;
            done += n;
        }
    }

    /// Some frames between two points of the grid.
    fn piece(&mut self, l: &mut [f32], r: &mut [f32]) {
        let (n, at) = (l.len(), self.clock);
        if self.asleep {
            l.fill(0.0);
            r.fill(0.0);
            self.scanner.skip(n);
            self.rotary.skip(n);
            return;
        }
        let (mut bus, mut struck, mut ring) = ([0.0f32; GRID], [0.0f32; GRID], [0.0f32; GRID]);
        let (bus, struck, ring) = (&mut bus[..n], &mut struck[..n], &mut ring[..n]);
        for v in ring.iter_mut() {
            *v = self.ring;
            self.ring *= self.touch.percussion;
        }
        let percussion = self.v[params::PERC_ON] >= 0.5 || self.struck.now() > 0.0;
        for key in self.keys.iter_mut().filter(|k| k.sounding) {
            key.play(&self.tones, &self.levels, &self.reed, &self.touch, percussion, ring, at, bus, struck);
        }
        if !self.tones.combo {
            for (wheel, leak) in self.leaks.iter().enumerate().filter(|(_, l)| l.at(0) > 0.0 || l.now() > 0.0) {
                let (mut phase, speed) = self.tones.phase(wheel as u8, 0, 0, at);
                let table = self.tones.wheel(wheel as u8);
                for (i, v) in bus.iter_mut().enumerate() {
                    *v += combo::read(table, phase) * leak.at(at + i);
                    phase = phase.wrapping_add(speed);
                }
            }
        }
        self.scanner.process(bus);
        for (i, (v, s)) in bus.iter_mut().zip(&*struck).enumerate() {
            let at = at + i;
            *v = (*v + s * self.struck.at(at)) * self.loading.at(at) * self.gate.at(at);
        }
        self.preamp.process(bus, at);
        self.rotary.process(bus, l, r, at);
        for (i, (l, r)) in l.iter_mut().zip(r.iter_mut()).enumerate() {
            let volume = self.volume.at(at + i);
            (*l, *r) = (soft(*l * volume), soft(*r * volume));
            let sizes = [l.abs(), r.abs()];
            self.peak = [self.peak[0].max(sizes[0]), self.peak[1].max(sizes[1])];
            self.quiet = if sizes[0].max(sizes[1]) < 1e-6 { self.quiet + 1 } else { 0 };
        }
    }

    /// At a point of the grid: whether there is any use in going on.
    pub(crate) fn doze(&mut self) {
        self.asleep = self.quiet as f64 > SLEEP * self.sr && !self.keys.iter().any(|k| k.sounding);
    }
}

/// Straight up to the knee, then ever flatter: 1 is never reached. What is not a number is silence.
#[inline(always)]
fn soft(x: f32) -> f32 {
    let over = x.abs() - KNEE;
    if over > 0.0 {
        let room = 1.0 - KNEE;
        (KNEE + room * over / (over + room)).min(0.9999).copysign(x)
    } else if x.is_finite() {
        x
    } else {
        0.0
    }
}
