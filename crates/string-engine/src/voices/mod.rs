//! The strings, what they are mounted on and what listens to them, played by the [`Action`]s of
//! the player.
//!
//! ```text
//! Action ─ course by course ─▶ Rig ─┬─ bridge ─ Body ─┬─ microphones, pickup under the bridge ─┐
//!                          noises ──┴─────────────────┘                                        ├─ cable
//!                                   └─ magnetic pickup ── hum ─────────────────────────────────┘
//! ```
//!
//! The microphones are heard apart from the cable as well: see [`Heard`].
//!
//! There are two [`Rig`]s for each kind of strings, as strings cannot be changed without allocating.
//! A note that rings stays on the strings it was struck on; the next one is on the new ones. What
//! the hands do with a string is in `hands.rs`, what is heard of the hands themselves in `noise.rs`.

mod hands;
mod noise;
mod setup;
mod touch;

pub use setup::Setup;
pub(crate) use setup::{is_hollow, pickup};

use crate::kind::{Kind, MAX_STRINGS};
use crate::player::Action;
use crate::rig::{Mono, Stereo, SILENCE, STEP};
use crate::telemetry::Telemetry;
use noise::{Bursts, Hum, Mend};
use string_model::{Body, Bow, Rig, StringSpec, Touch};

const SEED: u32 = 0x9E37_79B9;
/// What lies on a string: the slots of the model.
const PALM: usize = 0;
const NODE: usize = 1;
const FINGERS: usize = 2;

/// How long the strings nobody plays go on ringing along once the last note is over (seconds).
const LOOSE: f64 = 0.8;
/// How much of a stopped string may lie between the bridge and a pickup.
const REACH: f64 = 0.62;
/// Steps between two looks at tuners that slip.
const SLIPS: u32 = 64;
/// Semitones a tuner is off at the most, with Drift all the way up: far less of it is far less.
const DRIFT: f32 = 0.5;

/// Goes somewhere in a straight line.
#[derive(Clone, Copy, Debug, Default)]
struct Ramp {
    at: f32,
    to: f32,
    /// Per step.
    by: f32,
}

impl Ramp {
    fn still(at: f32) -> Self {
        Self { at, to: at, by: 0.0 }
    }
    fn go(&mut self, to: f32, steps: f32) {
        self.to = to;
        self.by = ((to - self.at) / steps.max(1.0)).abs();
    }
    fn step(&mut self) -> f32 {
        self.at += (self.to - self.at).clamp(-self.by, self.by);
        self.at
    }
}

/// What the left hand does with a string.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Hold {
    /// Stopped or open: it may ring.
    Free,
    /// Fingers lie on it for so many more steps.
    Damped(u32),
    /// Nobody touches it.
    Loose,
}

#[derive(Clone, Copy, Debug)]
struct Course {
    /// Which of the rigs it rings on.
    rig: usize,
    hold: Hold,
    fret: f32,
    /// A slide as it looks: from, to, 0..=1 of the way, and that per step.
    slide: Option<(f32, f32, f32, f32)>,
    push: Ramp,
    /// Semitones it is pulled by in this step, all together; 0 at rest.
    pulled: f32,
    palm: f32,
    /// Which harmonic a finger on a node leaves, 1: none.
    harmonic: f32,
    /// How fast and how hard it is bowed, and where.
    bow: Option<(Ramp, Ramp, f32)>,
    drift: f32,
    /// How far it swings, in metres.
    swing: f32,
    /// How hard it was struck.
    struck: f32,
}

const REST: Course = Course {
    rig: 0,
    hold: Hold::Damped(0),
    fret: 0.0,
    slide: None,
    push: Ramp { at: 0.0, to: 0.0, by: 0.0 },
    pulled: 0.0,
    palm: 0.0,
    harmonic: 1.0,
    bow: None,
    drift: 0.0,
    swing: 0.0,
    struck: 1.0,
};

