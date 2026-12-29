//! Notes in, sound out.
//!
//! Everything is allocated when the engine is made; after that nothing allocates, frees, waits or panics. What comes
//! out does not depend on how the caller cuts the time into blocks: strokes land at their frame, and all that is
//! worked out now and then is worked out every [`FRAMES`] frames by the engine's own clock. What one piece does to
//! another travels through the air, for longer than that, and so is always known in time.

use crate::hands::{Hand, Stroke, Waiting};
use crate::keys::{act_of, Act};
use crate::mics::{Mics, MICS, OVERHEADS, ROOM};
use crate::params::{self as p, on, Values, COUNT, TABLE};
use crate::pieces::{self, Kit, CRASHES, HATS, KICK, PIECES, RIDE, SNARE, SPLASH, TOMS};
use crate::telemetry::Telemetry;
use drum_synth::stand::{Heard, Pedal, Push, StandCymbal, StandDrum, StandHat, StandStick, FRAMES};
use drum_synth::Hit;
use dsp_kit::filter::{Svf, SvfCoefs};

/// The main mix, and each microphone (the toms, the pair above and the pair in the room are stereo).
pub const OUTPUTS: usize = 1 + MICS;
pub const OUTPUT_NAMES: [&str; OUTPUTS] = ["Main", "Kick", "Snare", "Hats", "Toms", "Overheads", "Room"];

/// Seconds between the two strokes of a flam, and how soft the first is.
const FLAM: f64 = 0.024;
const GRACE: f32 = 0.42;
/// How far the foot is off for the half open and the open hat.
const HALF: f32 = 0.45;
const OPEN: f32 = 0.85;
/// Seconds a pressed stroke lasts at most, and newtons it is pressed with.
const PRESSED: f32 = 0.12;
const PRESS: f32 = 6.0;
/// Seconds in which a hand stops a cymbal.
const HUSH: f32 = 0.09;
/// Share of the knock of a cross-stick that goes into the head.
const CROSS: f32 = 0.15;
/// What a unit of a neighbour's close sound does with Buzz at full: metres by which it shifts the head under the
/// snare's wires, newtons on the heads.
const SHIFT: f32 = 1.45e-3;
const SHAKE: f32 = 1.0;
/// Newtons under which nobody hears what is shaken.
const FAINT: f32 = 1e-3;
/// Milliseconds the sound of a neighbour takes to get there.
const AWAY: f64 = 0.002;
/// Hz between which a head follows the air.
const FOLLOWS: (f64, f64) = (90.0, 450.0);

/// A note as the host names it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Note {
    pub key: u8,
    pub channel: u8,
    pub id: Option<u32>,
}

/// Which notes an event is about. What is not given matches all.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Who {
    pub key: Option<u8>,
    pub channel: Option<u8>,
    pub id: Option<u32>,
}

impl Who {
    pub fn key(key: u8) -> Self {
        Self { key: Some(key), ..Self::default() }
    }

    pub fn is(&self, note: &Note) -> bool {
        self.key.is_none_or(|key| key == note.key)
            && self.channel.is_none_or(|channel| channel == note.channel)
            && (self.id.is_none() || note.id.is_none() || self.id == note.id)
    }
}

/// A gain on its way through one stretch of [`FRAMES`] frames, from the frame it is asked at.
#[derive(Clone, Copy, Debug)]
pub struct Ramp {
    from: f32,
    step: f32,
    pos: usize,
}

impl Ramp {
    pub fn still(gain: f32) -> Self {
        Self { from: gain, step: 0.0, pos: 0 }
    }

    #[inline]
    pub fn at(&self, i: usize) -> f32 {
        self.from + self.step * (self.pos + i + 1) as f32
    }
}

/// A gain that follows what is set within some milliseconds.
#[derive(Clone, Copy, Debug, Default)]
struct Fader {
    now: f32,
    step: f32,
}

impl Fader {
    fn put(&mut self, gain: f32) {
        (self.now, self.step) = (gain, 0.0);
    }

    /// Once every [`FRAMES`] frames.
    fn aim(&mut self, gain: f32, ease: f32) {
        self.now += self.step * FRAMES as f32;
        self.step = if (gain - self.now).abs() < 1e-6 { (gain - self.now) / FRAMES as f32 } else { ease * (gain - self.now) / FRAMES as f32 };
    }

