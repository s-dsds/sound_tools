//! One player with an instrument: takes notes, breathes, tongues and bends them, and gives back
//! what the bell sends out, one sample at a time at the rate of the models.

use crate::bell::{Bell, Shape};
use crate::gesture::{self, Lead, Moment, Style};
use crate::horn::Horn;
use crate::instrument;
use crate::params::{Articulation, SAX, TROMBONE};
use crate::tuning::Row;

/// Samples between two looks at the gesture.
pub const TICK: usize = 32;
/// How loud the breath is beside the tone. The brass covers more of it than the reed.
const HISS: [f32; 3] = [18.0, 70.0, 1.5];
/// How long the air rings on after the breath has stopped.
const RING: f32 = 0.18;
/// Notes on their way to a player who is a little late.
const QUEUE: usize = 8;

/// What a player is told.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Cue {
    /// Tongue a new note.
    Start { key: u8, velocity: f32, how: Articulation },
    /// Go on to another without tonguing.
    Slur { key: u8, velocity: f32 },
    Stop,
}

/// What reaches a sounding note from outside while it lasts.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Touch {
    /// Semitones: pitch wheel, tuning of the host, section tuning.
    pub bend: f32,
    /// Multiplies the breath, 1 as played.
    pub volume: f32,
    /// Extra breath, 0..=1.
    pub pressure: f32,
    /// Extra vibrato, 0..=1.
    pub vibrato: f32,
    /// -1..=1 on top of the player's brightness.
    pub bright: f32,
}

impl Default for Touch {
    fn default() -> Self {
        Self { bend: 0.0, volume: 1.0, pressure: 0.0, vibrato: 0.0, bright: 0.0 }
    }
}

/// Small random numbers that depend on nothing but what was played before.
#[derive(Clone, Copy)]
struct Dice(u32);

impl Dice {
    /// -1..1
    #[inline]
    fn roll(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0 as i32 as f32 / 2_147_483_648.0
    }
}

pub struct Player {
    who: usize,
    rate: f32,
    horn: Horn,
    bell: Bell,
    queue: [(u32, Cue); QUEUE],
    queued: usize,
    sounding: bool,
    /// Samples since the note began, and since it was let go.
    age: u64,
    let_go: Option<u64>,
    how: Articulation,
    force: f32,
    /// Slurred from one pitch to the next.
    from: f32,
    to: f32,
    slurred: f32,
    /// Lateness of this note in samples; cents, force and speed of vibrato of this player on it.
    late: u32,
    cents: f32,
    lean: f32,
    haste: f32,
    /// Turns of the vibrato and the growl.
    swing: f32,
    rasp: f32,
    wander: [f32; 2],
    dice: Dice,
    /// Loudness after the bell, and how it moves per sample.
    gain: f32,
    gain_step: f32,
    /// Noise in the slit, beside it, and of valves and keys.
    slit: f32,
    hiss: f32,
    click: f32,
    last_noise: f32,
    thud: f32,
    left: usize,
    /// For the editor: semitones off the note, breath, loudness.
    pub bent: f32,
    pub blown: f32,
    pub heard: f32,
}

impl Player {
    /// `who` as in the parameter table, at the rate of the models.
    pub fn new(who: usize, seat: u32, rate: f64) -> Self {
        Self {
            who,
            rate: rate as f32,
            horn: Horn::new(instrument::of(who), rate),
            bell: Bell::new(rate),
            queue: [(0, Cue::Stop); QUEUE],
            queued: 0,
            sounding: false,
            age: 0,
            let_go: None,
            how: Articulation::Plain,
            force: 0.0,
            from: 60.0,
            to: 60.0,
            slurred: 1.0,
            late: 0,
            cents: 0.0,
            lean: 0.0,
            haste: 1.0,
            swing: 0.0,
            rasp: 0.0,
            wander: [0.0; 2],
            dice: Dice(Self::seed(who, seat)),
            gain: 0.0,
            gain_step: 0.0,
            slit: 0.0,
            hiss: 0.0,
            click: 0.0,
            last_noise: 0.0,
            thud: 0.0,
            left: 0,
            bent: 0.0,
            blown: 0.0,
            heard: 0.0,
        }
    }

    fn seed(who: usize, seat: u32) -> u32 {
        (0x9E37_79B9u32 ^ (who as u32 + 1).wrapping_mul(0x85EB_CA6B)).wrapping_add(seat.wrapping_mul(0xC2B2_AE35)) | 1
    }

    /// Silence, and the dice as they were at the start: the same notes then sound the same.
    pub fn reset(&mut self, seat: u32) {
        self.horn.reset();
        self.bell.reset();
        (self.queued, self.sounding, self.left, self.heard) = (0, false, 0, 0.0);
        (self.gain, self.gain_step, self.last_noise, self.thud, self.click) = (0.0, 0.0, 0.0, 0.0, 0.0);
        self.wander = [0.0; 2];
        self.dice = Dice(Self::seed(self.who, seat));
    }

