//! The engine: notes in, sound out.
//!
//! ```text
//! note_on ─ voicing ─┬─ trumpet:   up to six seats ─┐
//!                    ├─ trombone:  up to six seats ─┼─ stage (stereo) ─ ½ rate ─ output
//!                    └─ saxophone: up to six seats ─┘
//! ```
//!
//! Sound is made in steps of [`STEP`] frames on a grid counted from the engine's own first frame.
//! Whatever happens between two grid lines counts from the next one, a third of a millisecond late
//! at most, and the size of the host's blocks changes nothing. A note that starts takes the
//! articulation that was set when it was given.
//!
//! Nothing here allocates, locks or frees after [`Engine::new`].

use crate::gesture::{Lead, Style};
use crate::halve::Halve;
use crate::instrument;
use crate::params::{self, Articulation, Values, PLAYERS, SAX, TROMBONE, TRUMPET};
use crate::player::{Cue, Player, Touch, TICK};
use crate::telemetry::{Glance, Telemetry};
use crate::voicing::{fold, Voicing};

/// Frames made at once.
pub const STEP: usize = TICK / 2;
/// Notes one player's instrument can sound at the same time.
pub const SEATS: usize = 6;
/// Notes and releases that can wait for the next step.
const WAITING: usize = 64;
/// Time constant of the wheels, of note expressions and of what the whole section does.
const SMOOTH: f64 = 0.006;
/// Fade of a note that is cut.
const CUT: f64 = 0.004;
/// Steps of silence after the last note until the engine sleeps: enough for the filter to empty.
const DRAIN: usize = 5;
/// Up to here (-3 dB) the output is what was played.
const KNEE: f32 = 0.7;

/// Rounds off what goes above the knee, so the shortest crests of a loud stab stay below full
/// scale instead of being cut off by whatever comes next.
#[inline]
fn rounded(x: f32) -> f32 {
    let over = x.abs() - KNEE;
    if over <= 0.0 {
        return x;
    }
    const ROOM: f32 = 1.0 - KNEE;
    (KNEE + ROOM * (over / ROOM).tanh()).copysign(x)
}

/// What can be moved on one note while it sounds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Expression {
    /// Semitones.
    Tuning,
    /// Multiplies the breath: 1 as played, 0 nothing. A crescendo gets brighter, too.
    Volume,
    /// -1..=1, on top of the player's place.
    Pan,
    /// Extra breath, 0..=1.
    Pressure,
    /// Extra vibrato, 0..=1.
    Vibrato,
    /// -1..=1, on top of the player's brightness.
    Brightness,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Event {
    On { key: u8, velocity: f32, how: Articulation },
    Off { key: u8 },
}

/// One player on one note. All seats of an instrument share its settings.
struct Seat {
    player: Player,
    /// The key it answers to.
    key: u8,
    held: bool,
    /// What it sounds.
    sounds: u8,
    touch: Touch,
    pan: f32,
    /// Gains left and right, None before the first step of a note.
    gains: Option<[f32; 2]>,
    /// 1, or on its way to 0 when cut.
    fade: f32,
    cut: bool,
    /// When it started.
    stamp: u64,
}

pub struct Engine {
    /// Plain parameter values; write them at any time.
    pub values: Values,
    sample_rate: f64,
    seats: Vec<Seat>,
    waiting: [Event; WAITING],
    /// How many wait.
    due: usize,
    /// Note expressions by key: tuning, volume, pan and so on.
    touch: [(Touch, f32); 128],
    /// Keys down with their velocities, the latest last; for Solo.
    keys: [(u8, f32); 128],
    down: usize,
    count: u64,
    /// Steps since the beginning, silent ones too.
    clock: u64,
    /// Wheel (-1..=1), modulation, channel pressure, expression pedal.
    wheel: f32,
    modulation: f32,
    pressure: f32,
    pedal: f32,
    /// The section as it is now, on its way to the knobs.
    now: Lead,
    turn: f32,
    follow: f32,
    fade_step: f32,
    halves: [Halve; 2],
    bus: [[f32; TICK]; 2],
    out: [[f32; STEP]; 2],
    used: usize,
    quiet: usize,
    asleep: bool,
    levels: [f32; PLAYERS],
    peak: [f32; 2],
    fall: f32,
}