pub struct Voices {
    kind: Kind,
    setup: Setup,
    /// Two for each kind of strings: a note that is struck while the last one on its string still
    /// dies under a hand begins on the other. On the same it would begin under that hand too, and a
    /// quick chop after a chop would be half as loud.
    rigs: Vec<Rig>,
    /// A string was cut off since the last sound was made.
    cut: bool,
    courses: [Course; MAX_STRINGS],
    /// The box of the double bass, or that of a hollow bass guitar.
    body: Option<Body>,
    mend: Mend,
    bursts: Bursts,
    hum: Hum,
    /// Pitch wheel, in semitones; and how far the hand rocks, how fast, and where it is in that.
    bend: f32,
    rock: Ramp,
    rock_hz: f32,
    phase: f32,
    /// The tone knob as it was last turned, wheels included.
    tone: f32,
    /// Metres from the bridge that a pickup may be: see [`Self::reach`].
    within: f64,
    blend: Ramp,
    hollow: Ramp,
    steps: u32,
    rate: f32,
    seed: u32,
    /// The string struck last, and the pitch of the lowest one that sounded last.
    lead: usize,
    lowest: f32,
    /// Frames of this step that are made, and the step.
    made: usize,
    cable: Mono,
    side: Mono,
    mics: Stereo,
}

impl Voices {
    pub fn new(kind: Kind, sample_rate: f64, setup: &Setup) -> Self {
        let count = kind.tuning().len();
        let rig = |strings: usize| {
            let specs: Vec<StringSpec> = (0..count).map(|s| setup::spec(kind, strings, s)).collect();
            Rig::new(&specs, setup::support(kind), sample_rate)
        };
        let mut new = Self {
            kind,
            setup: *setup,
            rigs: (0..2 * kind.string_names().len()).map(|i| rig(i / 2)).collect(),
            cut: false,
            courses: [REST; MAX_STRINGS],
            body: match kind {
                Kind::Upright => Some(Body::upright(sample_rate)),
                Kind::Roots => Some(Body::hollow(sample_rate)),
                _ => None,
            },
            mend: Mend::new(sample_rate),
            bursts: Bursts::new(sample_rate),
            hum: Hum::new(sample_rate),
            bend: 0.0,
            rock: Ramp::default(),
            rock_hz: 5.0,
            phase: 0.0,
            tone: setup.tone,
            within: kind.scale_length(),
            blend: Ramp::still(setup.blend),
            hollow: Ramp::still(f32::from(u8::from(setup::is_hollow(kind, setup.select)))),
            steps: 0,
            rate: (sample_rate / STEP as f64) as f32,
            seed: SEED,
            lead: 0,
            lowest: 0.0,
            made: 0,
            cable: SILENCE,
            side: SILENCE,
            mics: [SILENCE; 2],
        };
        new.apply();
        new.reset();
        new
    }

    /// The parameters moved.
    pub fn set(&mut self, setup: &Setup) {
        if *setup != self.setup {
            self.setup = *setup;
            self.apply();
        }
    }

    fn apply(&mut self) {
        for rig in &mut self.rigs {
            rig.set_sympathy(self.setup.sympathy);
            rig.set_clank(self.setup.clank);
            for i in 0..rig.strings() {
                rig.string(i).set(&self.setup.string);
            }
        }
        if let Some(body) = &mut self.body {
            body.set(&self.setup.body);
        }
        self.tune();
        self.listen(self.tone);
    }

    fn listen(&mut self, tone: f32) {
        self.tone = tone;
        let s = &self.setup;
        let mut pickup = setup::pickup(self.kind, s.select, tone, s.height, s.cable);
        pickup.coils.iter_mut().for_each(|c| c.place = c.place.min(self.within));
        self.rigs.iter_mut().for_each(|r| r.set_pickup(&pickup));
    }

    /// Up the neck little of a string is left, and a pickup under the end of it would hear none of the
    /// top notes. So it comes along as far as it must for the shortest string that is stopped.
    fn reach(&mut self) {
        let highest = self.courses.iter().filter(|c| c.hold == Hold::Free).map(|c| c.fret).fold(0.0, f32::max);
        let within = REACH * self.kind.scale_length() * 2f64.powf(-f64::from(highest) / 12.0);
        let pickup = setup::pickup(self.kind, self.setup.select, 0.5, 0.5, 0.0);
        let far = pickup.coils.iter().map(|c| c.place).fold(0.0, f64::max);
        if within.min(far) != self.within.min(far) {
            self.within = within;
            self.listen(self.tone);
        }
    }

    /// Whatever glides is where it goes: tone, blend and the hollow box. For when nothing sounds: nobody hears
    /// it jump, but the next note would be heard to fade over.
    pub fn settle(&mut self) {
        self.listen(self.setup.tone);
        self.blend = Ramp::still(self.setup.blend);
        self.hollow = Ramp::still(f32::from(u8::from(setup::is_hollow(self.kind, self.setup.select))));
    }