    /// Whether nothing is sounding or on its way.
    pub fn is_idle(&self) -> bool {
        !self.sounding && self.queued == 0
    }

    /// Whether the note is held (or about to start).
    pub fn is_held(&self) -> bool {
        self.queued > 0 || (self.sounding && self.let_go.is_none())
    }

    /// Hears a cue, and follows it a little late, as people do.
    pub fn cue(&mut self, cue: Cue, style: &Style, lead: &Lead) {
        if let Cue::Start { .. } = cue {
            let loose = lead.looseness;
            // The trumpet leads; the slide and the reed speak a touch later.
            let habit = [0.10, 0.45, 0.30][self.who.min(2)];
            self.late = (loose * (0.012 * (self.dice.roll() + 1.0) + 0.016 * habit) * self.rate) as u32;
            self.cents = loose * 9.0 * self.dice.roll();
            self.lean = loose * 0.10 * self.dice.roll();
            self.haste = 1.0 + 0.08 * self.dice.roll();
        }
        if self.queued == QUEUE {
            let (_, first) = self.queue[0];
            self.queue.copy_within(1.., 0);
            self.queued -= 1;
            self.follow(first, style, lead);
        }
        // Never before one that was given earlier.
        let wait = self.late.max(self.queue[..self.queued].last().map_or(0, |q| q.0));
        self.queue[self.queued] = (wait, cue);
        self.queued += 1;
    }

    fn follow(&mut self, cue: Cue, style: &Style, lead: &Lead) {
        match cue {
            Cue::Start { key, velocity, how } => {
                if self.sounding {
                    self.horn.tongue();
                } else {
                    self.horn.reset();
                    self.bell.reset();
                    self.bell.shape = Shape::new(style.mute, self.horn.what.size, style.bright, lead.hand);
                    self.bell.retune(f64::from(self.rate));
                    self.gain = 0.0;
                }
                (self.sounding, self.age, self.let_go, self.how) = (true, 0, None, how);
                self.force = style.force(velocity);
                (self.from, self.to, self.slurred) = (f32::from(key), f32::from(key), 1.0);
                self.swing = 0.5 * (self.dice.roll() + 1.0) * lead.looseness;
                self.rasp = 0.0;
                self.click = 0.35;
                self.left = 0;
                let (pitch, breath, _) = self.target(style, lead, &Touch::default());
                self.horn.jump(pitch, breath, 0.0);
            }
            Cue::Slur { key, velocity } => {
                if !self.sounding || self.let_go.is_some() {
                    return self.follow(Cue::Start { key, velocity, how: lead.articulation }, style, lead);
                }
                self.from = self.pitch();
                (self.to, self.slurred) = (f32::from(key), 0.0);
                self.force = style.force(velocity);
                self.click = 1.0;
            }
            Cue::Stop => {
                if self.sounding && self.let_go.is_none() {
                    self.let_go = Some(0);
                }
            }
        }
    }

    /// The note being played, on its way when slurred.
    fn pitch(&self) -> f32 {
        self.from + (self.to - self.from) * gesture::ease(self.slurred)
    }

    fn moment(&self) -> Moment {
        Moment { age: self.age as f32 / self.rate, let_go: self.let_go.map(|t| t as f32 / self.rate) }
    }

    /// Pitch for the model (tuning made up for), breath and share of the pressure.
    fn target(&mut self, style: &Style, lead: &Lead, touch: &Touch) -> (f64, f64, f64) {
        let now = self.moment();
        let what = self.horn.what;
        let air = gesture::breath(self.how, style, lead, now);

        // Everything a player does by will.
        let volume = (lead.breath * touch.volume).clamp(0.0, 2.0);
        let mut force = (self.force + self.lean + air.add + 0.45 * touch.pressure) * volume.min(1.0) + 0.25 * (volume - 1.0).max(0.0);
        let mut press = air.press * gesture::ease(volume / 0.12);
        // Slurs pass between two notes with a little less breath.
        force -= 0.10 * (1.0 - (2.0 * self.slurred - 1.0).abs());

        let come = gesture::vibrato(self.how, style, now);
        let depth = style.vib_depth * come + 45.0 * (lead.vibrato + touch.vibrato).min(1.5);
        let turn = (std::f32::consts::TAU * self.swing).sin();
        // Jaw and slide move more than the breath, but the breath goes along.
        force += 0.0018 * depth * turn;

        if self.how == Articulation::Growl {
            let wave = (std::f32::consts::TAU * self.rasp).sin();
            // The flutter interrupts the air; the voice only adds to it.
            press *= if self.who == SAX { 1.0 + 0.4 * style.growl * wave } else { 1.0 - 0.9 * style.growl * gesture::ease(0.5 + 0.8 * wave) };
        }
        force += 0.02 * self.wander[0];

        let bend = f64::from(gesture::bend(self.how, style, now));
        let bend = if matches!(self.how, Articulation::Fall | Articulation::Doit) { gesture::stairs(bend, what.stairs) } else { bend };
        let base = self.pitch();
        let off = bend + f64::from(touch.bend) + f64::from(depth * turn + self.cents + 2.2 * self.wander[1]) * 0.01;
        self.bent = off as f32;
        let breath = f64::from(force).clamp(0.0, 1.15);
        self.blown = force.clamp(0.0, 1.15) * press;
        // What the horn is off by depends on where it really sounds, bent or not.
        let row = Self::row(what.tuning, what.low, base + self.bent);
        (f64::from(base) + off - 0.01 * row.cents(breath), breath, f64::from(press))
    }

