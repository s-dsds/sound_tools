//! One key: its contacts, its envelope and the tones it lets through.
//!
//! The tones themselves run in the generator, all the time and in step; a key only opens them. So
//! chords stay together and the click at the start of a note is what it is on the instrument: nine
//! contacts that close one after the other, each in the middle of a wave, and bounce.

use crate::combo::{self, Table, RANKS};
use crate::engine::Tones;
use crate::glide::{Chance, Glide};
use crate::params::BARS;
use crate::wheels;
use crate::GRID;

/// Contacts under a key.
const CONTACTS: usize = 9;
/// Seconds within which the contacts of a softly touched key close, and all open.
const SPREAD: f32 = 0.005;
const LETGO: f32 = 0.0025;
/// Under this nothing is heard any more.
const SILENT: f32 = 2e-5;

#[derive(Clone, Copy, Default)]
struct Contact {
    /// How far it lets the tone through.
    amount: f32,
    closed: bool,
    /// Frames until it moves, and how often it still will.
    wait: u32,
    moves: u8,
    bounce: u32,
}

impl Contact {
    /// Writes how far it is open for every frame. False: it is and stays open.
    #[inline(always)]
    fn run(&mut self, out: &mut [f32], k: f32) -> bool {
        let to = f32::from(u8::from(self.closed));
        if self.moves == 0 && self.amount == to {
            out.fill(to);
            return self.closed;
        }
        for v in out {
            if self.moves > 0 {
                if self.wait == 0 {
                    self.closed = !self.closed;
                    self.moves -= 1;
                    self.wait = self.bounce;
                } else {
                    self.wait -= 1;
                }
            }
            let to = if self.closed { 1.0 } else { 0.0 };
            self.amount += (to - self.amount) * k;
            *v = self.amount;
        }
        true
    }

    fn go(&mut self, closed: bool, wait: u32, bounces: bool, bounce: u32) {
        if self.moves == 0 && self.closed == closed {
            return;
        }
        // Counted from where it will be: an odd number of moves ends on the other side.
        let odd = self.closed != closed;
        self.wait = wait;
        self.moves = if odd { if bounces { 3 } else { 1 } } else { 0 };
        self.bounce = bounce;
    }

    /// At a point of the grid: arrives where it was going.
    fn settle(&mut self) {
        let to = f32::from(u8::from(self.closed));
        if (self.amount - to).abs() < SILENT {
            self.amount = to;
        }
    }
}

/// A tone a contact lets through.
#[derive(Clone, Copy, Default)]
struct Part {
    tone: u8,
    contact: u8,
    /// Which tables it plays (combo) while the key has a tuning of its own.
    group: u8,
    mute: bool,
    level: f32,
    /// How far it is from the phase of the generator, and moves away from it with each frame.
    offset: u32,
    away: u32,
}

#[derive(Clone, Copy, PartialEq)]
enum Stage {
    Attack,
    Hold,
    /// The envelope ends the note; the contacts stay closed until then.
    Release,
    /// The contacts end it.
    Open,
}

/// What the knobs say about keys, at a point of the grid.
#[derive(Clone, Copy, Default)]
pub(crate) struct Touch {
    /// Of the contacts' one-pole.
    pub contact: f32,
    pub click: f32,
    pub attack: f32,
    pub attacks: bool,
    pub decay: f32,
    pub sustain: f32,
    pub release: f32,
    pub releases: bool,
    pub velocity: f32,
    /// Every key has a percussion of its own that falls by this factor.
    pub every: bool,
    pub percussion: f32,
    pub third: bool,
    pub sr: f32,
}

pub(crate) struct Key {
    /// Held down.
    pub down: bool,
    pub sounding: bool,
    contacts: [Contact; CONTACTS],
    parts: [Part; BARS],
    count: usize,
    struck: [Part; 2],
    stage: Stage,
    env: f32,
    gain: f32,
    volume: Glide,
    volume_to: f32,
    pub tuning: f32,
    percussion: f32,
}

impl Key {
    pub fn new(sr: f64) -> Self {
        Self {
            down: false,
            sounding: false,
            contacts: Default::default(),
            parts: Default::default(),
            count: 0,
            struck: Default::default(),
            stage: Stage::Open,
            env: 0.0,
            gain: 1.0,
            volume: Glide::new(0.006, sr),
            volume_to: 1.0,
            tuning: 0.0,
            percussion: 0.0,
        }
    }