    /// Hands on all strings, nothing sounds.
    fn at_rest(&mut self) {
        for rig in &mut self.rigs {
            for i in 0..rig.strings() {
                rig.string(i).damp(Some(0.05));
            }
        }
    }

    /// Silence at once. The pitch wheel stays where it is.
    pub fn reset(&mut self) {
        self.within = self.kind.scale_length();
        self.settle();
        (self.lead, self.lowest) = (0, 0.0);
        self.rigs.iter_mut().for_each(Rig::reset);
        if let Some(body) = &mut self.body {
            body.reset();
        }
        self.mend.reset();
        self.bursts.reset();
        self.hum.reset();
        self.courses = [Course { rig: 2 * self.setup.strings, ..REST }; MAX_STRINGS];
        (self.seed, self.steps, self.phase, self.cut) = (SEED, 0, 0.0, false);
        for rig in &mut self.rigs {
            for i in 0..rig.strings() {
                (0..string_model::TOUCHES).for_each(|slot| rig.string(i).touch(slot, Touch::NONE));
            }
        }
        self.rock = Ramp::default();
        self.tune();
        self.at_rest();
    }

    /// Nothing sounds, and nothing will until a string is touched.
    pub fn idle(&self) -> bool {
        let still = self.courses.iter().all(|c| c.bow.is_none()) && self.rigs.iter().all(Rig::is_idle);
        still && self.body.as_ref().is_none_or(Body::is_idle) && self.bursts.idle() && self.hum.idle() && self.mend.idle()
    }

    fn hz(&self, s: usize) -> f32 {
        let key = f32::from(self.kind.tuning()[s.min(self.kind.tuning().len() - 1)]);
        let c = &self.courses[s];
        (self.setup.tune as f32) * c.harmonic * ((key + self.shown_fret(s) + c.push.at + self.bend - 69.0) / 12.0).exp2()
    }

    fn shown_fret(&self, s: usize) -> f32 {
        match self.courses[s].slide {
            Some((from, to, u, _)) => from + (to - from) * u * u * (3.0 - 2.0 * u),
            None => self.courses[s].fret,
        }
    }

    /// Pitch of the string struck last.
    pub fn lead(&self) -> f32 {
        self.hz(self.lead)
    }
    /// Pitch of the lowest string that is played, or of the one that was if none is. 0: none yet.
    pub fn lowest(&self) -> f32 {
        self.lowest
    }

    /// Swings, as the picture shows them.
    pub fn show(&self, t: &mut Telemetry) {
        // Then no step has looked at them since they came to rest.
        let rest = self.idle();
        for (s, view) in t.strings.iter_mut().enumerate().take(self.kind.tuning().len()) {
            view.fret = self.shown_fret(s);
            view.bend = if rest { 0.0 } else { self.courses[s].pulled };
            view.level = (self.courses[s].swing / WIDE[self.kind as usize]).clamp(0.0, 1.0);
            view.damped = view.damped.max(self.courses[s].palm);
        }
    }