fn seat_number(who: usize, n: usize) -> usize {
    who * SEATS + n
}

/// Left and right for a place on the stage, equal in power, 1 in the middle.
fn place(pan: f32) -> [f32; 2] {
    let a = (pan.clamp(-1.0, 1.0) + 1.0) * std::f32::consts::FRAC_PI_4;
    [std::f32::consts::SQRT_2 * a.cos(), std::f32::consts::SQRT_2 * a.sin()]
}

fn unit(v: f32, or: f32) -> f32 {
    if v.is_finite() { v.clamp(0.0, 1.0) } else { or }
}

impl Engine {
    /// Allocates everything; nothing after this allocates. Starts with every parameter at its
    /// default.
    pub fn new(sample_rate: f64) -> Self {
        let rate = if sample_rate.is_finite() { sample_rate.clamp(8000.0, 768_000.0) } else { 48_000.0 };
        let values = params::defaults();
        let seats = (0..PLAYERS * SEATS).map(|i| Seat {
            player: Player::new(i / SEATS, (i % SEATS) as u32, 2.0 * rate),
            key: 0,
            held: false,
            sounds: 0,
            touch: Touch::default(),
            pan: 0.0,
            gains: None,
            fade: 1.0,
            cut: false,
            stamp: 0,
        });
        let step = STEP as f64 / rate;
        Self {
            values,
            sample_rate: rate,
            seats: seats.collect(),
            waiting: [Event::Off { key: 0 }; WAITING],
            due: 0,
            touch: [(Touch::default(), 0.0); 128],
            keys: [(0, 0.0); 128],
            down: 0,
            count: 0,
            clock: 0,
            wheel: 0.0,
            modulation: 0.0,
            pressure: 0.0,
            pedal: 1.0,
            now: Lead::read(&values),
            turn: 0.0,
            follow: (1.0 - (-step / SMOOTH).exp()) as f32,
            fade_step: (step / CUT) as f32,
            halves: Default::default(),
            bus: [[0.0; TICK]; 2],
            out: [[0.0; STEP]; 2],
            used: STEP,
            quiet: 0,
            asleep: true,
            levels: [0.0; PLAYERS],
            peak: [0.0; 2],
            fall: (-step / 0.09).exp() as f32,
        }
    }

    pub fn sample_rate(&self) -> f64 {
        self.sample_rate
    }

    /// Frames between a note and the sound of it, apart from the players' own lateness.
    pub fn latency(&self) -> usize {
        crate::halve::DELAY
    }

    /// A key goes down, played as the Articulation parameter says now.
    pub fn note_on(&mut self, key: u8, velocity: f32) {
        let how = Articulation::from_value(self.values[params::section(params::sect::ARTICULATION)]);
        self.note_on_with(key, velocity, how);
    }

    /// The same, played as `how` says.
    pub fn note_on_with(&mut self, key: u8, velocity: f32, how: Articulation) {
        let key = key.min(127);
        self.touch[usize::from(key)] = (Touch::default(), 0.0);
        self.wait(Event::On { key, velocity: unit(velocity, 0.8), how });
        self.wake();
    }

    pub fn note_off(&mut self, key: u8) {
        self.wait(Event::Off { key: key.min(127) });
    }

    /// Cuts the key's note without its release.
    pub fn choke(&mut self, key: u8) {
        self.deal();
        self.lift(key);
        for seat in self.seats.iter_mut().filter(|s| s.key == key && !s.player.is_idle()) {
            (seat.cut, seat.held) = (true, false);
        }
    }

