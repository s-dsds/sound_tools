//! A tambourine: a frame with eight pairs of jingles, and perhaps a skin.
//!
//! A pair is two small plates on a pin with a gap between them. A blow on the frame, or a hand that turns round,
//! closes the gap: the plates meet, jump apart and meet again, each time with about half the energy of the time before.
//! Every pair does that for itself, and its notes are its own.

use crate::bank::{Group, Lanes, Sound, Struck, Tap, FRAMES, LANES};
use crate::rng::Rng;
use crate::skin::Blow;

pub const PAIRS: usize = 8;
/// The notes of a plate against its lowest, how loud, and seconds they ring.
const PLATE: [(f64, f32, f64); 4] = [(1.0, 0.55, 0.36), (1.42, 0.9, 0.30), (1.93, 1.0, 0.25), (2.61, 0.8, 0.19)];
/// Energy left after each meeting.
const LEFT: f32 = 0.55;
/// Seconds in which the jingles die under a hand.
const HAND: f64 = 0.055;
const LOUD: f32 = 0.050;

/// How it is played.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum How {
    Struck,
    /// Struck while a hand holds the jingles.
    Held,
    Forward,
    Back,
}

/// When and how hard the plates of a pair meet: seconds, force.
pub type Meetings = [(f32, f32); 7];

/// How one stroke makes one pair chatter; meetings without force do not happen.
pub fn meetings(pair: usize, how: How, velocity: f32, vary: f32, rng: &mut Rng) -> Meetings {
    let mut out = [(0.0, 0.0); 7];
    let shaken = matches!(how, How::Forward | How::Back);
    // A blow runs round the frame in no time; a turn of the hand reaches one side before the other.
    let round = pair as f32 / (PAIRS - 1) as f32;
    let first = match how {
        How::Struck | How::Held => 0.0004 + 0.0025 * rng.unit(),
        How::Forward => 0.002 + 0.012 * round + 0.006 * rng.unit(),
        How::Back => 0.002 + 0.012 * (1.0 - round) + 0.006 * rng.unit(),
    };
    let count = ((3.0 + 3.2 * velocity + 1.4 * vary * rng.both()).round() as usize).clamp(3, 7);
    let softer = if shaken { 0.62 } else { 1.0 } * if how == How::Back { 0.84 } else { 1.0 };
    let mut force = velocity.powf(1.2) * (1.0 + 0.5 * vary * rng.both()) * softer;
    // The time in the air goes with the speed, so each jump is shorter than the last one.
    let mut gap = 0.0065 + 0.0075 * rng.unit();
    let mut at = first;
    for slot in &mut out[..count] {
        *slot = (at, force);
        at += gap.max(0.004);
        gap *= LEFT.sqrt() * (1.0 + 0.3 * vary * rng.both());
        force *= LEFT.sqrt() * (1.0 + 0.25 * vary * rng.both());
    }
    out
}

/// What it is set to: semitones, how long it rings, how much of a skin it has, and which one it is.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Setting {
    pub tune: f32,
    pub ring: f32,
    pub skin: f32,
    pub seed: u32,
}

#[derive(Clone, Copy)]
struct Pair {
    plates: Group,
    loud: Lanes,
    meetings: Meetings,
    /// Which meeting is next, and seconds since the stroke.
    next: usize,
    at: f32,
    /// The knock of the plates on each other, fading.
    knock: f32,
    fade: f32,
}

pub struct Tambourine {
    rate: f64,
    setting: Option<Setting>,
    pairs: [Pair; PAIRS],
    frame: Struck,
    held: bool,
    /// How fast a hand takes the jingles, per second.
    taking: f32,
}

impl Tambourine {
    pub fn new(rate: f64) -> Self {
        let pair = Pair { plates: Group::SILENT, loud: [0.0; LANES], meetings: [(0.0, 0.0); 7], next: 7, at: 0.0, knock: 0.0, fade: 0.0 };
        Self { rate, setting: None, pairs: [pair; PAIRS], frame: Struck::new(1), held: false, taking: 0.0 }
    }

    pub fn rest(&mut self) {
        *self = Self::new(self.rate);
    }