    /// Starts a step: whatever moves slowly. `tone`: how far the wheels open the tone knob.
    pub fn begin(&mut self, tone: f32, plays: bool) {
        (self.cable, self.side, self.mics, self.made) = (SILENCE, SILENCE, [SILENCE; 2], 0);
        if self.idle() && !plays {
            return;
        }
        // Without a tone knob, a wheel turns the pickup up.
        let open = |knob: f32| knob + (1.0 - knob) * tone;
        if self.kind != Kind::Upright && open(self.setup.tone) != self.tone {
            self.listen(open(self.setup.tone));
        }
        let steps = 0.01 * self.rate;
        self.blend.go(if self.kind == Kind::Upright { open(self.setup.blend) } else { 0.0 }, steps);
        self.blend.step();
        self.hollow.go(f32::from(u8::from(setup::is_hollow(self.kind, self.setup.select))), steps);
        self.hollow.step();

        self.phase = (self.phase + self.rock_hz / self.rate).fract();
        let rock = self.rock.step() * (std::f32::consts::TAU * self.phase).sin();
        self.steps = self.steps.wrapping_add(1);
        if self.steps % SLIPS == 0 {
            self.slip();
        }
        let quiet = self.courses.iter().all(|c| c.hold != Hold::Free);
        let mut plays = [false; MAX_STRINGS];
        for s in 0..self.kind.tuning().len() {
            let c = &mut self.courses[s];
            let string = self.rigs[c.rig].string(s);
            if let Some((from, to, u, by)) = c.slide {
                c.slide = if u + by < 1.0 { Some((from, to, u + by, by)) } else { None };
                if c.slide.is_none() && c.hold == Hold::Free {
                    string.touch(FINGERS, Touch::NONE);
                }
            }
            c.swing = if string.is_idle() { 0.0 } else { string.swing() as f32 };
            let rocks = if c.fret > 0.0 { rock } else { 0.0 };
            let pulled = self.bend + c.push.step() + rocks;
            string.bend(pulled.into());
            c.pulled = if string.is_idle() { 0.0 } else { pulled };
            if let Some((speed, press, place)) = &mut c.bow {
                let (speed, press) = (speed.step(), press.step());
                if speed == 0.0 {
                    c.bow = None;
                    string.bow(None);
                } else {
                    string.bow(Some(Bow { place: (*place).into(), speed: speed.into(), press: press.into(), hiss: 0.35 }));
                }
            }
            match &mut c.hold {
                Hold::Free => plays[s] = !string.is_idle(),
                Hold::Damped(left) => {
                    *left = left.saturating_sub(1);
                    if *left == 0 && self.setup.sympathy > 0.0 && c.rig / 2 == self.setup.strings && string.is_idle() {
                        // The hand is gone: from now on it may ring along with the others.
                        c.hold = Hold::Loose;
                        c.fret = 0.0;
                        string.stop(0.0);
                        string.touch(FINGERS, Touch::NONE);
                        string.touch(PALM, Touch::NONE);
                    }
                }
                Hold::Loose => string.damp(if quiet { Some(LOOSE) } else { None }),
            }
        }
        // What has all but died away under a louder note is not its bottom any more.
        let widest = (0..MAX_STRINGS).filter(|s| plays[*s]).map(|s| self.courses[s].swing).fold(0.0, f32::max);
        let heard = |s: &usize| plays[*s] && self.courses[*s].swing >= FAR * widest;
        let lowest = (0..MAX_STRINGS).filter(heard).map(|s| self.hz(s)).fold(f32::MAX, f32::min);
        if lowest < f32::MAX {
            self.lowest = lowest;
        }
    }

    /// Tuners wander: a step of a walk that is drawn back to the middle.
    fn slip(&mut self) {
        for c in &mut self.courses {
            self.seed ^= self.seed << 13;
            self.seed ^= self.seed >> 17;
            self.seed ^= self.seed << 5;
            let x = self.seed as i32 as f32 / 2_147_483_648.0;
            c.drift = 0.99 * c.drift + 0.14 * x;
        }
        self.tune();
    }

    fn tune(&mut self) {
        let pitch = self.setup.tune / 440.0;
        for (s, key) in self.kind.tuning().iter().enumerate() {
            let off = (self.courses[s].drift * self.setup.drift.powf(1.5) * DRIFT).clamp(-DRIFT, DRIFT);
            let hz = 440.0 * pitch * 2f64.powf((f64::from(*key) + f64::from(off) - 69.0) / 12.0);
            self.rigs.iter_mut().for_each(|r| r.string(s).tune(hz));
        }
    }

    /// Makes the sound of this step up to frame `until`.
    pub fn run(&mut self, until: usize) {
        let (from, until) = (self.made, until.min(STEP));
        if from >= until {
            return;
        }
        self.made = until;
        let n = until - from;
        let (mut heard, mut bridge) = (SILENCE, SILENCE);
        for rig in self.rigs.iter_mut().filter(|r| !r.is_idle()) {
            let (mut p, mut b) = (SILENCE, SILENCE);
            rig.process(&mut p[..n], &mut b[..n]);
            heard.iter_mut().zip(&p).for_each(|(y, x)| *y += x);
            bridge.iter_mut().zip(&b).for_each(|(y, x)| *y += x);
        }
        let cut = std::mem::take(&mut self.cut);
        if self.body.is_some() {
            self.mend.mend(&mut bridge[..n], cut);
        }
        if self.kind == Kind::Upright {
            self.bursts.add(&mut bridge[..n]);
            let Some(body) = &mut self.body else { return };
            let (mut l, mut r, mut piezo) = (SILENCE, SILENCE, SILENCE);
            body.process(&bridge[..n], &mut l[..n], &mut r[..n], &mut piezo[..n]);
            let blend = self.blend.at * std::f32::consts::FRAC_PI_2;
            let (wire, air) = (blend.sin(), blend.cos());
            for i in 0..n {
                self.cable[from + i] = air * 0.5 * (l[i] + r[i]) + wire * piezo[i];
                self.side[from + i] = air * 0.5 * (l[i] - r[i]);
            }
            self.mics[0][from..until].copy_from_slice(&l[..n]);
            self.mics[1][from..until].copy_from_slice(&r[..n]);
            return;
        }
        self.bursts.add(&mut heard[..n]);
        if let Some(body) = self.body.as_mut().filter(|_| self.hollow.at > 0.0) {
            let (mut l, mut r, mut piezo) = (SILENCE, SILENCE, SILENCE);
            body.process(&bridge[..n], &mut l[..n], &mut r[..n], &mut piezo[..n]);
            for i in 0..n {
                heard[i] += self.hollow.at * HOLLOW * (l[i] + r[i]);
            }
        }
        self.cable[from..until].copy_from_slice(&heard[..n]);
    }