    fn from(&self, pos: usize) -> Ramp {
        Ramp { from: self.now, step: self.step, pos }
    }
}

/// The gains that move while the kit plays.
#[derive(Clone, Copy, Default)]
struct Faders {
    pieces: [Fader; PIECES],
    /// The four close microphones together, the pair above, the room.
    mics: [Fader; 3],
    bleed: Fader,
    volume: Fader,
}

/// What shakes a head: the close sound of others, some milliseconds late, the slow part of it.
struct Shaken {
    filter: Svf,
    /// The next [`FRAMES`] frames of it, newtons.
    push: [f32; FRAMES],
}

pub struct Engine {
    rate: f64,
    values: Values,
    /// The kit as last built, and whether the values have changed since.
    kit: Kit,
    stale: bool,
    kick: StandDrum,
    snare: StandDrum,
    toms: [StandDrum; 4],
    stick: StandStick,
    hats: StandHat,
    crashes: [StandCymbal; 2],
    ride: StandCymbal,
    splash: StandCymbal,
    mics: Mics,
    /// Snare, then the toms.
    shaken: [Shaken; 5],
    band: SvfCoefs,
    away: usize,
    faders: Faders,
    ease: f32,
    waiting: Waiting,
    hands: [Hand; PIECES],
    count: u32,
    /// The keys that do something when they are let go, while they are down.
    half: Option<Note>,
    buzzing: Option<Note>,
    /// Where Hat Foot was when it last moved the hats.
    foot: f32,
    /// Frames since the start.
    now: u64,
    strokes: [(u32, f32); PIECES],
    peak: [f32; 2],
}

impl Engine {
    pub fn new(sample_rate: f64) -> Self {
        let rate = if sample_rate.is_finite() { sample_rate.clamp(16_000.0, 384_000.0) } else { 48_000.0 };
        let values = p::defaults();
        let middle = (FOLLOWS.0 * FOLLOWS.1).sqrt();
        let mut engine = Self {
            rate,
            values,
            kit: Kit::new(&values),
            stale: false,
            kick: StandDrum::new(rate, 0),
            snare: StandDrum::new(rate, 1),
            toms: std::array::from_fn(|i| StandDrum::new(rate, 2 + i as u32)),
            stick: StandStick::new(rate),
            hats: StandHat::new(rate),
            crashes: std::array::from_fn(|_| StandCymbal::new(rate)),
            ride: StandCymbal::new(rate),
            splash: StandCymbal::new(rate),
            mics: Mics::new(rate),
            shaken: std::array::from_fn(|_| Shaken { filter: Svf::default(), push: [0.0; FRAMES] }),
            band: SvfCoefs::new(middle, middle / (FOLLOWS.1 - FOLLOWS.0), rate),
            away: ((AWAY * rate) as usize).max(FRAMES),
            faders: Faders::default(),
            ease: 1.0 - (-(FRAMES as f64) / (0.004 * rate)).exp() as f32,
            waiting: Waiting::default(),
            hands: [Hand::default(); PIECES],
            count: 0,
            half: None,
            buzzing: None,
            foot: 0.0,
            now: 0,
            strokes: [(0, 0.0); PIECES],
            peak: [0.0; 2],
        };
        engine.reset();
        engine
    }

    pub fn sample_rate(&self) -> f64 {
        self.rate
    }

    /// Everything as it was at the beginning, but for the parameters: silent, nobody has played yet.
    pub fn reset(&mut self) {
        self.kit = Kit::new(&self.values);
        self.stale = false;
        self.kick.lay(&self.kit.kick);
        self.snare.lay(&self.kit.snare);
        for (tom, sound) in self.toms.iter_mut().zip(&self.kit.toms) {
            tom.lay(sound);
        }
        self.stick.rest();
        self.hats.rest();
        self.cymbals().for_each(StandCymbal::rest);
        self.mics.reset();
        self.mics.set_room(self.values[p::ROOM_SIZE], self.values[p::ROOM_DECAY]);
        for s in &mut self.shaken {
            s.filter.reset();
            s.push = [0.0; FRAMES];
        }
        self.waiting.clear();
        self.hands = [Hand::default(); PIECES];
        (self.count, self.now, self.half, self.buzzing) = (0, 0, None, None);
        self.foot = self.values[p::HAT_FOOT];
        self.hats.foot(self.foot, Pedal::EASY);
        self.air();
        self.aim(true);
        self.peak = [0.0; 2];
    }

