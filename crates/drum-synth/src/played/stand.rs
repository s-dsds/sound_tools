//! The played drums as things that stay. A [`crate::Voice`] is one blow on a drum made for it; what stands here
//! is one drum that is struck again and again: a second stroke lands on what still rings, hats follow a foot that
//! moves, wires lie on a head that other drums shake, and a hand can stop a cymbal.
//!
//! Every piece gives what its microphones get, one close to it and a pair above, without mixing them, and without
//! any of a [`Sound`]'s Mic, Drive and Level: those are the business of whoever stands the kit in a room.
//!
//! Call `control` once every [`FRAMES`] frames, on the caller's own clock, and `run` for what lies between, at
//! most [`FRAMES`] at a time, each time into a `heard` that is silent; how that is cut up changes nothing. Nothing
//! allocates after `new`.

use super::carry::Twin;
use super::contact::Contact;
use super::cymbal::{self, Cymbal};
use super::drum::Drum;
use super::hat::{self, Hat};
use super::stick::{self, Knock};
use super::{kick, snare, specs, tom, Rig, Stay};
use crate::dsp::{OnePoleLow, BLOCK, SILENCE};
use crate::voice::Strike;
use crate::{Hit, Model, Sound};

pub use super::bank::Heard;
pub use super::drum::Beside as Push;

/// Frames between two calls of `control`.
pub const FRAMES: usize = BLOCK;

/// How long a drum stays awake after others shook it, seconds.
const AWAKE: f64 = 0.05;

impl Push {
    pub const NONE: Self = Self { top: [0.0; BLOCK], wires: [0.0; BLOCK] };
}

/// Takes out of all three microphones what is under a piece's lowest note.
struct Thin([[OnePoleLow; 2]; 3]);

impl Thin {
    fn new(hz: f64, rate: f64) -> Self {
        Self([[OnePoleLow::new(hz, rate); 2]; 3])
    }

    fn run(&mut self, n: usize, heard: &mut Heard) {
        for ([a, b], x) in self.0.iter_mut().zip([&mut heard.near, &mut heard.left, &mut heard.right]) {
            for v in &mut x[..n] {
                let y = *v - a.tick(*v);
                *v = y - b.tick(y);
            }
        }
    }

    fn flush(&mut self) {
        self.0.iter_mut().flatten().for_each(OnePoleLow::flush);
    }
}

fn start_drum(rig: &mut Rig, sound: &Sound, strike: &Strike) -> Drum {
    let (v, mut rng) = (&sound.values, strike.rng);
    match sound.model {
        Model::PlayedKick => kick::start(rig, v, strike, &mut rng),
        Model::PlayedTom => tom::start(rig, v, strike, &mut rng),
        _ => snare::start(rig, v, strike, &mut rng),
    }
}

/// What tells drums of one kit apart that are set alike.
fn drum(which: u32) -> Stay {
    Stay { which: 0x5a1e ^ which.wrapping_mul(0x9e37_79b9), air: 0.0 }
}

/// Hz above which a drum gets brighter with force.
const BRIGHT: f64 = 2500.0;

/// More or less of what is high, moving there within some milliseconds.
struct Shelf {
    low: [OnePoleLow; 3],
    gain: f32,
    to: f32,
    ease: f32,
}

impl Shelf {
    fn new(rate: f64) -> Self {
        Self { low: [OnePoleLow::new(BRIGHT, rate); 3], gain: 0.0, to: 0.0, ease: 1.0 - (-1.0 / (0.002 * rate)).exp() as f32 }
    }

    fn run(&mut self, n: usize, heard: &mut Heard) {
        for i in 0..n {
            self.gain += (self.to - self.gain) * self.ease;
            for (low, x) in self.low.iter_mut().zip([&mut heard.near[i], &mut heard.left[i], &mut heard.right[i]]) {
                *x += self.gain * (*x - low.tick(*x));
            }
        }
    }
}

/// A kick, a snare or a tom.
pub struct StandDrum {
    twin: Twin,
    drum: Option<Drum>,
    thin: Thin,
    shelf: Shelf,
    which: u32,
    awake: bool,
    /// Control blocks without a push from outside, and how many of them send it to sleep.
    quiet: u32,
    patience: u32,
}

impl StandDrum {
    /// To compare with: every mode is worked out for as long as the piece is heard, not only while the mode is.
    pub fn keep_awake(&mut self, on: bool) {
        self.twin.keep(on);
    }

