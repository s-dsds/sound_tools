//! One note from its start to its end.
//!
//! What moves slowly is worked out every [`TICK`] frames, for the end of these frames, and goes there in a
//! straight line. The very end is worked out for each frame.

use crate::clock::Clock;
use crate::config::{Config, Place};
use crate::engine::Note;
use crate::filter::{edge, Cut, FLAT};
use crate::impact::Metal;
use crate::noise::{Random, Smear, Smoother, Turning};
use crate::osc::Bank;
use crate::shape::{self, Direction};

pub(crate) const TICK: usize = 32;
/// Seconds in which a sound begins: what leads somewhere, and what strikes.
const RISE: (f64, f64) = (0.004, 0.0003);
/// The last seconds before an end that is cut.
const CLOSE: f64 = 0.004;
/// Time of the crack.
const CRACK: f64 = 0.004;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum State {
    #[default]
    Idle,
    On,
    /// On its way out.
    Fading,
}

/// What all voices share, at the first of the frames to render.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Common {
    pub rate: f64,
    pub clock: Clock,
    /// Semitones of the pitch wheel.
    pub wheel: f64,
}

/// What a note takes from the parameters when it begins and keeps.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Way {
    pub direction: Direction,
    /// In beats of the engine's clock.
    pub start: f64,
    pub end: f64,
    /// Beats, as written.
    pub length: f64,
    pub seed: u64,
}

/// What goes in a straight line, or in even steps for the ear, from one tick to the next.
#[derive(Clone, Copy, Debug, Default)]
struct Moving {
    // Sums.
    noise: f64,
    tone: f64,
    whole: f64,
    width: f64,
    body: f64,
    sub: f64,
    sub_turn: f64,
    crack: f64,
    // Factors.
    low: f64,
    high: f64,
    tone_high: f64,
    turn: f64,
    /// Without the rise and the alarm.
    key: f64,
    body_high: f64,
}

impl Moving {
    fn step(&self, to: &Self, frames: f64) -> Self {
        let add = |a: f64, b: f64| (b - a) / frames;
        let times = |a: f64, b: f64| (b / a).powf(1.0 / frames);
        Self {
            noise: add(self.noise, to.noise),
            tone: add(self.tone, to.tone),
            whole: add(self.whole, to.whole),
            width: add(self.width, to.width),
            body: add(self.body, to.body),
            sub: add(self.sub, to.sub),
            sub_turn: add(self.sub_turn, to.sub_turn),
            crack: add(self.crack, to.crack),
            low: times(self.low, to.low),
            high: times(self.high, to.high),
            tone_high: times(self.tone_high, to.tone_high),
            turn: times(self.turn, to.turn),
            key: times(self.key, to.key),
            body_high: times(self.body_high, to.body_high),
        }
    }

    #[inline]
    fn go(&mut self, by: &Self) {
        self.noise += by.noise;
        self.tone += by.tone;
        self.whole += by.whole;
        self.width += by.width;
        self.body += by.body;
        self.sub += by.sub;
        self.sub_turn += by.sub_turn;
        self.crack += by.crack;
        self.low *= by.low;
        self.high *= by.high;
        self.tone_high *= by.tone_high;
        self.turn *= by.turn;
        self.key *= by.key;
        self.body_high *= by.body_high;
    }
}

/// Everything with a memory, but for the lines of the smears.
#[derive(Clone, Copy, Debug, Default)]
struct Filters {
    smooth: [Smoother; 2],
    body_smooth: [Smoother; 2],
    low: [Cut; 2],
    high: [Cut; 2],
    tone: [Cut; 2],
    whole: [Cut; 2],
    /// One middle under the crossover. It lies before the end, or it would ring over it.
    side: Cut,
    body_low: [Cut; 2],
    body_high: [Cut; 2],
    crack: Cut,
}

