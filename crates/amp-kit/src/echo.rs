//! Tape echo.
//!
//! A loop of tape runs past a writing and a reading head. Turning the time does not move the
//! heads: it changes the speed of the motor, which takes a moment. What is already on the tape is
//! then read faster or slower than it was written, so its pitch bends, by exactly the ratio of the
//! two times once the motor has settled, until the loop has gone round once. That is the sound of
//! a hand on the knob of a dub echo.
//!
//! To get this right the unit does not glide a delay. It writes down how far the tape has moved,
//! and finds the moment when the piece that is under the reading head now was written.
//!
//! Every round is filtered once more, bumped in the lows as heads do, and squeezed by the tape.
//! The filters are levelled so that their loudest frequency comes back exactly as loud as
//! Feedback says: at 90 % it holds, above that it grows until the tape is full, and stays there.
//!
//! Held, the loop is closed: the writing head puts down again what stood there a round ago, to the bit, and
//! hears nothing else. So it goes round for as long as one likes and neither grows, fades nor gets darker,
//! which no setting of Feedback could do: the filters of the loop would leave one tone of it over.
//!
//! Two other boxes work the same way. One has three heads along the tape, evenly spaced, any of which
//! can be listened to and fed back together. In the other a chain of buckets hands the sound on: it
//! is a tape whose motor weighs nothing, with a steeper filter against its own clock and no head to
//! bump, and its buckets fill up on one side first.

use crate::section::{Coefs, Section};
use crate::{EchoModel, EchoSettings, Heads};
use bass_fx::parts::{guard, out, peak_of, pieces, soft2, unit, warp, Ducker, Geo, Lin, Line, Pair, Tail};
use std::f64::consts::TAU;

/// Frames between new motor speeds, counted by the unit itself.
const GRID: usize = 16;
/// Seconds the motor needs to speed up and to slow down, to about two thirds of the way. Of a
/// Space Echo 1.1 and 1.9 were measured (Downing and Terjesen); that is no fun to play.
const MOTOR: [f64; 2] = [0.16, 0.24];
/// Bends stay within two octaves, however far the knob jumps.
const BEND: f64 = 4.0;
/// Loop gain at a Feedback of 1.
const MOST: f64 = 1.5;
/// Sharpness of the roll-off in the loop, and of the second one that buckets need.
const LOW_Q: f64 = 0.6;
const DARK_Q: f64 = 1.15;
/// Seconds a clock takes to follow the knob.
const CLOCK: f64 = 0.03;
/// Seconds in which the loop closes when it is held, and opens again.
const GRIP: f64 = 0.01;

#[derive(Clone, Copy)]
struct Sound {
    send: f64,
    feedback: f64,
    low: f64,
    high: f64,
    duck: f64,
    width: f64,
    /// Where the tape is full.
    full: f64,
    hiss: f64,
    /// Loudness of each head, share of the second roll-off and of the bump, how much buckets lean.
    heads: [f64; 3],
    dark: f64,
    bump: f64,
    lean: f64,
}

/// How far the tape had moved at each step of the grid.
struct Travel {
    at: Vec<f64>,
    /// Steps written since the start, and the frame of the first one.
    steps: usize,
    /// The step before the moment that each head reads.
    reading: [usize; 3],
    /// Speed before the start (loops per frame): the tape has always been running.
    before: f64,
}

impl Travel {
    fn get(&self, step: usize) -> f64 {
        self.at[step & (self.at.len() - 1)]
    }

    fn start(&mut self, speed: f64) {
        (self.steps, self.reading, self.before) = (1, [0; 3], speed);
        self.at[0] = 0.0;
    }

    fn push(&mut self, position: f64) {
        let mask = self.at.len() - 1;
        self.at[self.steps & mask] = position;
        self.steps += 1;
        self.reading = self.reading.map(|r| r.max(self.steps.saturating_sub(mask)));
    }