    /// Lets go of every key.
    pub fn all_notes_off(&mut self) {
        self.deal();
        self.down = 0;
        let (lead, values) = (self.now, self.values);
        for (i, seat) in self.seats.iter_mut().enumerate().filter(|(_, s)| s.held) {
            seat.held = false;
            seat.player.clock = self.clock;
            seat.player.cue(Cue::Stop, &Style::read(&values, i / SEATS), &lead);
        }
    }

    /// Silence within a few milliseconds.
    pub fn all_off(&mut self) {
        (self.due, self.down) = (0, 0);
        for seat in self.seats.iter_mut().filter(|s| !s.player.is_idle()) {
            (seat.cut, seat.held) = (true, false);
        }
    }

    /// Moves something on the notes of one key, or of all keys that sound (None). A new note
    /// starts without any.
    pub fn expression(&mut self, key: Option<u8>, what: Expression, value: f32) {
        if !value.is_finite() {
            return;
        }
        let set = |(touch, pan): &mut (Touch, f32)| match what {
            Expression::Tuning => touch.bend = value.clamp(-60.0, 60.0),
            Expression::Volume => touch.volume = value.clamp(0.0, 4.0),
            Expression::Pan => *pan = value.clamp(-1.0, 1.0),
            Expression::Pressure => touch.pressure = value.clamp(0.0, 1.0),
            Expression::Vibrato => touch.vibrato = value.clamp(0.0, 1.0),
            Expression::Brightness => touch.bright = value.clamp(-1.0, 1.0),
        };
        match key {
            Some(key) => set(&mut self.touch[usize::from(key.min(127))]),
            None => self.touch.iter_mut().for_each(set),
        }
    }

    /// The pitch wheel, -1..=1.
    pub fn pitch_bend(&mut self, bend: f32) {
        self.wheel = if bend.is_finite() { bend.clamp(-1.0, 1.0) } else { 0.0 };
    }

    /// The modulation wheel, 0..=1: vibrato.
    pub fn mod_wheel(&mut self, value: f32) {
        self.modulation = unit(value, 0.0);
    }

    /// Pressure on the keyboard, 0..=1: extra breath.
    pub fn pressure(&mut self, value: f32) {
        self.pressure = unit(value, 0.0);
    }

    /// The expression pedal or a breath controller, 0..=1: how much of the breath is given.
    pub fn pedal(&mut self, value: f32) {
        self.pedal = unit(value, 1.0);
    }

    /// Nothing sounds: until the next note, `process` only writes silence.
    pub fn is_idle(&self) -> bool {
        self.asleep
    }

    /// As new, with the same values.
    pub fn reset(&mut self) {
        for (i, seat) in self.seats.iter_mut().enumerate() {
            seat.player.reset((i % SEATS) as u32);
            (seat.held, seat.cut, seat.fade, seat.gains, seat.stamp) = (false, false, 1.0, None, 0);
        }
        (self.due, self.down, self.count, self.clock) = (0, 0, 0, 0);
        self.touch = [(Touch::default(), 0.0); 128];
        (self.wheel, self.modulation, self.pressure, self.pedal) = (0.0, 0.0, 0.0, 1.0);
        self.used = STEP;
        self.sleep();
    }