pub(crate) struct Voice {
    pub state: State,
    pub note: Note,
    pub order: u64,
    pub way: Way,
    velocity: f64,
    level: f64,
    pan: f64,
    tuning: f64,
    /// Frames since it began.
    age: u64,
    /// Frames to the next look.
    tick: usize,
    /// 1 down to 0 while it fades, and how fast.
    open: f64,
    shut: f64,
    now: Moving,
    by: Moving,
    noise: [Random; 2],
    burst: [Random; 2],
    snap: Random,
    bank: Bank,
    filters: Filters,
    smears: [Smear; 2],
    sub: Turning,
    metal: Metal,
}

impl Voice {
    pub fn new(rate: f64) -> Self {
        let random = Random::new(1, 0);
        Self {
            state: State::Idle,
            note: Note::default(),
            order: 0,
            way: Way::default(),
            velocity: 1.0,
            level: 1.0,
            pan: 0.0,
            tuning: 0.0,
            age: 0,
            tick: 0,
            open: 1.0,
            shut: 0.0,
            now: Moving::default(),
            by: Moving::default(),
            noise: [random; 2],
            burst: [random; 2],
            snap: random,
            bank: Bank::new(),
            filters: Filters::default(),
            smears: [Smear::new(rate, 1.0), Smear::new(rate, 1.083)],
            sub: Turning::default(),
            metal: Metal::default(),
        }
    }

    pub fn start(&mut self, note: Note, velocity: f64, order: u64, way: Way) {
        (self.state, self.note, self.order, self.way) = (State::On, note, order, way);
        (self.velocity, self.level, self.pan, self.tuning) = (velocity, 1.0, 0.0, 0.0);
        (self.age, self.tick, self.open, self.shut) = (0, 0, 1.0, 0.0);
        // Two keys at once are two noises.
        let seed = way.seed * 128 + u64::from(note.key);
        self.noise = [Random::new(seed, 0), Random::new(seed, 1)];
        self.burst = [Random::new(seed, 2), Random::new(seed, 3)];
        self.snap = Random::new(seed, 4);
        let mut dice = Random::new(seed, 5);
        self.bank.start(std::array::from_fn(|_| dice.part()));
        self.metal.start(|| dice.part());
        self.filters = Filters::default();
        self.sub = Turning::default();
        self.smears.iter_mut().for_each(Smear::clear);
    }

    /// Nothing of it has been heard yet.
    pub fn is_new(&self) -> bool {
        self.age == 0
    }

    /// Cut at an end that lies before `beat`.
    pub fn is_over(&self, beat: f64, config: &Config) -> bool {
        self.way.direction.is_timed() && config.cut && self.way.end < beat
    }

    pub fn fade(&mut self, seconds: f64, rate: f64) {
        if self.state != State::Idle {
            self.state = State::Fading;
            self.shut = self.shut.max(1.0 / (seconds * rate).max(1.0));
        }
    }

    pub fn set_level(&mut self, level: f64) {
        self.level = level;
    }

    pub fn set_pan(&mut self, pan: f64) {
        self.pan = pan;
    }

    pub fn set_tuning(&mut self, semitones: f64) {
        self.tuning = semitones;
    }

    /// How far it is on its way, 0..=1.
    pub fn progress(&self, beat: f64, config: &Config, rate: f64) -> f64 {
        let u = if self.way.direction.is_timed() {
            (beat - self.way.start) / (self.way.end - self.way.start)
        } else {
            self.age as f64 / rate / config.lasts().max(1e-3)
        };
        u.clamp(0.0, 1.0)
    }