    /// Frame (from the start on, may be before it) at which the tape was at `position`, and its
    /// speed then, as `head` finds it, which only ever moves on.
    #[inline(always)]
    fn when(&mut self, head: usize, position: f64) -> (f64, f64) {
        let mut at = self.reading[head];
        let first = self.get(at);
        if position < first {
            return (at as f64 * GRID as f64 - (first - position) / self.before, self.before);
        }
        while at + 2 < self.steps && self.get(at + 1) <= position {
            at += 1;
        }
        self.reading[head] = at;
        let (a, b) = (self.get(at), self.get(at + 1));
        let speed = (b - a) * (1.0 / GRID as f64);
        ((at as f64) * GRID as f64 + (position - a) / speed, speed)
    }
}

/// Stereo tape echo. Gives only the echoes.
pub struct Echo {
    sr: f64,
    target: EchoSettings,
    model: EchoModel,
    heads: Heads,
    now: Option<Sound>,
    made: Option<(EchoSettings, Sound)>,
    line: Line,
    travel: Travel,
    /// Position of the tape, motor speed (loops per frame) without and with its unrest.
    position: f64,
    motor: f64,
    speed: f64,
    /// Speed at which the piece under the reading head was written.
    written: f64,
    /// Frames since the start.
    clock: usize,
    left: usize,
    delay: f64,
    low: [Pair; 2],
    dark: [Pair; 2],
    high: Pair,
    bump: Section,
    bump_c: Coefs,
    /// Frequencies all over the loop's range (as tangents), and the square of the bump's gain there.
    bumps: [[f64; 2]; 24],
    /// Phases of wow and flutter, slow drift, and a tired spot on the tape.
    turns: [f64; 3],
    drift: f64,
    worn: f64,
    fade: f64,
    fade_step: f64,
    noise: u32,
    duck: Ducker,
    tail: Tail,
    held: bool,
    /// How far the loop is closed, 0..=1, what that is per frame, and its length in frames.
    grip: f64,
    grip_step: f64,
    round: usize,
}

impl Echo {
    /// Longest echo, in seconds.
    pub const MAX_SECONDS: f64 = 8.0;

    pub fn new(sample_rate: f64) -> Self {
        let sr = sample_rate.max(8000.0);
        let longest = (1.1 * Self::MAX_SECONDS * sr) as usize;
        let bump_c = Coefs::bell([92.0; 2], 0.9, [2.2; 2], sr);
        Self {
            sr,
            target: EchoSettings::default(),
            model: EchoModel::Tape,
            heads: Heads::All,
            now: None,
            made: None,
            line: Line::new(longest),
            travel: Travel { at: vec![0.0; (longest / GRID + 8).next_power_of_two()], steps: 1, reading: [0; 3], before: 1.0 },
            position: 0.0,
            motor: 1.0,
            speed: 1.0,
            written: 1.0,
            clock: 0,
            left: 0,
            delay: 0.0,
            low: [Pair::ZERO; 2],
            dark: [Pair::ZERO; 2],
            high: Pair::ZERO,
            bump: Section::default(),
            bump_c,
            bumps: std::array::from_fn(|i| {
                let w = warp(50.0 * (0.26 * i as f64).exp2(), sr);
                let [re, im] = bump_c.at(w, 0);
                [w, re * re + im * im]
            }),
            turns: [0.0; 3],
            drift: 0.0,
            worn: 0.0,
            fade: 1.0,
            fade_step: 0.0,
            noise: 0x9E37_79B9,
            duck: Ducker::new(sr),
            tail: Tail::new(),
            held: false,
            grip: 0.0,
            grip_step: 1.0 / (GRIP * sr),
            round: 0,
        }
    }

    pub fn set(&mut self, settings: &EchoSettings) {
        self.target = *settings;
    }

    /// Another box: they fade into each other, and what is on the tape stays. `heads` only counts for
    /// the one that has three. (Not in [`EchoSettings`], so that whoever has no use for it need not know.)
    pub fn set_model(&mut self, model: EchoModel, heads: Heads) {
        if (self.model, self.heads) != (model, heads) {
            (self.model, self.heads) = (model, heads);
            self.made = None;
        }
    }

    /// Held, what is on the tape goes round as it is and nothing new gets on it: for as long as it is held.
    pub fn hold(&mut self, on: bool) {
        self.held = on;
    }