    /// Renders the next frames, over what `left` and `right` hold.
    pub fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        let frames = left.len().min(right.len());
        left[frames..].fill(0.0);
        right[frames..].fill(0.0);
        let mut done = 0;
        while done < frames {
            if self.used == STEP {
                self.clock += 1;
                if !self.asleep {
                    self.step();
                }
                self.used = 0;
            }
            let n = (STEP - self.used).min(frames - done);
            left[done..done + n].copy_from_slice(&self.out[0][self.used..self.used + n]);
            right[done..done + n].copy_from_slice(&self.out[1][self.used..self.used + n]);
            self.used += n;
            done += n;
        }
    }

    /// A snapshot for the editor.
    pub fn telemetry(&self) -> Telemetry {
        let players = std::array::from_fn(|who| {
            let seats = &self.seats[seat_number(who, 0)..seat_number(who, SEATS)];
            // The note started last.
            let seat = seats.iter().filter(|s| !s.player.is_idle()).max_by_key(|s| s.stamp);
            Glance {
                key: seat.map(|s| s.sounds),
                bend: seat.map_or(0.0, |s| s.player.bent),
                breath: seat.map_or(0.0, |s| s.player.blown),
                level: self.levels[who],
            }
        });
        Telemetry { players, peak: self.peak }
    }

    fn wait(&mut self, event: Event) {
        if self.due == WAITING {
            self.deal();
        }
        self.waiting[self.due] = event;
        self.due += 1;
    }

    fn press(&mut self, key: u8, velocity: f32) {
        self.lift(key);
        // Each key is in the list once and there are 128 of them, so there is always room.
        self.keys[self.down] = (key, velocity);
        self.down += 1;
    }

    fn lift(&mut self, key: u8) {
        if let Some(i) = self.keys[..self.down].iter().position(|k| k.0 == key) {
            self.keys.copy_within(i + 1..self.down, i);
            self.down -= 1;
        }
    }

    /// Hands what has waited to the players.
    fn deal(&mut self) {
        let mut i = 0;
        let goal = Lead::read(&self.values);
        (self.now.voicing, self.now.solo, self.now.make, self.now.seat) = (goal.voicing, goal.solo, goal.make, goal.seat);
        while i < self.due {
            match self.waiting[i] {
                Event::Off { key } => self.stop(key),
                Event::On { key, velocity, how } if goal.solo => self.solo(key, velocity, how),
                Event::On { .. } if goal.voicing == Voicing::Divide => {
                    // Everything struck together is dealt out from the top.
                    let mut n = 1;
                    while i + n < self.due && matches!(self.waiting[i + n], Event::On { .. }) {
                        n += 1;
                    }
                    let height = |e: &Event| match e {
                        Event::On { key, .. } | Event::Off { key } => std::cmp::Reverse(*key),
                    };
                    self.waiting[i..i + n].sort_unstable_by_key(height);
                    for at in i..i + n {
                        if let Event::On { key, velocity, how } = self.waiting[at] {
                            self.divide(key, velocity, how);
                        }
                    }
                    i += n - 1;
                }
                Event::On { key, velocity, how } => {
                    self.press(key, velocity);
                    for who in 0..PLAYERS {
                        self.chord(who, key, velocity, how);
                    }
                }
            }
            i += 1;
        }
        self.due = 0;
    }

    /// One key for the free player it suits best: from the top trumpet, saxophone, trombone.
    fn divide(&mut self, key: u8, velocity: f32, how: Articulation) {
        self.press(key, velocity);
        let busy = |who: usize| self.seats[seat_number(who, 0)..seat_number(who, SEATS)].iter().filter(|s| s.held).count();
        let values = &self.values;
        let playing = [TRUMPET, SAX, TROMBONE].into_iter().filter(|who| Style::read(values, *who).on);
        let make = self.now.make;
        let reach = |who: usize| {
            let what = instrument::made(who, make);
            let sounding = i32::from(key) + 12 * Style::read(values, who).octave;
            !(i32::from(what.low)..=i32::from(what.high)).contains(&sounding)
        };
        if let Some(who) = playing.min_by_key(|who| (busy(*who), reach(*who))) {
            self.chord(who, key, velocity, how);
        }
    }

    /// The key a player sounds for a key of the host.
    fn sounding(&self, who: usize, key: u8) -> u8 {
        let what = instrument::made(who, self.now.make);
        let style = Style::read(&self.values, who);
        let key = i32::from(key) + self.now.voicing.offsets()[who] + 12 * style.octave;
        fold(key, i32::from(what.low), i32::from(what.high)) as u8
    }

    /// Starts `key` on a seat of its own.
    fn chord(&mut self, who: usize, key: u8, velocity: f32, how: Articulation) {
        let all = seat_number(who, 0)..seat_number(who, SEATS);
        let seats = &self.seats[all.clone()];
        // The same key again is tongued again; else a free seat, one fading out, one let go, the
        // oldest.
        let again = seats.iter().position(|s| s.key == key && !s.cut && !s.player.is_idle());
        let n = again.or_else(|| (0..SEATS).min_by_key(|n| {
            let s = &seats[*n];
            (!s.player.is_idle(), s.held, !s.cut, s.stamp)
        }));
        self.start(all.start + n.unwrap_or(0), key, velocity, how);
    }

    fn start(&mut self, i: usize, key: u8, velocity: f32, how: Articulation) {
        let who = i / SEATS;
        let style = Style::read(&self.values, who);
        if !style.on {
            return;
        }
        let sounds = self.sounding(who, key);
        self.count += 1;
        let seat = &mut self.seats[i];
        if seat.cut {
            seat.player.reset((i % SEATS) as u32);
        }
        if seat.player.is_idle() {
            (seat.gains, seat.touch, seat.pan) = (None, self.touch[usize::from(key)].0, self.touch[usize::from(key)].1);
        }
        (seat.key, seat.held, seat.sounds, seat.stamp) = (key, true, sounds, self.count);
        (seat.cut, seat.fade) = (false, 1.0);
        seat.player.clock = self.clock;
        seat.player.cue(Cue::Start { key: sounds, velocity, how }, &style, &self.now);
    }

    /// One line: a key pressed while another is held is slurred.
    fn solo(&mut self, key: u8, velocity: f32, how: Articulation) {
        self.press(key, velocity);
        for who in 0..PLAYERS {
            let i = seat_number(who, 0);
            if self.seats[i].held && !self.seats[i].cut {
                self.slur(i, key, velocity);
            } else {
                self.start(i, key, velocity, how);
            }
        }
    }

    fn slur(&mut self, i: usize, key: u8, velocity: f32) {
        let sounds = self.sounding(i / SEATS, key);
        let style = Style::read(&self.values, i / SEATS);
        self.count += 1;
        let seat = &mut self.seats[i];
        (seat.key, seat.sounds, seat.stamp) = (key, sounds, self.count);
        seat.player.clock = self.clock;
        seat.player.cue(Cue::Slur { key: sounds, velocity }, &style, &self.now);
    }

    fn stop(&mut self, key: u8) {
        self.lift(key);
        let back = if self.now.solo { self.keys[..self.down].last().copied() } else { None };
        for i in 0..self.seats.len() {
            if !self.seats[i].held || self.seats[i].key != key {
                continue;
            }
            match back {
                // Back to the key that is still down.
                Some((key, velocity)) if i % SEATS == 0 => self.slur(i, key, velocity),
                _ => {
                    let style = Style::read(&self.values, i / SEATS);
                    let seat = &mut self.seats[i];
                    seat.held = false;
                    seat.player.clock = self.clock;
                    seat.player.cue(Cue::Stop, &style, &self.now);
                }
            }
        }
    }

    /// The section as knobs, wheel and pedal say.
    fn goal(&self) -> Lead {
        let lead = Lead::read(&self.values);
        Lead { breath: lead.breath * self.pedal, vibrato: (lead.vibrato + self.modulation).min(1.0), ..lead }
    }

    fn wake(&mut self) {
        self.quiet = 0;
        if self.asleep {
            self.asleep = false;
            // Knobs and wheels moved in silence have long arrived.
            self.now = self.goal();
            self.turn = self.wheel;
        }
    }

    fn sleep(&mut self) {
        self.asleep = true;
        self.quiet = 0;
        self.halves.iter_mut().for_each(Halve::reset);
        self.out = [[0.0; STEP]; 2];
        (self.levels, self.peak) = ([0.0; PLAYERS], [0.0; 2]);
    }

    /// Makes the next [`STEP`] frames.
    fn step(&mut self) {
        let goal = self.goal();
        let before = self.now;
        let k = self.follow;
        let near = |a: f32, b: f32| if (b - a).abs() < 1e-5 { b } else { a + k * (b - a) };
        // Some things must not jump, the rest is read as it is.
        self.now = Lead {
            breath: near(before.breath, goal.breath),
            vibrato: near(before.vibrato, goal.vibrato),
            volume_db: near(before.volume_db, goal.volume_db),
            tune: near(before.tune, goal.tune),
            spread: near(before.spread, goal.spread),
            hand: near(before.hand, goal.hand),
            ..goal
        };
        self.turn = near(self.turn, self.wheel);
        self.deal();

        self.bus = [[0.0; TICK]; 2];
        let lead = &self.now;
        let volume = if lead.volume_db <= -59.9 { 0.0 } else { 10f32.powf(lead.volume_db / 20.0) };
        let bend = self.turn * lead.bend + 0.01 * lead.tune;
        let mut sounding = false;
        for who in 0..PLAYERS {
            let style = Style::read(&self.values, who);
            let mut heard = 0.0f32;
            for n in 0..SEATS {
                let seat = &mut self.seats[seat_number(who, n)];
                if seat.player.is_idle() {
                    continue;
                }
                sounding = true;
                if !style.on {
                    seat.cut = true;
                    seat.held = false;
                }
                let (goal, pan) = self.touch[usize::from(seat.key)];
                // What a released note had stays; a new note on the same key starts afresh.
                let t = &mut seat.touch;
                (t.bend, t.volume, t.pressure) = (near(t.bend, goal.bend), near(t.volume, goal.volume), near(t.pressure, goal.pressure));
                (t.vibrato, t.bright) = (near(t.vibrato, goal.vibrato), near(t.bright, goal.bright));
                seat.pan = near(seat.pan, pan);
                let mut touch = seat.touch;
                touch.bend += bend;
                touch.pressure = (touch.pressure + self.pressure).min(1.0);

                let fade = if seat.cut { (seat.fade - self.fade_step).max(0.0) } else { 1.0 };
                let to = place(style.pan * lead.spread + seat.pan).map(|g| g * volume * fade);
                let from = seat.gains.unwrap_or(to);
                (seat.gains, seat.fade) = (Some(to), fade);
                let slope = [(to[0] - from[0]) / TICK as f32, (to[1] - from[1]) / TICK as f32];
                let [left, right] = &mut self.bus;
                for (i, (l, r)) in left.iter_mut().zip(right).enumerate() {
                    let y = seat.player.sample(&style, lead, &touch);
                    *l += y * (from[0] + slope[0] * i as f32);
                    *r += y * (from[1] + slope[1] * i as f32);
                }
                heard = heard.max(seat.player.heard);
                seat.player.heard = 0.0;
                if seat.cut && fade == 0.0 {
                    seat.player.reset(n as u32);
                    (seat.cut, seat.fade, seat.gains) = (false, 1.0, None);
                }
            }
            self.levels[who] = (self.levels[who] * self.fall).max(heard);
        }

        if self.bus.iter().flatten().any(|x| !x.is_finite()) {
            // Nothing upstream should do this; if it does, one step is lost and not the session.
            self.bus = [[0.0; TICK]; 2];
            self.halves.iter_mut().for_each(Halve::reset);
            for (i, seat) in self.seats.iter_mut().enumerate() {
                seat.player.reset((i % SEATS) as u32);
                (seat.held, seat.gains) = (false, None);
            }
        }
        for ((half, bus), (out, peak)) in self.halves.iter_mut().zip(&self.bus).zip(self.out.iter_mut().zip(&mut self.peak)) {
            for (pair, y) in bus.chunks_exact(2).zip(out.iter_mut()) {
                *y = rounded(half.tick(pair[0], pair[1]));
            }
            *peak = out.iter().fold(*peak * self.fall, |p, y| p.max(y.abs()));
        }
        if sounding {
            self.quiet = 0;
        } else {
            self.quiet += 1;
            if self.quiet > DRAIN {
                self.sleep();
            }
        }
    }
}