    fn build(&mut self, to: Setting) {
        if self.setting == Some(to) {
            return;
        }
        self.setting = Some(to);
        let pitch = (f64::from(to.tune) / 12.0).exp2();
        // The jingles are what they are: drawn once for each tambourine.
        let mut rng = Rng::new(to.seed ^ 0x7a3b);
        for (i, pair) in self.pairs.iter_mut().enumerate() {
            for l in 0..LANES {
                let (ratio, loud, seconds) = PLATE[l % 4];
                let base = 4200.0 + 1400.0 * f64::from(rng.unit());
                let hz = base * ratio * (1.0 + 0.03 * f64::from(rng.both())) * pitch;
                let seconds = seconds * f64::from(to.ring) * (1.0 + 0.2 * f64::from(rng.both()));
                pair.plates.tune(l, hz, seconds, self.rate);
                let way = if rng.draw() & 1 == 0 { 1.0 } else { -1.0 };
                pair.loud[l] = LOUD * loud * way * (0.6 + 0.8 * rng.unit());
            }
            let side = 0.28 * (i as f32 / (PAIRS - 1) as f32 * 2.0 - 1.0);
            pair.plates.pan = [1.0 - side, 1.0 + side];
        }
        let frame = &mut self.frame.groups[0];
        let notes = [(420.0, 0.03), (760.0, 0.025), (1480.0, 0.018), (245.0, 0.16), (396.0, 0.12), (540.0, 0.09)];
        for (l, (hz, seconds)) in notes.into_iter().enumerate() {
            frame.tune(l, hz * pitch.sqrt(), seconds, self.rate);
        }
    }

    pub fn play(&mut self, to: Setting, how: How, blow: &Blow) {
        self.build(to);
        let v = blow.velocity.clamp(0.02, 1.0);
        let mut rng = Rng::new(blow.seed);
        // Bronze on bronze: the harder, the shorter they touch.
        let fade = (-1.0 / ((0.075e-3 - 0.055e-3 * v) * self.rate as f32)).exp();
        for (i, pair) in self.pairs.iter_mut().enumerate() {
            pair.meetings = meetings(i, how, v, blow.vary, &mut rng);
            (pair.next, pair.at, pair.fade) = (0, 0.0, fade);
            pair.plates.wake();
        }
        self.held = how == How::Held;
        if matches!(how, How::Struck | How::Held) {
            let press = 1.6e-3 * v.powf(-0.35) * (1.0 + 0.2 * blow.vary * rng.both());
            let mut tap = Tap::new(0.0, press, 0.08, self.rate);
            let force = 0.24 * v.powf(1.4);
            let shares = [0.8, -0.5, 0.3, 1.6 * to.skin, -1.1 * to.skin, 0.8 * to.skin, 0.0, 0.0];
            for (l, share) in shares.into_iter().enumerate() {
                tap.gains[0][l] = force * share * (1.0 + 0.2 * blow.vary * rng.both());
            }
            self.frame.tap(tap);
        }
    }

    /// A hand closes on the jingles.
    pub fn hold(&mut self) {
        self.held = true;
        self.pairs.iter_mut().for_each(|p| p.next = p.meetings.len());
    }

    /// Once every [`FRAMES`] frames.
    pub fn control(&mut self) {
        self.frame.look();
        let to = if self.held { (6.91 / HAND) as f32 } else { 0.0 };
        self.taking += (to - self.taking) * (1.0 - (-(FRAMES as f32) / (0.003 * self.rate as f32)).exp());
        for pair in self.pairs.iter_mut().filter(|p| p.plates.awake()) {
            if pair.knock < 1e-12 {
                pair.knock = 0.0;
            }
            pair.plates.look(pair.next < pair.meetings.len() && pair.meetings[pair.next].1 > 0.0 || pair.knock > 0.0);
            pair.plates.steer(0.0, self.taking / self.rate as f32);
        }
    }

    pub fn awake(&self) -> usize {
        self.frame.awake() + self.pairs.iter().filter(|p| p.plates.awake()).count()
    }

    pub fn run(&mut self, n: usize, out: &mut Sound) {
        let dt = 1.0 / self.rate as f32;
        for pair in self.pairs.iter_mut().filter(|p| p.plates.awake()) {
            let mut drive = [[0.0; LANES]; FRAMES];
            for drive in &mut drive[..n] {
                pair.at += dt;
                while let Some(&(_, force)) = pair.meetings.get(pair.next).filter(|m| m.1 > 0.0 && m.0 <= pair.at) {
                    pair.knock += force;
                    pair.next += 1;
                }
                let now = pair.knock * (1.0 - pair.fade);
                pair.knock *= pair.fade;
                for l in 0..LANES {
                    drive[l] = now * pair.loud[l];
                }
            }
            pair.plates.run(n, Some(&drive), out);
        }
        self.frame.run(n, out);
    }
}