    /// Frames until the tape has gone past the last head that listens.
    fn whole(&self) -> usize {
        let last = if self.model == EchoModel::ThreeHeads {
            self.heads.gains().iter().rposition(|g| *g > 0.0).map_or(1, |i| i + 1)
        } else {
            1
        };
        (last as f64 / self.wanted()).round() as usize
    }

    /// Heads along the tape: the last one is this many times as far away as the first.
    fn reach(&self) -> f64 {
        if self.model == EchoModel::ThreeHeads { 3.0 } else { 1.0 }
    }

    /// Delay in seconds at this moment, bends included: for drawing.
    pub fn delay(&self) -> f32 {
        (self.delay / self.sr) as f32
    }

    /// `input` goes in (as much of it as Send says, or all of it while Throw is on); `wet` is
    /// overwritten with the echoes alone. All are equally long.
    pub fn process(&mut self, input: [&[f32]; 2], wet: [&mut [f32]; 2]) {
        let [l, r] = wet;
        l.copy_from_slice(input[0]);
        r.copy_from_slice(input[1]);
        pieces(l, r, |l, r| self.block(l, r));
    }

    /// Loops per frame that are asked for.
    fn wanted(&self) -> f64 {
        let mut seconds = f64::from(self.target.time);
        if !(seconds > 0.01) {
            seconds = 0.01;
        }
        seconds = seconds.min(1e6);
        while seconds * self.reach() > Self::MAX_SECONDS {
            seconds *= 0.5;
        }
        1.0 / (seconds * self.sr)
    }

    fn random(&mut self) -> f64 {
        self.noise ^= self.noise << 13;
        self.noise ^= self.noise >> 17;
        self.noise ^= self.noise << 5;
        f64::from(self.noise as i32) * (1.0 / 2_147_483_648.0)
    }

    /// What the settings come to. Worked out only when they change.
    fn sound(&mut self) -> Sound {
        if let Some((settings, sound)) = &self.made {
            if *settings == self.target {
                return *sound;
            }
        }
        let sound = self.make();
        self.made = Some((self.target, sound));
        sound
    }

    fn make(&self) -> Sound {
        let s = &self.target;
        let (tone, wear) = (unit(s.tone), unit(s.wear));
        let buckets = self.model == EchoModel::Buckets;
        let low = if buckets { 1150.0 * 2.9f64.powf(tone) } else { 1700.0 * 4.6f64.powf(tone) * (1.0 - 0.35 * wear) };
        let high = 42.0 * 11.0f64.powf(tone.powf(1.3));
        let feedback = unit(s.feedback);
        let gain = if feedback < 0.9 { feedback / 0.9 } else { 1.0 + (MOST - 1.0) * (feedback - 0.9) / 0.1 };
        let (low, high) = (warp(low, self.sr), warp(high, self.sr));
        let heads = if self.model == EchoModel::ThreeHeads { self.heads.gains() } else { [1.0, 0.0, 0.0] };
        Sound {
            send: if s.throw { 1.0 } else { unit(s.send) },
            // Fed back, all heads together are as loud as one.
            feedback: gain / self.loudest(low, high, buckets) / heads.iter().sum::<f64>(),
            low,
            high,
            duck: unit(s.duck),
            width: unit(s.width),
            full: if buckets { 0.7 } else { 0.9 - 0.28 * wear },
            // One value per frame: at a higher rate it is spread wider.
            hiss: 0.012 * wear * (self.sr / 48_000.0).sqrt(),
            heads,
            dark: f64::from(u8::from(buckets)),
            bump: f64::from(u8::from(!buckets)),
            lean: if buckets { 0.22 } else { 0.0 },
        }
    }

    /// The highest gain the filters of the loop have anywhere.
    fn loudest(&self, low: f64, high: f64, buckets: bool) -> f64 {
        let most = self.bumps.iter().fold(0.0f64, |most, [w, bump]| {
            // One pole up from below, two poles (Q 0.6) down to above. Squares.
            let (h, l) = ((w / high).powi(2), (w / low).powi(2));
            let one = |q: f64| (1.0 - l).powi(2) + l * (1.0 / (q * q));
            let (bump, dark) = if buckets { (1.0, one(DARK_Q)) } else { (*bump, 1.0) };
            most.max(bump * h / (1.0 + h) / one(LOW_Q) / dark)
        });
        most.sqrt()
    }