    fn cymbals(&mut self) -> impl Iterator<Item = &mut StandCymbal> {
        self.crashes.iter_mut().chain([&mut self.ride, &mut self.splash])
    }

    fn air(&mut self) {
        let db = self.values[p::CYMBALS_AIR];
        self.hats.air(db);
        self.cymbals().for_each(|c| c.air(db));
    }

    // ---- parameters ---------------------------------------------------------------------------

    pub fn values(&self) -> &Values {
        &self.values
    }

    /// Sets one parameter by its index. Anything is allowed; it is brought into range.
    pub fn set_value(&mut self, index: usize, value: f32) {
        if let (Some(v), Some(param)) = (self.values.get_mut(index), TABLE.get(index)) {
            let value = param.spec.sanitize(value);
            self.stale |= *v != value;
            *v = value;
        }
    }

    pub fn set_values(&mut self, values: &Values) {
        for (i, v) in values.iter().enumerate().take(COUNT) {
            self.set_value(i, *v);
        }
    }

    /// Brings the kit up to date with the values, for the strokes to come.
    fn refresh(&mut self) {
        if !std::mem::take(&mut self.stale) {
            return;
        }
        let kit = Kit::new(&self.values);
        // A drum that nobody has struck yet, or that is silent, is set up anew, so that it answers as it is now.
        if self.snare.idle() && kit.snare != self.kit.snare {
            self.snare.lay(&kit.snare);
        }
        for ((tom, new), old) in self.toms.iter_mut().zip(&kit.toms).zip(&self.kit.toms) {
            if tom.idle() && new != old {
                tom.lay(new);
            }
        }
        self.kit = kit;
        self.air();
    }

    /// Sends the faders to where the values say, or puts them there.
    fn aim(&mut self, now: bool) {
        let v = &self.values;
        let levels: [usize; PIECES] = std::array::from_fn(|i| match i {
            KICK => p::KICK_LEVEL,
            SNARE => p::SNARE_LEVEL,
            HATS => p::HATS_LEVEL,
            i if i >= CRASHES => p::CYMBALS_LEVEL,
            _ => p::TOMS_LEVEL,
        });
        let pieces = levels.iter().zip(pieces::TRIMS).map(|(at, trim)| p::gain(v[*at] + trim));
        let mics = [p::MIC_CLOSE, p::MIC_OVER, p::MIC_ROOM].map(|at| p::gain(v[at]));
        let rest = [v[p::BLEED], p::gain(v[p::VOLUME])];
        let f = &mut self.faders;
        let faders = f.pieces.iter_mut().chain(&mut f.mics).chain([&mut f.bleed, &mut f.volume]);
        for (fader, gain) in faders.zip(pieces.chain(mics).chain(rest)) {
            if now {
                fader.put(gain);
            } else {
                fader.aim(gain, self.ease);
            }
        }
    }

    // ---- notes --------------------------------------------------------------------------------

    /// `velocity` in 0..=1. A key that plays nothing is ignored.
    pub fn note_on(&mut self, note: Note, velocity: f32) {
        let Some(act) = act_of(note.key) else { return };
        let velocity = if velocity.is_finite() { velocity.clamp(0.0, 1.0) } else { 0.0 };
        if velocity <= 0.0 {
            return self.note_off(Who { key: Some(note.key), channel: Some(note.channel), id: note.id });
        }
        match act {
            Act::HatHalf => self.half = Some(note),
            Act::Buzz => self.buzzing = Some(note),
            _ => {}
        }
        match act {
            Act::Flam => {
                self.play(Act::Flam, velocity * GRACE, 0.0);
                self.play(Act::Snare, velocity, FLAM);
            }
            _ => self.play(act, velocity, 0.0),
        }
    }

    /// Drums ring on; only the half open hats and the pressed stroke end with their key.
    pub fn note_off(&mut self, who: Who) {
        if self.half.is_some_and(|n| who.is(&n)) {
            self.half = None;
            self.hats.foot(self.values[p::HAT_FOOT], Pedal::EASY);
        }
        if self.buzzing.is_some_and(|n| who.is(&n)) {
            self.buzzing = None;
            self.snare.let_go();
        }
    }