    /// `which` of the drums of a kit it is.
    pub fn new(sample_rate: f64, which: u32) -> Self {
        Self {
            twin: Twin::new(sample_rate),
            drum: None,
            thin: Thin::new(22.0, sample_rate),
            shelf: Shelf::new(sample_rate),
            which,
            awake: false,
            quiet: 0,
            patience: (AWAKE * sample_rate / BLOCK as f64) as u32,
        }
    }

    /// Sets it up without striking it, so that others can shake it: what rang in it is gone.
    pub fn lay(&mut self, sound: &Sound) {
        let sound = sound.sanitized();
        let hit = Hit { velocity: 0.0, ..Hit::default() };
        let mut new = start_drum(self.twin.next(drum(self.which)), &sound, &Strike::standing(&sound, &hit));
        new.untouched();
        self.twin.rest();
        self.twin.turn(|_, _| {});
        (self.drum, self.awake, self.quiet) = (Some(new), false, 0);
    }

    pub fn strike(&mut self, sound: &Sound, hit: &Hit) {
        let sound = sound.sanitized();
        let mut new = start_drum(self.twin.next(drum(self.which)), &sound, &Strike::standing(&sound, hit));
        let old = &mut self.drum;
        self.twin.turn(|rig, old_rig| {
            if let Some(old) = old {
                new.take_over(rig, old, old_rig);
            }
        });
        (self.drum, self.awake, self.quiet) = (Some(new), true, 0);
    }

    /// dB more of what is above some 2.5 kHz, for all it says from now on. Force drives a drum further up than its
    /// modes, which are the same however hard it is hit, can follow.
    pub fn bright(&mut self, db: f32) {
        self.shelf.to = 10f32.powf(db / 20.0) - 1.0;
    }

    /// The stick of the last stroke stays pressed on for `seconds` with so many newtons, and jumps.
    pub fn buzz(&mut self, newtons: f32, seconds: f32) {
        if let Some(blow) = self.drum.as_mut().map(Drum::blow) {
            *blow = blow.map(|b| b.buzzing(newtons, seconds));
        }
    }

    /// Ends that.
    pub fn let_go(&mut self) {
        if let Some(blow) = self.drum.as_mut().map(Drum::blow) {
            blow.iter_mut().for_each(Contact::let_go);
        }
    }

    /// Something is about to touch it that `control` could not know of.
    pub fn wake(&mut self) {
        (self.awake, self.quiet) = (self.drum.is_some(), 0);
    }

    /// `shaken` if something from outside will move it in the next [`FRAMES`] frames.
    pub fn control(&mut self, shaken: bool) {
        let Some(drum) = &mut self.drum else { return };
        if shaken {
            (self.awake, self.quiet) = (true, 0);
        } else {
            self.quiet = self.quiet.saturating_add(1);
        }
        if self.awake {
            self.awake = drum.control(self.twin.now()) > SILENCE || self.quiet < self.patience;
            self.thin.flush();
            self.shelf.low.iter_mut().for_each(OnePoleLow::flush);
        }
    }

    /// Adds nothing to `heard` and says so if it is asleep.
    pub fn run(&mut self, n: usize, push: &Push, heard: &mut Heard) -> bool {
        let n = n.min(BLOCK);
        let (Some(drum), true) = (&mut self.drum, self.awake) else { return false };
        drum.sound(self.twin.now(), n, Some(push), heard);
        self.twin.leave(n, heard);
        self.thin.run(n, heard);
        self.shelf.run(n, heard);
        true
    }

    pub fn idle(&self) -> bool {
        !self.awake
    }

    /// Modes that are being worked out just now.
    pub fn modes(&self) -> usize {
        self.drum.as_ref().filter(|_| self.awake).map_or(0, Drum::modes)
    }
}

/// How fast a foot moves the hats, metres per second.
#[derive(Clone, Copy, Debug)]
pub struct Pedal {
    pub closing: f32,
    pub opening: f32,
}

impl Pedal {
    pub const EASY: Self = Self { closing: 0.25, opening: 0.4 };
}

/// One pair of cymbals; `hat` is none until it was struck for the first time.
struct Pair {
    twin: Twin,
    hat: Option<Hat>,
    thin: Thin,
    awake: bool,
}

impl Pair {
    fn rest(&mut self) {
        self.twin.rest();
        (self.hat, self.awake) = (None, false);
    }

    fn new(sample_rate: f64) -> Self {
        Self { twin: Twin::new(sample_rate), hat: None, thin: Thin::new(140.0, sample_rate), awake: false }
    }