    /// Works out how fast the tape runs over the next `GRID` frames.
    fn steer(&mut self) {
        let wear = unit(self.target.wear);
        let wanted = self.wanted();
        let step = GRID as f64 / self.sr;
        let buckets = self.model == EchoModel::Buckets;
        let lag = if buckets { CLOCK } else { MOTOR[usize::from(wanted < self.motor)] };
        self.motor *= (wanted / self.motor).powf(1.0 - (-step / lag).exp());
        if (self.motor / wanted - 1.0).abs() < 1e-6 {
            self.motor = wanted;
        }
        self.motor = self.motor.clamp(self.written / BEND, self.written * BEND);
        // A crooked reel, a crooked capstan, the motor itself, and tape that slips a little.
        for (turn, hz) in self.turns.iter_mut().zip([0.61, 6.3, 23.7]) {
            *turn = (*turn + hz * step).fract();
        }
        let r = self.random();
        self.drift += (r * (0.12 / step).sqrt() - self.drift) * (TAU * 1.0 * step);
        let [wow, flutter, buzz] = self.turns.map(|t| (TAU * t).sin());
        // Buckets do not waver by themselves: their box has a slow chorus built in.
        let unrest = if buckets {
            0.0065 * wow
        } else {
            0.0035 * wow + 0.0012 * flutter + 0.0005 * buzz + 0.0022 * self.drift.clamp(-3.0, 3.0)
        };
        self.speed = self.motor * (1.0 + wear * unrest);
        // The oxide is thin in places: now and then an echo ducks a little.
        let r = self.random();
        self.worn += (r * (0.3 / step).sqrt() - self.worn) * (TAU * 2.5 * step);
        let thin = if buckets { 0.0 } else { 0.35 * wear * wear * (self.worn.abs() - 0.6).clamp(0.0, 1.0) };
        let to = 1.0 - thin;
        self.fade_step = (to - self.fade) / GRID as f64;
        self.travel.push(self.position + self.speed * GRID as f64);
    }