    /// Finishes the step.
    pub fn end(&mut self, hum: f32, plays: bool) -> Heard {
        self.run(STEP);
        self.hum.add(&mut self.cable, hum, plays || self.rigs.iter().any(|r| !r.is_idle()));
        let mics = if self.kind == Kind::Upright { self.mics } else { [self.cable; 2] };
        Heard { cable: self.cable, side: self.side, mics }
    }

    /// Something happens now, at the frame [`run`](Self::run) got to.
    pub fn act(&mut self, action: &Action) {
        let strings = self.kind.tuning().len();
        if action.string().is_some_and(|s| usize::from(s) >= strings) {
            return;
        }
        match *action {
            Action::Stop { string, fret, how, noise } => self.stop(string.into(), fret, how, noise),
            Action::Damp { string, seconds } => self.damp(string.into(), seconds),
            Action::Touch { string, node } => {
                let c = self.courses[usize::from(string)];
                let at = self.kind.scale_length() * 2f64.powf(-f64::from(c.fret + node) / 12.0);
                // A light finger leaves some of the open note on a thick string.
                let weight = if self.kind == Kind::Roots { 0.2 } else { 0.12 };
                let touch = if node > 0.0 { Touch { weight, ..Touch::brush(at) } } else { Touch::NONE };
                if node > 0.0 {
                    // A node a quarter up the string leaves the fourth.
                    self.courses[usize::from(string)].harmonic = (1.0 / (1.0 - 2f32.powf(-node / 12.0))).round().clamp(1.0, 16.0);
                }
                self.rigs[c.rig].string(string.into()).touch(NODE, touch);
            }
            Action::Push { string, semitones, seconds } => {
                let steps = seconds * self.rate;
                self.courses[usize::from(string)].push.go(semitones, steps);
            }
            Action::Strike { string, strike } => self.strike(string.into(), &strike),
            Action::Bow { string, force, speed, place, seconds } => self.bow(string.into(), force, speed, place, seconds),
            Action::Palm { string, amount } => self.palm(string.into(), amount),
            Action::Bend { semitones } => self.bend = semitones,
            Action::Vibrato { semitones, hz, seconds } => {
                if self.rock.at == 0.0 {
                    self.phase = 0.0;
                }
                self.rock.go(semitones, seconds * self.rate);
                self.rock_hz = hz;
            }
            Action::Knock { place, strength } => {
                if let Some(body) = self.body.as_mut().filter(|_| self.kind == Kind::Upright) {
                    body.knock(place.into(), 1.2 * f64::from(strength), 0.2 + 0.45 * f64::from(place));
                }
            }
            // The rest is for the rig.
            Action::Splash { .. } | Action::Throw { .. } | Action::Foot { .. } => {}
        }
    }
}

/// What comes out of an instrument.
pub struct Heard {
    /// All of it in one channel, as its own knobs mix it.
    pub cable: Mono,
    /// Half of what the left microphone hears more than the right, as far as they are in the cable.
    pub side: Mono,
    /// The two microphones alone. An instrument that has none is heard through its cable here too: a rig made
    /// for microphones must not be silent with it.
    pub mics: Stereo,
}

/// Swing of a string that is struck as hard as it takes, in metres.
const WIDE: [f32; Kind::INSTRUMENTS.len()] = [0.0124, 0.0032, 0.0036, 0.0074];
/// A string that swings less than this, against the one that swings most, is not heard beside it.
const FAR: f32 = 0.05;
/// How much of a hollow body is heard next to its pickup.
const HOLLOW: f32 = 0.35;

#[cfg(test)]
mod tests;