    /// Everything as it is to be `ahead` frames from now.
    fn aim(&mut self, c: &Common, config: &Config, ahead: u64) -> Moving {
        let way = &self.way;
        let (beat, spb) = (c.clock.at(ahead), c.clock.spb());
        let age = (self.age + ahead) as f64 / c.rate;
        let left = way.end - beat;
        let u = match way.direction {
            Direction::Hit => age / config.tail,
            _ => (beat - way.start) / (way.end - way.start),
        };
        let place: Place = config.place(way.direction, u.clamp(0.0, 1.0));
        // Counted from the end if that is what matters, so that a pulse begins there.
        let along = if way.direction.leads_up() { -left } else { beat - way.start };
        let mut whole = self.velocity_gain(config) * self.level;
        if config.pulse_depth > 0.0 {
            let to_go = if way.direction.is_timed() { left } else { way.length };
            let beats = shape::pulse_beats(config.pulse_rate, config.rush, way.length, to_go);
            let part = (along / beats + 1e-9).rem_euclid(1.0);
            whole *= 1.0 - config.pulse_depth * (1.0 - shape::pulse(part, beats * spb));
        }
        let key = f64::from(self.note.key) + config.tune + self.tuning + c.wheel;
        let hz = |key: f64| 440.0 * 2f64.powf((key - 69.0) / 12.0);
        let mut pitch = key + place.rise;
        if config.alarm != 0.0 {
            pitch += config.alarm * shape::alarm((along / config.alarm_beats + 1e-9).rem_euclid(1.0), config.alarm_glide);
        }
        let mut to = Moving {
            noise: config.noise * place.level * (config.damping / FLAT).sqrt(),
            tone: config.tone * place.level,
            whole,
            width: place.width,
            low: edge(place.noise_low, c.rate),
            high: edge(place.noise_high, c.rate),
            tone_high: edge(place.tone_high, c.rate),
            turn: hz(pitch).min(0.24 * c.rate) / c.rate,
            key: hz(key) / c.rate,
            body_high: edge(config.body_hz.0, c.rate),
            ..Moving::default()
        };
        if way.direction.strikes() {
            // Seconds since the stroke, or until it.
            let backwards = way.direction == Direction::Backwards;
            let (t, tail) = if backwards { (left.max(0.0) * spb, way.length * spb) } else { (age, config.tail) };
            to.body = config.body * shape::dying(t / tail);
            to.body_high = edge(shape::body_hz(config.body_hz.0, config.body_hz.1, t / tail), c.rate);
            to.sub = config.sub * shape::sub_level(config.fall, t);
            to.sub_turn = shape::sub_hz(config.sub_from, config.sub_rest(hz(key)), config.fall, t) / c.rate;
            to.crack = if backwards || t > 12.0 * CRACK { 0.0 } else { config.crack * (-t / CRACK).exp() };
            let ring = if backwards { config.ring_time.min(tail) } else { config.ring_time };
            self.metal.aim(config.ring, ring, t, hz(key), c.rate, ahead.max(1) as f64);
        }
        to
    }

    fn velocity_gain(&self, config: &Config) -> f64 {
        1.0 - config.vel_level * (1.0 - self.velocity)
    }

    /// Adds its next frames.
    pub fn render(&mut self, c: &Common, config: &Config, left: &mut [f64], right: &mut [f64]) {
        let mut done = 0;
        while done < left.len() && self.state != State::Idle {
            let mut common = *c;
            common.clock.pass(done);
            if self.tick == 0 {
                if self.age == 0 {
                    self.now = self.aim(&common, config, 0);
                    self.metal.place();
                }
                let to = self.aim(&common, config, TICK as u64);
                self.by = self.now.step(&to, TICK as f64);
                self.tick = TICK;
            }
            let n = self.tick.min(left.len() - done);
            self.part(&common, config, &mut left[done..done + n], &mut right[done..done + n]);
            self.tick -= n;
            done += n;
        }
    }