    fn strike(&mut self, sound: &Sound, hit: &Hit, air: f32) {
        let strike = Strike::standing(sound, hit);
        let mut new = hat::start(self.twin.next(Stay { which: 0, air }), &sound.values, &strike, &mut { strike.rng });
        let old = &self.hat;
        self.twin.turn(|rig, _| {
            if let Some(old) = old {
                new.take_over(rig, old);
            }
        });
        (self.hat, self.awake) = (Some(new), true);
    }

    fn foot(&mut self, open: f32, pedal: Pedal) {
        if let Some(hat) = &mut self.hat {
            if self.awake {
                hat.foot(self.twin.now(), open, pedal.closing, pedal.opening);
            } else {
                hat.put(open);
            }
        }
    }

    fn control(&mut self) {
        if let (Some(hat), true) = (&mut self.hat, self.awake) {
            self.awake = hat.control(self.twin.now()) > SILENCE;
            self.thin.flush();
        }
    }

    fn run(&mut self, n: usize, gain: f32, heard: &mut Heard) -> bool {
        let (Some(hat), true) = (&mut self.hat, self.awake) else { return false };
        let mut own = Heard::SILENT;
        hat.sound(self.twin.now(), n, &mut own);
        self.twin.leave(n, &mut own);
        self.thin.run(n, &mut own);
        (0..n).for_each(|i| heard.add(i, [own.near[i] * gain, own.left[i] * gain, own.right[i] * gain]));
        true
    }
}

/// Gains of what the foot does, beside a stick: a clap, and a splash.
const CLAP: f32 = 0.72;
const SPLASHED: f32 = 0.5;

/// The hats, their stand and the foot on it. A foot that claps them moves a pound of bronze, but slowly: it is
/// far softer than a stick, and whoever records it leans the microphone and the mix towards it. So the clap rings in a
/// pair of its own, the same plates heard from closer by, while the foot stops what a stick left in the first.
pub struct StandHat {
    struck: Pair,
    clapped: Pair,
    clap_gain: f32,
    open: f32,
    air: f32,
}

impl StandHat {
    /// To compare with: every mode is worked out for as long as the piece is heard, not only while the mode is.
    pub fn keep_awake(&mut self, on: bool) {
        self.struck.twin.keep(on);
        self.clapped.twin.keep(on);
    }

    pub fn new(sample_rate: f64) -> Self {
        Self { struck: Pair::new(sample_rate), clapped: Pair::new(sample_rate), clap_gain: 1.0, open: 0.0, air: 0.0 }
    }

    /// dB more of what is above some 8 kHz, from the next stroke on.
    pub fn air(&mut self, db: f32) {
        self.air = db;
    }

    /// As if nobody had touched them yet.
    pub fn rest(&mut self) {
        self.struck.rest();
        self.clapped.rest();
        self.open = 0.0;
    }

    /// A stick on them, with the foot where it is: the sound's own Open and Hit with do not count.
    pub fn strike(&mut self, sound: &Sound, hit: &Hit) {
        let mut sound = sound.sanitized();
        sound.values[specs::hat::WITH] = 0.0;
        sound.values[specs::hat::OPEN] = self.open;
        self.struck.strike(&sound, hit, self.air);
    }

    /// The foot goes to `open` (0 pressed tight, 1 free).
    pub fn foot(&mut self, open: f32, pedal: Pedal) {
        self.open = open.clamp(0.0, 1.0);
        self.struck.foot(self.open, pedal);
        self.clapped.foot(self.open, pedal);
    }

    /// Where the foot goes or is.
    pub fn open(&self) -> f32 {
        self.open
    }

    /// The foot claps the pair and stays down, or lets go of it at once: a splash.
    pub fn clap(&mut self, sound: &Sound, hit: &Hit, splash: bool, pedal: Pedal) {
        let mut sound = sound.sanitized();
        sound.values[specs::hat::WITH] = if splash { 2.0 } else { 1.0 };
        sound.values[specs::hat::OPEN] = 0.0;
        self.clapped.strike(&sound, hit, self.air);
        self.clap_gain = if splash { SPLASHED } else { CLAP };
        self.open = if splash { 0.85 } else { 0.0 };
        self.struck.foot(self.open, pedal);
    }

    pub fn control(&mut self) {
        self.struck.control();
        self.clapped.control();
    }

    pub fn run(&mut self, n: usize, heard: &mut Heard) -> bool {
        let n = n.min(BLOCK);
        let struck = self.struck.run(n, 1.0, heard);
        self.clapped.run(n, self.clap_gain, heard) || struck
    }