    /// Looks up what the key is wired to.
    fn wire(&mut self, key: u8, tones: &Tones) {
        let part = |tone: usize, contact: usize, level: f32| {
            Part { tone: tone as u8, contact: contact as u8, group: tones.group[tone], level, ..Part::default() }
        };
        if tones.combo {
            self.count = RANKS.len();
            for (p, (tab, up, level)) in self.parts.iter_mut().zip(RANKS) {
                *p = part(combo::tone_of(key, up), tab, level);
            }
        } else {
            self.count = BARS;
            for (bar, p) in self.parts.iter_mut().enumerate() {
                let wheel = wheels::wheel_of(key, bar);
                *p = part(wheel, bar, wheels::wheel_level(wheel));
            }
            // The percussion hangs on the contact of the 1' drawbar.
            self.struck = [3, 4].map(|bar| Part { contact: BARS as u8 - 1, ..self.parts[bar] });
        }
    }

    pub fn press(&mut self, key: u8, velocity: f32, tones: &Tones, touch: &Touch, chance: &mut Chance) {
        if !self.sounding {
            self.wire(key, tones);
            self.contacts = Default::default();
            self.env = 0.0;
        }
        self.volume_to = 1.0;
        if !self.sounding {
            self.volume.jump(1.0);
        }
        self.tuning = 0.0;
        let was_closed = self.sounding && self.stage != Stage::Open;
        self.down = true;
        self.sounding = true;
        self.stage = Stage::Attack;
        if !touch.attacks && !was_closed {
            self.env = 1.0;
        }
        self.gain = 1.0 - touch.velocity * (1.0 - velocity.powf(1.5));
        self.percussion = 1.0;
        let spread = SPREAD * (1.0 - 0.75 * velocity) * touch.sr;
        for contact in &mut self.contacts {
            let (wait, bounces, bounce) = (spread * chance.next(), chance.next() < touch.click, 0.0002 + 0.0006 * chance.next());
            contact.go(true, wait as u32, bounces, (bounce * touch.sr) as u32);
        }
    }

    pub fn release(&mut self, touch: &Touch, chance: &mut Chance) {
        if !std::mem::take(&mut self.down) {
            return;
        }
        if touch.releases {
            self.stage = Stage::Release;
        } else {
            self.open(LETGO * touch.sr, chance);
        }
    }

    fn open(&mut self, spread: f32, chance: &mut Chance) {
        self.stage = Stage::Open;
        for contact in &mut self.contacts {
            contact.go(false, (spread * chance.next()) as u32, false, 0);
        }
    }

    /// Ends it at once, whatever the envelope says.
    pub fn choke(&mut self, chance: &mut Chance) {
        self.down = false;
        if self.sounding {
            self.open(0.0, chance);
        }
    }

    /// The organ behind the keyboard changed, in a moment of silence.
    pub fn rewire(&mut self, key: u8, tones: &Tones) {
        if self.down {
            self.wire(key, tones);
        } else {
            self.silence();
        }
    }

    pub fn silence(&mut self) {
        self.down = false;
        self.sounding = false;
    }

    pub fn set_volume(&mut self, gain: f32) {
        self.volume_to = gain;
    }

    /// At a point of the grid.
    pub fn steer(&mut self, tones: &Tones) {
        self.volume.steer(self.volume_to);
        self.contacts.iter_mut().for_each(Contact::settle);
        let over = self.stage == Stage::Open && self.contacts.iter().all(|c| c.amount == 0.0 && c.moves == 0);
        if over || self.stage == Stage::Release && self.env < SILENT {
            self.sounding = self.down;
        }
        let ratio = if self.tuning == 0.0 { None } else { Some((f64::from(self.tuning) / 12.0).exp2()) };
        for p in self.parts[..self.count].iter_mut().chain(&mut self.struck) {
            // Where it has got to since the last point.
            p.offset = p.offset.wrapping_add(p.away.wrapping_mul(GRID as u32));
            let speed = tones.speed[usize::from(p.tone)];
            (p.away, p.mute) = (0, false);
            p.group = tones.group[usize::from(p.tone)];
            if let Some(ratio) = ratio {
                let wanted = f64::from(speed) * ratio;
                p.mute = wanted > 0.46 * 4_294_967_296.0;
                p.away = (wanted.min(4_294_967_295.0) as u32).wrapping_sub(speed);
                if tones.combo {
                    p.group = combo::group_of(wanted / 4_294_967_296.0 * f64::from(tones.sr)) as u8;
                }
            }
        }
    }