    fn part(&mut self, c: &Common, config: &Config, left: &mut [f64], right: &mut [f64]) {
        let (direction, spb) = (self.way.direction, c.clock.spb());
        // A hit that leads up to something leaves the low end to it.
        let body_low = if direction == Direction::Backwards { config.low_cut } else { config.body_low };
        let (has_noise, has_tone) = (config.noise > 0.0, config.tone > 0.0);
        let (has_body, has_ring) = (direction.strikes() && config.body > 0.0, direction.strikes() && config.ring > 0.0);
        let rise = c.rate * if direction == Direction::Hit { RISE.1 } else { RISE.0 };
        let wide = |x: f64| 1.0 / (1.0 + x * x).sqrt();
        let f = &mut self.filters;
        for (i, (l, r)) in left.iter_mut().zip(right.iter_mut()).enumerate() {
            self.now.go(&self.by);
            let now = &self.now;
            // Middle and side, of what is cut under the low cut and of what is not.
            let (mut mid, mut side) = (0.0, 0.0);
            if has_noise {
                let [a, b] = std::array::from_fn(|n| {
                    let x = f.smooth[n].tick(self.noise[n].next(), &config.slope);
                    f.high[n].below(f.low[n].above(x, now.low), now.high, config.damping)
                });
                let gain = now.noise * wide(now.width);
                (mid, side) = (gain * a, gain * now.width * b);
            }
            if has_tone {
                for (n, (ratio, place)) in config.spread.iter().enumerate().take(config.voices) {
                    let place = place * now.width;
                    self.bank.add(n, config.wave, now.turn * ratio, [1.0 + place, 1.0 - place]);
                }
                let [a, b] = self.bank.next();
                let a = f.tone[0].below(a, now.tone_high, FLAT);
                let b = f.tone[1].below(b, now.tone_high, FLAT);
                mid += 0.5 * now.tone * (a + b);
                side += 0.5 * now.tone * (a - b);
            }
            mid = f.whole[0].above(mid, config.low_cut);
            side = f.whole[1].above(side, config.low_cut);
            if has_body {
                let gain = now.body * wide(now.width);
                let [a, b] = std::array::from_fn(|n| {
                    let x = f.body_smooth[n].tick(self.burst[n].next(), &config.slope);
                    let x = f.body_high[n].below(f.body_low[n].above(x, body_low), now.body_high, FLAT);
                    gain * if n == 0 { x } else { now.width * x }
                });
                let (keep, far) = (1.0 - 0.6 * config.smear, config.smear);
                mid += keep * a + far * self.smears[0].tick(a);
                side += keep * b + far * self.smears[1].tick(b);
            }
            if has_ring {
                let (a, b) = self.metal.tick(now.key);
                mid += a;
                side += 0.6 * now.width * b;
            }
            if now.crack != 0.0 {
                mid += now.crack * f.crack.above(self.snap.next(), config.crack_low);
            }
            if now.sub != 0.0 {
                mid += now.sub * self.sub.tick(now.sub_turn);
            }
            side = f.side.above(side, config.mono);
            let mut gain = now.whole;
            let age = self.age + i as u64;
            if (age as f64) < rise {
                gain *= shape::smooth(age as f64 / rise);
            }
            if direction.is_timed() {
                let rest = (self.way.end - c.clock.at(i as u64)) * spb;
                if config.cut && rest < CLOSE {
                    if rest <= 0.0 {
                        self.state = State::Idle;
                        return;
                    }
                    gain *= shape::smooth(rest / CLOSE);
                } else if rest <= 0.0 && self.state == State::On {
                    self.state = State::Fading;
                    self.shut = 1.0 / (config.release * c.rate).max(1.0);
                }
            }
            if self.state == State::Fading {
                self.open -= self.shut;
                if self.open <= 0.0 {
                    self.state = State::Idle;
                    return;
                }
                gain *= shape::smooth(self.open);
            }
            *l += gain * (1.0 - self.pan).min(1.0) * (mid + side);
            *r += gain * (1.0 + self.pan).min(1.0) * (mid - side);
        }
        self.age += left.len() as u64;
        if direction == Direction::Hit && self.age as f64 > config.lasts() * c.rate {
            // Nothing is left but what filters make of silence.
            self.state = State::Idle;
        }
    }
}