    /// The tuning table at a pitch between two keys.
    fn row(rows: &[Row], low: u8, pitch: f32) -> Row {
        let x = (pitch - f32::from(low)).clamp(0.0, (rows.len() - 1) as f32);
        let i = (x as usize).min(rows.len() - 2);
        let f = x - i as f32;
        let (a, b) = (&rows[i], &rows[i + 1]);
        Row(std::array::from_fn(|k| a.0[k] + (b.0[k] - a.0[k]) * f), a.1 + (b.1 - a.1) * f)
    }

    fn tick(&mut self, style: &Style, lead: &Lead, touch: &Touch) {
        let seconds = TICK as f32 / self.rate;
        self.age += TICK as u64;
        if let Some(r) = &mut self.let_go {
            *r += TICK as u64;
        }
        let slur = if self.who == TROMBONE { lead.slide } else { lead.slur };
        self.slurred = (self.slurred + seconds / slur.max(0.001)).min(1.0);
        self.swing = (self.swing + seconds * style.vib_rate * self.haste * (1.0 + 0.1 * self.wander[0])).fract();
        self.rasp = (self.rasp + seconds * style.growl_rate * (1.0 + 0.12 * self.wander[1])).fract();
        for w in &mut self.wander {
            // Noise through a slow filter, about 1 at its highest.
            *w += 14.0 * seconds * (9.0 * self.dice.roll() * (0.004 / seconds).sqrt().min(6.0) - *w);
        }

        let (pitch, breath, press) = self.target(style, lead, touch);
        self.horn.aim(pitch, breath, press, TICK);

        let what = self.horn.what;
        let row = Self::row(what.tuning, what.low, self.pitch());
        let even = -0.6 * row.1;
        let db = f64::from(style.level_db + even) + what.level_db + what.reach_db * (breath - 0.75);
        // What rings on in the tube fades with the breath, or a cut note would never be cut.
        let goal = 10f32.powf(db as f32 / 20.0) * (press as f32).clamp(0.0, 1.0).sqrt();
        self.gain_step = (goal - self.gain) / TICK as f32;

        // A quiet note is played with the tone covered: less reaches the listener up high.
        let bright = (style.bright + touch.bright + 0.45 * (breath as f32 - 0.75).min(0.0)).clamp(-1.0, 1.0);
        let shape = Shape::new(style.mute, what.size, bright, lead.hand);
        if shape != self.bell.shape {
            self.bell.shape.follow(&shape, (seconds / 0.008).min(1.0));
            self.bell.retune(f64::from(self.rate));
        }

        let start = (-(self.age as f32) / self.rate / 0.018).exp() * style.tongue;
        self.slit = 0.012 + lead.air * (0.05 + 0.35 * start);
        self.hiss = HISS[self.who] * lead.air * (0.0035 + 0.012 * start) * (self.horn.mouth() as f32).min(1.0).sqrt();
        self.click *= (-seconds / 0.005).exp();
        if self.click < 1e-6 {
            // All the way: numbers too small to hear are slow to compute with.
            (self.click, self.thud) = (0.0, 0.0);
        }

        let now = gesture::seen(self.how, lead, self.moment());
        if now.let_go.is_some_and(|r| r > gesture::tail(self.how, style) + RING) {
            self.sounding = false;
            self.heard = 0.0;
        }
    }

    /// One sample.
    #[inline]
    pub fn sample(&mut self, style: &Style, lead: &Lead, touch: &Touch) -> f32 {
        while self.queued > 0 && self.queue[0].0 == 0 {
            let (_, cue) = self.queue[0];
            self.queue.copy_within(1.., 0);
            self.queued -= 1;
            self.follow(cue, style, lead);
        }
        for q in &mut self.queue[..self.queued] {
            q.0 -= 1;
        }
        if !self.sounding {
            return 0.0;
        }
        if self.left == 0 {
            self.tick(style, lead, touch);
            self.left = TICK;
        }
        self.left -= 1;
        let noise = self.dice.roll();
        let blown = self.horn.tick(f64::from(self.slit * noise)) as f32;
        let bright_noise = 0.5 * (noise - self.last_noise);
        self.last_noise = noise;
        // Valves and pads: a dull knock.
        self.thud += 0.12 * (noise * self.click - self.thud);
        self.gain += self.gain_step;
        let y = self.gain * self.bell.tick(blown + self.hiss * bright_noise) + 0.02 * self.thud * lead.air;
        self.heard = self.heard.max(y.abs());
        y
    }
}
