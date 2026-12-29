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

/// Below this many newtons nothing wakes a drum that sleeps, and it stays awake this long after.
const FAINT: f32 = 1e-5;
const AWAKE: f64 = 0.2;

impl Push {
    pub const NONE: Self = Self { top: [0.0; BLOCK], under: [0.0; BLOCK] };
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

/// A kick, a snare or a tom.
pub struct StandDrum {
    twin: Twin,
    drum: Option<Drum>,
    thin: Thin,
    which: u32,
    awake: bool,
    /// Control blocks without a push from outside, and how many of them send it to sleep.
    quiet: u32,
    patience: u32,
    pushed: f32,
}

impl StandDrum {
    /// `which` of the drums of a kit it is.
    pub fn new(sample_rate: f64, which: u32) -> Self {
        Self {
            twin: Twin::new(sample_rate),
            drum: None,
            thin: Thin::new(22.0, sample_rate),
            which,
            awake: false,
            quiet: 0,
            patience: (AWAKE * sample_rate / BLOCK as f64) as u32,
            pushed: 0.0,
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

    pub fn control(&mut self) {
        let Some(drum) = &mut self.drum else { return };
        self.quiet = if self.pushed > FAINT { 0 } else { self.quiet.saturating_add(1) };
        self.pushed = 0.0;
        if self.awake {
            self.awake = drum.control(self.twin.now()) > SILENCE || self.quiet < self.patience;
            self.thin.flush();
        }
    }

    /// Adds nothing to `heard` and says so if it is asleep.
    pub fn run(&mut self, n: usize, push: &Push, heard: &mut Heard) -> bool {
        let n = n.min(BLOCK);
        let most = (0..n).fold(0.0f32, |m, i| m.max(push.top[i].abs()).max(push.under[i].abs()));
        self.pushed = self.pushed.max(most);
        self.awake |= most > FAINT && self.drum.is_some();
        let (Some(drum), true) = (&mut self.drum, self.awake) else { return false };
        drum.sound(self.twin.now(), n, Some(push), heard);
        self.twin.leave(n, heard);
        self.thin.run(n, heard);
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

    fn run(&mut self, n: usize, heard: &mut Heard) -> bool {
        let (Some(hat), true) = (&mut self.hat, self.awake) else { return false };
        let mut own = Heard::SILENT;
        hat.sound(self.twin.now(), n, &mut own);
        self.twin.leave(n, &mut own);
        self.thin.run(n, &mut own);
        (0..n).for_each(|i| heard.add(i, [own.near[i], own.left[i], own.right[i]]));
        true
    }
}

/// The hats, their stand and the foot on it. A foot that claps them moves a pound of bronze, but slowly: it is
/// far softer than a stick, and whoever records it leans the microphone and the mix towards it. So the clap rings in a
/// pair of its own, the same plates heard from closer by, while the foot stops what a stick left in the first.
pub struct StandHat {
    struck: Pair,
    clapped: Pair,
    open: f32,
    air: f32,
}

impl StandHat {
    pub fn new(sample_rate: f64) -> Self {
        Self { struck: Pair::new(sample_rate), clapped: Pair::new(sample_rate), open: 0.0, air: 0.0 }
    }

    /// dB more of what is above some 8 kHz, from the next stroke on.
    pub fn air(&mut self, db: f32) {
        self.air = db;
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
        self.open = if splash { 0.85 } else { 0.0 };
        self.struck.foot(self.open, pedal);
    }

    pub fn control(&mut self) {
        self.struck.control();
        self.clapped.control();
    }

    pub fn run(&mut self, n: usize, heard: &mut Heard) -> bool {
        let n = n.min(BLOCK);
        let struck = self.struck.run(n, heard);
        self.clapped.run(n, heard) || struck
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