    pub fn idle(&self) -> bool {
        !self.struck.awake && !self.clapped.awake
    }

    pub fn modes(&self) -> usize {
        [&self.struck, &self.clapped].iter().filter(|p| p.awake).filter_map(|p| p.hat.as_ref()).map(Hat::modes).sum()
    }
}

/// A crash, a ride, a splash.
pub struct StandCymbal {
    twin: Twin,
    cymbal: Option<Cymbal>,
    thin: Thin,
    awake: bool,
    air: f32,
}

impl StandCymbal {
    /// To compare with: every mode is worked out for as long as the piece is heard, not only while the mode is.
    pub fn keep_awake(&mut self, on: bool) {
        self.twin.keep(on);
    }

    pub fn new(sample_rate: f64) -> Self {
        Self { twin: Twin::new(sample_rate), cymbal: None, thin: Thin::new(170.0, sample_rate), awake: false, air: 0.0 }
    }

    /// dB more of what is above some 8 kHz, from the next stroke on.
    pub fn air(&mut self, db: f32) {
        self.air = db;
    }

    pub fn strike(&mut self, sound: &Sound, hit: &Hit) {
        let sound = sound.sanitized();
        let strike = Strike::standing(&sound, hit);
        let mut new = cymbal::start(self.twin.next(Stay { which: 0, air: self.air }), &sound.values, &strike, &mut { strike.rng });
        let old = &mut self.cymbal;
        self.twin.turn(|rig, _| {
            if let Some(old) = old {
                new.take_over(rig, old);
            }
        });
        (self.cymbal, self.awake) = (Some(new), true);
    }

    /// As if nobody had touched it yet.
    pub fn rest(&mut self) {
        self.twin.rest();
        (self.cymbal, self.awake) = (None, false);
    }

    /// A hand closes on it: it falls by 60 dB in `seconds`, until it is struck again.
    pub fn hold(&mut self, seconds: f32) {
        if let Some(c) = &mut self.cymbal {
            c.held = 6.91 / seconds.max(0.01);
        }
    }

    pub fn control(&mut self) {
        if let (Some(c), true) = (&mut self.cymbal, self.awake) {
            self.awake = c.control(self.twin.now()) > SILENCE;
            self.thin.flush();
        }
    }

    pub fn run(&mut self, n: usize, heard: &mut Heard) -> bool {
        let n = n.min(BLOCK);
        let (Some(c), true) = (&mut self.cymbal, self.awake) else { return false };
        c.sound(self.twin.now(), n, heard);
        self.twin.leave(n, heard);
        self.thin.run(n, heard);
        true
    }

    pub fn idle(&self) -> bool {
        !self.awake
    }

    pub fn modes(&self) -> usize {
        self.cymbal.as_ref().filter(|_| self.awake).map_or(0, Cymbal::modes)
    }
}

/// A stick laid across the snare, and what else is a knock on something small.
pub struct StandStick {
    twin: Twin,
    knock: Option<Knock>,
}

impl StandStick {
    pub fn new(sample_rate: f64) -> Self {
        Self { twin: Twin::new(sample_rate), knock: None }
    }

    pub fn strike(&mut self, sound: &Sound, hit: &Hit) {
        let sound = sound.sanitized();
        let strike = Strike::standing(&sound, hit);
        self.knock = Some(stick::start(self.twin.next(Stay { which: 0, air: 0.0 }), &sound.values, &strike, &mut { strike.rng }));
        self.twin.turn(|_, _| {});
    }

    /// As if nobody had touched it yet.
    pub fn rest(&mut self) {
        self.twin.rest();
        self.knock = None;
    }

    pub fn control(&mut self) {
        let rig = self.twin.now();
        if self.knock.as_mut().is_some_and(|k| k.control(rig) <= SILENCE) {
            self.knock = None;
        }
    }

    /// `push` gets `share` of the knock added at the struck point.
    pub fn run(&mut self, n: usize, share: f32, push: &mut Push, heard: &mut Heard) -> bool {
        let n = n.min(BLOCK);
        let Some(knock) = &mut self.knock else { return false };
        let mut force = [0.0; BLOCK];
        knock.sound(self.twin.now(), n, &mut force, heard);
        self.twin.leave(n, heard);
        push.top.iter_mut().zip(&force).for_each(|(p, f)| *p += share * f);
        true
    }

    pub fn idle(&self) -> bool {
        self.knock.is_none()
    }
}