    /// How loud it is now, as a power, and which wheels its contacts are on: for the leakage.
    pub fn load(&self, levels: &[Glide; BARS], mut each: impl FnMut(usize, f32)) -> f32 {
        let env = self.env * self.gain * self.volume.now();
        let mut power = 0.0;
        for p in self.parts[..self.count].iter().filter(|p| self.contacts[usize::from(p.contact)].closed) {
            let level = levels[usize::from(p.contact)].now() * p.level * env;
            if level > 0.0 {
                power += level * level;
                each(usize::from(p.tone), level);
            }
        }
        power
    }

    /// Adds what it lets through to `out`, and its percussion to `struck`. `ring` is how far the
    /// percussion all keys share has fallen; `at` counts frames since the last point of the grid.
    #[allow(clippy::too_many_arguments)]
    pub fn play(
        &mut self,
        tones: &Tones,
        levels: &[Glide; BARS],
        reed: &Glide,
        touch: &Touch,
        percussion: bool,
        ring: &[f32],
        at: usize,
        out: &mut [f32],
        struck: &mut [f32],
    ) {
        let n = out.len();
        let mut open = [[0.0f32; GRID]; CONTACTS];
        let mut heard = [false; CONTACTS];
        for ((contact, open), heard) in self.contacts.iter_mut().zip(&mut open).zip(&mut heard) {
            *heard = contact.run(&mut open[..n], touch.contact);
        }
        // Volume, velocity and envelope together.
        let mut whole = [0.0f32; GRID];
        for (i, v) in whole[..n].iter_mut().enumerate() {
            match self.stage {
                Stage::Attack => {
                    self.env += touch.attack;
                    if self.env >= 1.0 {
                        self.env = 1.0;
                        self.stage = Stage::Hold;
                    }
                }
                Stage::Hold => self.env += (touch.sustain - self.env) * touch.decay,
                Stage::Release => self.env *= touch.release,
                Stage::Open => {}
            }
            *v = self.env * self.gain * self.volume.at(at + i);
        }
        for p in self.parts[..self.count].iter().filter(|p| !p.mute && heard[usize::from(p.contact)]) {
            let level = &levels[usize::from(p.contact)];
            if level.at(0) == 0.0 && level.now() == 0.0 {
                continue;
            }
            let open = &open[usize::from(p.contact)][..n];
            let (mut phase, speed) = tones.phase(p.tone, p.offset, p.away, at);
            let frames = out.iter_mut().zip(open).zip(&whole).enumerate();
            if tones.combo {
                let (flute, bright) = (&tones.voicing.flute[usize::from(p.group)], &tones.voicing.reed[usize::from(p.group)]);
                for (i, ((o, open), whole)) in frames {
                    let round = combo::read(flute, phase);
                    let v = round + (combo::read(bright, phase) - round) * reed.at(at + i);
                    *o += v * open * whole * p.level * level.at(at + i);
                    phase = phase.wrapping_add(speed);
                }
            } else {
                let table: &Table = tones.wheel(p.tone);
                for (i, ((o, open), whole)) in frames {
                    *o += combo::read(table, phase) * open * whole * p.level * level.at(at + i);
                    phase = phase.wrapping_add(speed);
                }
            }
        }
        if percussion && !tones.combo && heard[BARS - 1] {
            let p = &self.struck[usize::from(touch.third)];
            if !p.mute {
                let table = tones.wheel(p.tone);
                let (mut phase, speed) = tones.phase(p.tone, p.offset, p.away, at);
                for (i, o) in struck.iter_mut().enumerate() {
                    let ring = if touch.every { self.percussion } else { ring[i] };
                    *o += combo::read(table, phase) * open[BARS - 1][i] * whole[i] * ring;
                    self.percussion *= touch.percussion;
                    phase = phase.wrapping_add(speed);
                }
            }
        }
    }
}