    /// Hands on everything: silence within a tenth of a second.
    pub fn all_off(&mut self) {
        self.note_off(Who::default());
        self.waiting.clear();
        self.hush();
        self.hats.foot(0.0, Pedal::EASY);
    }

    /// A stroke `late` seconds from now, by the hand whose turn it is.
    fn play(&mut self, act: Act, velocity: f32, late: f64) {
        self.count = self.count.wrapping_add(1);
        let seed = scramble(self.count ^ (self.values[p::SEED] as u32).wrapping_mul(0x9e37_79b9));
        let unit = |salt: u32| (scramble(seed ^ salt) >> 8) as f32 / 16_777_216.0;
        let mut stroke = Stroke { act, velocity, aside: 0.0, seed };
        let mut at = self.now + (late * self.rate).round() as u64;
        if let Some(piece) = act.piece().filter(|_| act.by_hand()) {
            let (force, aside, seconds) = self.hands[piece].next(at, self.rate, self.values[p::HANDS], unit(1));
            stroke.velocity *= force;
            stroke.aside = aside;
            at += (seconds * self.rate) as u64;
        }
        // Nobody hits twice with the same force, and least of all softly.
        stroke.velocity = (stroke.velocity * (1.0 + 0.12 * self.values[p::VARY] * (2.0 * unit(2) - 1.0))).clamp(0.01, 1.0);
        if at <= self.now || !self.waiting.put(at, stroke) {
            self.strike(stroke);
        }
    }

    fn strike(&mut self, s: Stroke) {
        self.refresh();
        let hit = Hit { velocity: s.velocity, tune: 0.0, vary: self.values[p::VARY], seed: s.seed };
        let (v, kit) = (s.velocity, &self.kit);
        let quick = Pedal { closing: 0.35, opening: 1.5 };
        match s.act.piece() {
            Some(SNARE) if s.act != Act::CrossStick => self.snare.bright(Kit::bright(v)),
            _ => {}
        }
        match s.act {
            Act::Kick => self.kick.strike(&kit.kick, &hit),
            Act::CrossStick => {
                self.stick.strike(&kit.stick, &hit);
                self.snare.wake();
            }
            Act::Snare | Act::Flam => self.snare.strike(&kit.snare_at(v, None, s.aside), &hit),
            // Hoop and head share the stick.
            Act::RimShot => self.snare.strike(&kit.snare_at(v, Some(kit.rim_shot()), s.aside), &Hit { velocity: 0.75 * v, ..hit }),
            Act::Buzz => {
                self.snare.strike(&kit.snare_at(0.6 * v, Some(0.0), s.aside), &Hit { velocity: 0.6 * v, ..hit });
                self.snare.buzz(PRESS * (0.4 + 0.6 * v), PRESSED);
            }
            Act::Tom(n) => self.toms[usize::from(n.min(3))].strike(&kit.tom_at(usize::from(n), v, s.aside), &hit),
            Act::Hat | Act::HatOpen | Act::HatHalf => {
                let (open, edge) = match s.act {
                    Act::Hat => (self.values[p::HAT_FOOT], 0.0),
                    Act::HatHalf => (HALF, 0.35),
                    _ => (OPEN, 0.2),
                };
                self.hats.foot(open, quick);
                self.hats.strike(&kit.hats_at(v, edge, s.aside), &hit);
            }
            Act::HatFoot => self.hats.clap(&kit.hats, &hit, false, Pedal::EASY),
            Act::HatSplash => self.hats.clap(&kit.hats, &hit, true, Pedal::EASY),
            Act::Crash(n) => {
                let n = usize::from(n.min(1));
                self.crashes[n].strike(&kit.crashes[n], &hit);
            }
            Act::Ride => self.ride.strike(&kit.ride_at(0.45, s.aside), &hit),
            Act::RideBell => self.ride.strike(&kit.ride_at(1.0, s.aside), &hit),
            Act::RideEdge => self.ride.strike(&kit.ride_at(0.05, s.aside), &hit),
            Act::Splash => self.splash.strike(&kit.splash, &hit),
            Act::Hush => self.hush(),
        }
        if let Some(piece) = s.act.piece() {
            self.strokes[piece] = (self.strokes[piece].0.wrapping_add(1), v);
        }
    }