    fn block(&mut self, l: &mut [f32], r: &mut [f32]) {
        let n = l.len();
        let to = self.sound();
        let from = match self.now.replace(to) {
            Some(from) => from,
            None => {
                self.motor = self.wanted();
                self.written = self.motor;
                self.travel.start(self.motor);
                (self.position, self.clock, self.left) = (0.0, 0, 0);
                // Held from the start: there is nothing on the tape, and nothing gets on it.
                (self.grip, self.round) = (if self.held { 1.0 } else { 0.0 }, self.whole());
                to
            }
        };
        let lin = |f: fn(&Sound) -> f64| Lin::new(f(&from), f(&to), n);
        let (mut send, mut feedback, mut duck) = (lin(|s| s.send), lin(|s| s.feedback), lin(|s| s.duck));
        let (mut width, mut full, mut hiss) = (lin(|s| s.width), lin(|s| s.full), lin(|s| s.hiss));
        let (mut low, mut high) = (Geo::new(from.low, to.low, n), Geo::new(from.high, to.high, n));
        // The one tape with one head, which most of them are, has no use for the rest.
        let plain = |s: &Sound| s.heads == [1.0, 0.0, 0.0] && s.dark == 0.0;
        let plain = plain(&from) && plain(&to);
        let mut heads: [Lin; 3] = std::array::from_fn(|i| Lin::new(from.heads[i], to.heads[i], n));
        let (mut dark, mut hump, mut lean) = (lin(|s| s.dark), lin(|s| s.bump), lin(|s| s.lean));
        let mut peak = peak_of(l, r);
        if self.held && self.grip == 0.0 {
            self.round = self.whole();
        }
        let grip_step = if self.held { self.grip_step } else { -self.grip_step };
        for (l, r) in l.iter_mut().zip(r.iter_mut()) {
            if self.left == 0 {
                self.left = GRID;
                self.steer();
            }
            self.left -= 1;
            // The newest frame on tape was written at `clock - 1`.
            let (moment, speed) = self.travel.when(0, self.position - 1.0);
            self.written = speed;
            self.delay = self.clock as f64 - moment;
            let mut echo = self.line.read(self.delay);
            if !plain {
                echo = echo * heads[0].next();
                for head in [1, 2] {
                    let loud = heads[head].next();
                    if loud > 0.0 {
                        let (moment, _) = self.travel.when(head, self.position - (head + 1) as f64);
                        echo += self.line.read(self.clock as f64 - moment) * loud;
                    }
                }
            }
            self.position += self.speed;
            self.clock += 1;

            // The reading head and its amplifier.
            self.fade += self.fade_step;
            let g = low.next();
            const K: f64 = 1.0 / LOW_Q;
            let band = (self.low[0] + (echo * self.fade - self.low[1]) * g) * (1.0 / (1.0 + g * (g + K)));
            let under = self.low[1] + band * g;
            self.low[0] = band * 2.0 - self.low[0];
            self.low[1] = under * 2.0 - self.low[1];
            let mut echo = self.bump.tick(&self.bump_c, under);
            if !plain {
                echo = under + (echo - under) * hump.next();
                const K: f64 = 1.0 / DARK_Q;
                let band = (self.dark[0] + (echo - self.dark[1]) * g) * (1.0 / (1.0 + g * (g + K)));
                let under = self.dark[1] + band * g;
                self.dark[0] = band * 2.0 - self.dark[0];
                self.dark[1] = under * 2.0 - self.dark[1];
                echo = echo + (under - echo) * dark.next();
            }
            let g = high.next();
            let v = (echo - self.high) * (g / (1.0 + g));
            let floor = self.high + v;
            self.high = floor + v;
            let echo = echo - floor;

            // From side to side: everything goes in on the left, and each round changes sides.
            let x = Pair::new(guard(*l), guard(*r));
            let w = width.next();
            let mono = 0.5 * (x.0[0] + x.0[1]);
            let into = Pair([x.0[0] + (mono * 1.2 - x.0[0]) * w, x.0[1] * (1.0 - w)]) * send.next();
            let round = (echo + (echo.swapped() - echo) * w) * feedback.next();
            let full = full.next();
            let mut write = into + round;
            if !plain {
                // Nothing to lean to in silence, and never further than it is loud.
                let x = write.limit(2.0);
                write += x * x * lean.next();
            }
            let mut write = soft2(write, full, 1.0 / full);
            // Tape noise lives in the signal: none without it.
            let rough = hiss.next();
            if rough > 0.0 {
                write = write * (1.0 + rough * self.random());
            }
            self.grip = (self.grip + grip_step).clamp(0.0, 1.0);
            if self.grip > 0.0 {
                let kept = self.line.tap(self.round);
                write = if self.grip < 1.0 { write + (kept - write) * self.grip } else { kept };
            }
            peak = peak.max(write.0[0].abs()).max(write.0[1].abs());
            self.line.push(write);

            let y = echo * self.duck.tick(x, duck.next());
            (*l, *r) = (out(y.0[0]), out(y.0[1]));
        }
        self.low.iter_mut().chain(&mut self.dark).for_each(Pair::flush);
        self.high.flush();
        self.bump.flush();
        self.duck.flush();
        self.tail.feed(peak, n);
    }

    pub fn reset(&mut self) {
        self.now = None;
        self.line.clear();
        (self.low, self.dark) = ([Pair::ZERO; 2], [Pair::ZERO; 2]);
        self.high = Pair::ZERO;
        self.bump = Section::default();
        (self.turns, self.drift, self.worn, self.fade, self.fade_step) = ([0.0; 3], 0.0, 0.0, 1.0, 0.0);
        self.noise = 0x9E37_79B9;
        self.duck.reset();
        (self.tail, self.grip) = (Tail::new(), 0.0);
    }

    pub fn idle(&self) -> bool {
        // Nothing written for longer than the way between the heads.
        self.tail.over((self.reach() * self.delay.max(1.0 / self.motor) + 0.1 * self.sr) as usize)
    }
}