    fn hush(&mut self) {
        self.cymbals().for_each(|c| c.hold(HUSH));
    }

    // ---- sound --------------------------------------------------------------------------------

    /// Nothing sounds, nothing is on its way and nothing waits.
    pub fn is_idle(&self) -> bool {
        self.waiting.next().is_none() && self.pieces_idle() && self.mics.idle()
    }

    fn pieces_idle(&self) -> bool {
        self.kick.idle()
            && self.snare.idle()
            && self.toms.iter().all(StandDrum::idle)
            && self.stick.idle()
            && self.hats.idle()
            && self.crashes.iter().chain([&self.ride, &self.splash]).all(StandCymbal::idle)
    }

    /// To compare with: every mode is worked out for as long as its piece is heard, not only while the mode is.
    pub fn keep_awake(&mut self, on: bool) {
        self.kick.keep_awake(on);
        self.snare.keep_awake(on);
        self.toms.iter_mut().for_each(|t| t.keep_awake(on));
        self.hats.keep_awake(on);
        self.cymbals().for_each(|c| c.keep_awake(on));
    }

    /// Modes that are being worked out just now: what the kit costs.
    pub fn modes(&self) -> usize {
        self.modes_of().iter().sum()
    }

    /// The same piece by piece.
    pub fn modes_of(&self) -> [usize; PIECES] {
        std::array::from_fn(|i| match i {
            KICK => self.kick.modes(),
            SNARE => self.snare.modes(),
            HATS => self.hats.modes(),
            RIDE => self.ride.modes(),
            SPLASH => self.splash.modes(),
            i if i >= CRASHES => self.crashes[i - CRASHES].modes(),
            i => self.toms[i - TOMS].modes(),
        })
    }

    pub fn telemetry(&mut self) -> Telemetry {
        Telemetry { strokes: self.strokes, foot: self.hats.open(), peak: std::mem::take(&mut self.peak) }
    }

    /// The main mix; both sides have the same length.
    pub fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        self.process_with(left, right, None);
    }

    /// The main mix, and for `direct` each microphone on its own (if Direct outs is on, else silence): all buffers as
    /// long as `left`. The main mix is the sum of the microphones, each times its fader, times the volume.
    pub fn process_with(&mut self, left: &mut [f32], right: &mut [f32], mut direct: Option<&mut [[&mut [f32]; 2]; MICS]>) {
        let frames = left.len().min(right.len());
        let send = on(&self.values, p::DIRECT);
        if let Some(outs) = direct.as_deref_mut() {
            outs.iter_mut().flatten().for_each(|x| x.fill(0.0));
        }
        let mut done = 0;
        while done < frames {
            while let Some(stroke) = self.waiting.due(self.now) {
                self.strike(stroke);
            }
            let pos = (self.now % FRAMES as u64) as usize;
            if pos == 0 {
                self.control();
            }
            let until = self.waiting.next().map_or(usize::MAX, |at| (at - self.now).min(1 << 30) as usize);
            let n = (FRAMES - pos).min(frames - done).min(until);
            let mut out = [[[0.0f32; FRAMES]; 2]; MICS];
            self.sound(pos, n, &mut out);
            let gains = self.faders.mics.map(|f| f.from(pos));
            let volume = self.faders.volume.from(pos);
            for (side, to) in [&mut left[done..done + n], &mut right[done..done + n]].into_iter().enumerate() {
                for (i, to) in to.iter_mut().enumerate() {
                    let close: f32 = out[..OVERHEADS].iter().map(|mic| mic[side][i]).sum();
                    let x = close * gains[0].at(i) + out[OVERHEADS][side][i] * gains[1].at(i) + out[ROOM][side][i] * gains[2].at(i);
                    *to = x * volume.at(i);
                    self.peak[side] = self.peak[side].max(to.abs());
                }
            }
            if let (Some(outs), true) = (direct.as_deref_mut(), send) {
                for (to, mic) in outs.iter_mut().zip(&out) {
                    for (to, x) in to.iter_mut().zip(mic) {
                        if let Some(to) = to.get_mut(done..done + n) {
                            to.copy_from_slice(&x[..n]);
                        }
                    }
                }
            }
            self.now += n as u64;
            done += n;
        }
    }

    /// Everything that is looked at once every [`FRAMES`] frames.
    fn control(&mut self) {
        self.refresh();
        self.aim(false);
        self.mics.set_room(self.values[p::ROOM_SIZE], self.values[p::ROOM_DECAY]);
        let foot = self.values[p::HAT_FOOT];
        if foot != self.foot {
            self.foot = foot;
            self.hats.foot(foot, Pedal::EASY);
        }
        let shaken: [bool; 5] = std::array::from_fn(|i| self.shake(i));
        self.kick.control(false);
        self.snare.control(shaken[0]);
        for (tom, shaken) in self.toms.iter_mut().zip(&shaken[1..]) {
            tom.control(*shaken);
        }
        self.stick.control();
        self.hats.control();
        self.cymbals().for_each(StandCymbal::control);
        self.mics.control();
    }

    /// Works out what shakes the snare (0) or a tom in the next frames; whether it is worth hearing.
    fn shake(&mut self, which: usize) -> bool {
        let shaken = &mut self.shaken[which];
        let by: &[usize] = if which == 0 { &[KICK, TOMS, TOMS + 1, TOMS + 2, TOMS + 3] } else { &[KICK, SNARE] };
        let amount = SHAKE * self.values[p::BUZZ];
        shaken.filter.flush();
        if !by.iter().any(|b| self.mics.sounded(*b)) && shaken.push[FRAMES - 1].abs() < 1e-9 {
            shaken.push = [0.0; FRAMES];
            return false;
        }
        let mut most = 0.0f32;
        for (i, push) in shaken.push.iter_mut().enumerate() {
            let x: f32 = by.iter().filter(|b| self.mics.sounded(**b)).map(|b| self.mics.past(*b, self.away, i)).sum();
            *push = amount * shaken.filter.tick(&self.band, x).band_unity();
            most = most.max(push.abs());
        }
        most > FAINT
    }

    /// The next `n` frames, `pos` frames after the last [`Engine::control`].
    fn sound(&mut self, pos: usize, n: usize, out: &mut [[[f32; FRAMES]; 2]; MICS]) {
        let gains = self.faders.pieces.map(|f| f.from(pos));
        let mut heard = Heard::SILENT;
        let on = self.kick.run(n, &Push::NONE, &mut heard);
        self.mics.write(KICK, n, gains[KICK], on.then_some(&heard));

        // The stick across the snare is heard where the snare is.
        let mut push = Push::NONE;
        let (mut heard, mut knock) = (Heard::SILENT, Heard::SILENT);
        let knocked = self.stick.run(n, CROSS, &mut push, &mut knock);
        for (i, x) in self.shaken[0].push[pos..pos + n].iter().enumerate() {
            push.top[i] += x;
            push.wires[i] = x * (SHIFT / SHAKE);
        }
        let on = self.snare.run(n, &push, &mut heard) || knocked;
        if knocked {
            (0..n).for_each(|i| heard.add(i, [knock.near[i], knock.left[i], knock.right[i]]));
        }
        self.mics.write(SNARE, n, gains[SNARE], on.then_some(&heard));

        for (t, tom) in self.toms.iter_mut().enumerate() {
            let (mut push, mut heard) = (Push::NONE, Heard::SILENT);
            push.top[..n].copy_from_slice(&self.shaken[1 + t].push[pos..pos + n]);
            let on = tom.run(n, &push, &mut heard);
            self.mics.write(TOMS + t, n, gains[TOMS + t], on.then_some(&heard));
        }
        let mut heard = Heard::SILENT;
        let on = self.hats.run(n, &mut heard);
        self.mics.write(HATS, n, gains[HATS], on.then_some(&heard));
        for (c, cymbal) in self.crashes.iter_mut().chain([&mut self.ride, &mut self.splash]).enumerate() {
            let mut heard = Heard::SILENT;
            let on = cymbal.run(n, &mut heard);
            self.mics.write(CRASHES + c, n, gains[CRASHES + c], on.then_some(&heard));
        }
        self.mics.hear(n, self.faders.bleed.from(pos), out);
    }
}

/// A number into an unrelated one.
fn scramble(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb_352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846c_a68b);
    x ^ x >> 16
}
