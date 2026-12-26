//! What hands do to a string. Each gesture is an edit of the waves on it, made at once and
//! without a trace of its own, and then, where there is one, a contact that ends in its own time.

use crate::bow::Bow;
use crate::ease::{Landing, LAID};
use crate::hand::{Grip, Noise, Pluck, Strike, Tip};
use crate::pair::Pair;
use crate::spec::StringSettings;
use crate::string::{StringVoice, TOUCHES};
use crate::touch::Touch;
use crate::trip::PAST;

/// The stop on its way to another place.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Slide {
    from: f64,
    pub to: f64,
    /// The fret it has got to.
    fret: f64,
    /// 0..=1 and its step per second.
    done: f64,
    speed: f64,
    /// Loudness of the squeak, and the two coefficients that give it its pitch.
    loud: f64,
    tune: f64,
}

impl Slide {
    /// Skin over winding: a band of noise whose pitch is how many windings pass in a second.
    #[inline(always)]
    pub fn squeal(&self, noise: &mut Noise, s: &mut [f64; 3]) -> f64 {
        if self.loud == 0.0 {
            return 0.0;
        }
        let x = noise.next() * self.loud - s[1] - 0.35 * s[0];
        s[0] += self.tune * x;
        s[1] += self.tune * s[0];
        s[0]
    }
}

/// Metres that flat fingers may lie beside the place they are meant for.
const BESIDE: f64 = 0.006;
/// Seconds until a finger is off the string, more or less.
const LEAVES: f64 = 0.0015;
/// Metres the end of the string goes up when a finger lets go of it.
const LIFT: f64 = 0.0004;
/// Force of the noise of a tip that scrapes with all it has, against the pull of the pluck.
const RUB: f64 = 2.5;

impl StringVoice {
    pub(crate) fn wake(&mut self) {
        if !self.awake {
            if !self.feels_hand() {
                // The hand it slept under came off, or another came down, while nothing sounded.
                self.lie_still();
            }
            self.awake = true;
            self.count = 0;
        }
        self.age = 0;
        self.tie = 1.0;
    }

    /// The bridge moves: a string that is free to ring along does.
    pub(crate) fn stir(&mut self, tie: f64) {
        let free = self.damp.is_none() && self.touches.iter().all(|t| t.want.weight == 0.0);
        self.stirred = free && tie > 0.0;
        if self.stirred && !self.awake {
            self.wake();
            self.tie = tie;
        }
    }

    /// Open string tuned to `hz` (within an octave of what the string is made for): tuners, drift,
    /// a string let down. What rings goes on ringing.
    pub fn tune(&mut self, hz: f64) {
        let hz = crate::clean(hz, 0.4 * self.spec.open_hz, 2.0 * self.spec.open_hz, self.spec.open_hz);
        if hz == self.open_hz {
            return;
        }
        // Places are counted in cells, so a real retuning moves everything; small drift does not.
        if !self.awake || (hz / self.cells_hz() - 1.0).abs() > 0.03 {
            self.open_hz = hz;
            if self.awake {
                self.settle();
                self.drop_touches();
                self.retune_ringing();
            } else {
                self.retune();
            }
        } else {
            self.open_hz = hz;
        }
    }

    /// The pitch its cells were laid out for.
    fn cells_hz(&self) -> f64 {
        self.rate / (2.0 * self.spec.length * self.cells)
    }

    fn drop_touches(&mut self) {
        let before = self.waves.out(1);
        self.hair.lift(&mut self.waves);
        for t in &mut self.touches {
            t.lift(&mut self.waves);
        }
        self.follow_shift(before);
    }

    /// The cells change size under a sounding string.
    fn retune_ringing(&mut self) {
        let (reach, far) = (self.reach, self.far);
        self.retune();
        // `retune` laid it out afresh; glide there from where it was instead.
        self.reach = reach;
        self.far = far;
        self.refit(reach, far, far / 2);
        self.layout(false);
        self.placed();
    }

    pub fn set(&mut self, s: &StringSettings) {
        let c = |v: f64| crate::clean(v, 0.0, 1.0, 0.5);
        let s = StringSettings {
            bright: c(s.bright),
            sustain: c(s.sustain),
            growl: c(s.growl),
            noise: c(s.noise),
            fretless: s.fretless,
        };
        if s != self.settings {
            self.settings = s;
            self.stale = true;
            if !self.awake {
                self.layout(true);
            } else {
                self.placed();
            }
        }
    }

    /// Semitones the pitch is bent by, from now on: vibrato, a pushed string, a whammy. Glides
    /// there within a few milliseconds; call it as often as you like.
    pub fn bend(&mut self, semitones: f64) {
        self.bend_to = crate::clean(semitones, -24.0, 24.0, 0.0);
        if !self.awake && self.bend != self.bend_to {
            self.bend = self.bend_to;
            self.layout(true);
        }
    }

    /// Lays the finger down at `semitones` above the open string (0: takes it off), or lets go,
    /// without a sound of its own: what the left hand does before the right one plays. Anything
    /// still ringing jumps there.
    pub fn stop(&mut self, semitones: f64) {
        self.slide = None;
        let to = self.clean_stop(semitones);
        if !self.awake {
            self.stop = to;
            self.bend = self.bend_to;
            self.layout(true);
        } else if to != self.stop {
            if self.damp.is_none() {
                // A hand that was still on its way off the string is off it now.
                self.refresh();
            }
            if to > self.stop {
                self.land(to, 0.0, LAID, true);
            } else {
                self.extend(to);
            }
        }
    }

    /// Where the stop is now, in semitones above the open string.
    pub fn stopped_at(&self) -> f64 {
        self.stop
    }

    fn clean_stop(&self, semitones: f64) -> f64 {
        crate::clean(semitones, -14.0, 40.0, 0.0)
    }

    /// The finger comes down hard enough to sound the note by itself: a hammer-on. Down to a lower
    /// note it is a [`StringVoice::pull`].
    pub fn hammer(&mut self, semitones: f64, strength: f64) {
        let to = self.clean_stop(semitones);
        let strength = crate::clean(strength, 0.0, 1.0, 0.5);
        if to < self.stop {
            return self.pull(to, strength);
        }
        self.slide = None;
        let rings = self.awake;
        self.wake();
        self.refresh();
        // The string is pressed from its height down to the board: that is the pluck of it.
        let height = self.height_at(to) * (0.15 + 0.55 * strength);
        if to > self.stop {
            self.land(to, height, self.spec.landing * (1.0 - 0.68 * strength), rings);
        }
        self.knock += (4.0 + 26.0 * strength) * self.settings.noise * if self.bare() { 1.0 } else { 0.35 };
    }

    /// The finger leaves for a lower note, plucking the string on its way: a pull-off.
    pub fn pull(&mut self, semitones: f64, strength: f64) {
        let to = self.clean_stop(semitones);
        let strength = crate::clean(strength, 0.0, 1.0, 0.5);
        if to >= self.stop {
            return;
        }
        self.slide = None;
        let rings = self.awake;
        self.wake();
        self.refresh();
        let at = self.half_now();
        let from = self.stop;
        self.extend(to);
        let height = self.height_at(from);
        // Down on the board where it was stopped, and dragged aside a little.
        let away = Pair([-height * 0.9, height * (0.5 + 2.2 * strength)]);
        // With room to spare: the pull makes the string tighter, and so the cells that may be used
        // fewer. A finger on the last of them would be thrown off with all its pull at once.
        let free = self.free.saturating_sub((0.03 * self.half()) as usize).max(2);
        let grip = Grip::new(at.round() as usize, 0.008 * self.cells, free);
        if rings {
            self.sense.moves();
        }
        let hold = self.pull_aside(&grip, away, false);
        // Leaving is slipping off, which soft flesh slows down less than landing.
        let release = (0.0022 * self.spec.landing).sqrt() * (1.0 - 0.68 * strength);
        let tip = Tip { release, roll: 0.0, ..Tip::FINGERTIP };
        self.finger.take(grip.mean(|k| self.shape_now(k)), &grip, hold, &tip, self.rate, 0.0);
    }

    /// Slides to `semitones` in `seconds`; over frets one after the other, on a bare board without
    /// steps. `loud` 0..=1: how much the finger is heard on the string.
    pub fn slide(&mut self, semitones: f64, seconds: f64, loud: f64) {
        let to = self.clean_stop(semitones);
        if to == self.stop {
            self.slide = None;
            return;
        }
        if !self.awake {
            self.stop = to;
            self.layout(true);
            return;
        }
        let seconds = crate::clean(seconds, 0.004, 8.0, 0.1);
        let far = (self.spec.length * (2f64.powf(-self.stop / 12.0) - 2f64.powf(-to / 12.0))).abs();
        let speed = far / seconds;
        // Windings are about 0.6 mm apart.
        let tune = (std::f64::consts::TAU * (speed / 0.0006).clamp(300.0, 7000.0) / self.rate).min(0.5);
        let rough = self.spec.winding * self.settings.noise * 1.1e-5;
        let loud = crate::clean(loud, 0.0, 1.0, 0.5) * rough * speed.min(3.0) / tune.sqrt();
        self.slide = Some(Slide { from: self.stop, to, fret: self.stop, done: 0.0, speed: 1.0 / seconds, loud, tune });
    }

    /// Whether the stop is still on its way.
    pub fn sliding(&self) -> bool {
        self.slide.is_some()
    }

    /// Every few samples: takes the stop along.
    pub(crate) fn move_stop(&mut self, seconds: f64) {
        let Some(mut s) = self.slide else { return };
        s.done = (s.done + s.speed * seconds).min(1.0);
        // A hand starts and stops moving.
        let x = s.done * s.done * (3.0 - 2.0 * s.done);
        let at = s.from + (s.to - s.from) * x;
        let over = s.done >= 1.0;
        self.slide = if over { None } else { Some(s) };
        if self.bare() {
            self.stop = if over { s.to } else { at };
            if over {
                self.placed();
            }
            return;
        }
        // Between two frets it is the one nearer the bridge that stops the string.
        let (low, high) = (s.from.min(s.to), s.from.max(s.to));
        let near = if over { s.to } else { at.ceil().clamp(low, high) };
        let smooth = self.spec.smooth;
        let landed = near > s.fret && smooth < 1.0;
        if let Some(slide) = &mut self.slide {
            slide.fret = near;
        }
        // Coming from the one before, the flesh hands the string over little by little.
        let rolls = !over && smooth > 0.0;
        let to = if rolls { (near - 1.0 + ((at - near + 1.0) / smooth).min(1.0)).clamp(low, high) } else { near };
        if landed {
            let height = self.height_at(near) * 0.35 * (1.0 - smooth).powi(2);
            self.land(to, height, 0.0009, true);
        } else if smooth > 0.0 {
            self.stop = to;
            if over {
                self.placed();
            }
        } else if to < self.stop {
            self.extend(to);
        }
    }

    /// Plucks it.
    pub fn pluck(&mut self, pluck: &Pluck) {
        let mut p = pluck.clean();
        let mut chance = || p.tip.vary * self.noise.next();
        (p.place, p.angle) = ((p.place + 0.005 * chance()).max(0.0), p.angle + 0.12 * chance());
        p.strength = (p.strength * (1.0 + 0.08 * chance())).min(1.0);
        p.tip.release *= 1.0 + 0.4 * chance();
        let rings = self.awake;
        self.wake();
        self.settle();
        self.lift_done();
        // Nor do resting fingers lie still while the other hand works.
        for t in self.touches.iter_mut().filter(|t| t.on && t.want.flat) {
            t.beside = BESIDE * p.tip.vary * 2.0 * self.noise.next();
        }
        // The finger lands on what still rings, and stops most of it.
        if rings {
            self.calm(p.ring_on);
            self.sense.moves();
        }
        self.refresh();
        let half = self.half();
        let last = ((0.6 * half) as usize).clamp(2, self.free.saturating_sub(1).max(2));
        let centre = ((p.place * self.cells).round() as usize).clamp(2, last);
        let grip = Grip::new(centre, p.tip.width * self.cells, self.free);
        // The same pull bends the string further in its middle than near its ends.
        let (x, l) = (grip.centre(), half);
        let tension = 2.0 * self.resistance * self.rate;
        let far = self.spec.pull * p.strength * x * (l - x) / (0.5 * tension * l);
        // Harder also means faster.
        let tip = Tip { release: p.tip.release * (1.25 - 0.55 * p.strength), ..p.tip };
        let hold = self.pull_aside(&grip, Pair::towards(p.angle) * far, true);
        // Flesh is a spring of a few newtons a millimetre, a pick a stiffer one.
        let spring = 2500.0 * (0.002 / tip.release).clamp(0.3, 6.0) * self.per_newton;
        self.finger.take(grip.mean(|k| self.shape_now(k)), &grip, hold, &tip, self.rate, spring);
        if rings {
            self.finger.go_along(self.rate);
        }
        // The narrower the edge and the quicker it goes over the string, the finer the noise. A smooth
        // string says less.
        let hz = 900.0 * (0.0055 / tip.release).powf(0.36);
        let rough = 0.25 + 0.75 * self.spec.winding;
        // A string that flesh holds does not slip away from the edge: most of the stroke goes over the winding.
        let dead = self.damp.is_some() || self.touches.iter().any(|t| t.want.flat && t.want.weight > 0.3);
        let (more, longer) = if dead { (3.0, 2.5) } else { (1.0, 1.0) };
        // Broad soft flesh rubs harder than an edge, only lower.
        let more = more * (3600.0 / hz).powf(1.5);
        let force = more * RUB * tip.scrape * rough * 2.0 * self.settings.noise * hold.squared().sum().sqrt();
        self.finger.rub(force, tip.rub * longer, hz, self.rate);
        self.knock += tip.click * 14.0 * p.strength.sqrt() * self.settings.noise;
    }

    /// Throws a thumb or a hand at it, down on the board.
    pub fn strike(&mut self, strike: &Strike) {
        let place = crate::clean(strike.place, 0.0, 2.0, 0.2);
        let strength = crate::clean(strike.strength, 0.0, 1.0, 0.5);
        let hard = crate::clean(strike.hard, 0.0, 1.0, 0.5);
        self.wake();
        self.settle();
        let cell = ((place * self.cells).round() as usize).clamp(2, self.free.saturating_sub(1).max(2));
        let weight = 0.035 - 0.022 * hard;
        let stiffness = 3e3 * 30f64.powf(hard);
        let (at, speed) = (self.shape_now(cell).0[0], 0.3 + 2.0 * strength);
        self.thumb.throw(at, cell, speed, weight, stiffness, self.per_newton, 1.0 / self.rate);
        self.board_on = true;
        // It comes with the thumb now.
        self.board.look_out(speed * 1.5 / self.rate);
        self.board.look_everywhere();
    }

    /// Bows it from now on, or lifts the bow. Changes glide.
    pub fn bow(&mut self, bow: Option<Bow>) {
        self.hair.want = bow.map(|b| b.clean());
        if bow.is_some() {
            self.wake();
        }
    }

    /// Something soft on the string, one of [`TOUCHES`]; `Touch::NONE` takes it off again. It comes
    /// and goes within a few milliseconds. Costs nothing while the string is at rest.
    pub fn touch(&mut self, slot: usize, touch: Touch) {
        if let Some(t) = self.touches.get_mut(slot.min(TOUCHES - 1)) {
            let touch = touch.clean();
            if touch.weight > 0.0 && (t.want.weight == 0.0 || t.want.place != touch.place) {
                t.beside = BESIDE * self.noise.next();
            }
            t.want = touch;
        }
    }

    /// Lets it die within about `seconds`: fingers that go soft on the string and stay there. They take the
    /// highs first, in about half that time, and the lows last, in up to twice that; and they reach
    /// every piece of a string that other hands have cut in two. `None` lets it ring again. For the
    /// end of notes; what it is not is a mute, which has a sound of its own.
    pub fn damp(&mut self, seconds: Option<f64>) {
        let d = seconds.map(|s| crate::clean(s, 0.004, 60.0, 0.1));
        if d.is_some() && self.damp.is_none() && self.awake && self.slide.is_none() && self.landing.is_none() {
            // The finger that goes soft gives the string a little push as it comes off the board.
            let push = LIFT * self.settings.noise * (1.0 + 0.4 * self.noise.next());
            let off = Pair([push, 0.4 * push]) * (self.swing() / 0.0005).min(1.0);
            self.landing = Some(Landing { off, done: -1.0, ..Landing::from(Pair::ZERO, Pair::ZERO, 0.004 * self.rate) });
        }
        self.damp = d;
    }

    /// Silence at once, all hands and bows off, and from here on as if it were new. It stays set,
    /// tuned, stopped and bent as it is.
    pub fn reset(&mut self) {
        self.damp = None;
        self.hair.want = None;
        self.touches.iter_mut().for_each(|t| t.want = Touch::NONE);
        self.renew();
    }

    /// Nothing sounds; it costs nothing until something is done to it.
    pub fn is_idle(&self) -> bool {
        !self.awake
    }

    /// How far it swings at its widest, in metres, more or less: for drawing.
    pub fn swing(&self) -> f64 {
        (self.energy.sum()).sqrt() * self.half() * 0.9
    }

    /// Metres from the bridge to the first node of partial `n` of the note that is stopped.
    pub fn node(&self, n: usize) -> f64 {
        self.length() / n.clamp(2, 12) as f64
    }

    /// Fingers that are already on their way off the string are gone.
    fn lift_done(&mut self) {
        let before = self.waves.out(1);
        for t in self.touches.iter_mut().filter(|t| t.on && t.want.weight == 0.0) {
            t.lift(&mut self.waves);
        }
        self.follow_shift(before);
    }

    /// Adds the shape the string has when it is held aside by `far` at the grip and everything has
    /// come to rest, as if it had been pulled there slowly. Returns the pull per sample that holds
    /// it there.
    fn pull_aside(&mut self, grip: &Grip, far: Pair, clear_of_board: bool) -> Pair {
        let still = self.coefs.still_delay();
        let x = grip.centre();
        let ends = (self.reach + Pair::both(self.far as f64) + still) * 0.5;
        let mut far = far;
        let faces = self.board.faces;
        let press = far.dot(faces);
        if clear_of_board && press < 0.0 {
            // Pressed against the board it goes no further.
            let l = ends.0[0];
            let mut most = press;
            for (k, clear) in self.board.places() {
                let k = k as f64;
                let share = if k < x { k / x } else { (l - k) / (l - x) };
                most = most.max(-0.93 * clear / share.max(1e-3));
            }
            far += faces * (most - press);
        }
        let slope = far * (1.0 / x);
        let mut turn = Pair::ZERO;
        for d in 0..2 {
            turn.0[d] = slope.0[d] + far.0[d] / (ends.0[d] - x).max(1.0);
        }
        self.follow(-1.0);
        let near = self.reach.0[0].max(self.reach.0[1]) as usize;
        let (mut y, mut s) = (slope, slope);
        for k in 1..=near + PAST {
            let i = self.waves.out_at(k);
            self.waves.cells[i] += y * 0.5;
            if k < self.far {
                let i = self.waves.in_at(k);
                self.waves.cells[i] += y * 0.5;
            }
            s -= turn * grip.at(k);
            y += s;
        }
        self.come_in(slope * -0.5);
        self.follow(1.0);
        self.board.look_everywhere();
        // The end hears a ramp: a string held aside is a wave that keeps climbing.
        let back = slope - turn;
        let mut at = Pair::ZERO;
        for d in 0..2 {
            at.0[d] = -back.0[d] * (ends.0[d] - self.reach.0[d]) * 0.5;
        }
        self.end.add_ramp(&self.coefs, at, back * -0.5);
        self.hidden += slope;
        let l = self.half();
        self.energy += (slope.squared() * x + back.squared() * (l - x).max(0.0)) * (0.25 / l);
        turn * 0.5
    }

    /// The string gets shorter: it is stopped at `to` from now on. It was `height` over the board
    /// there and is so no longer. The finger takes `seconds` to land. `rings`: it was not at rest.
    fn land(&mut self, to: f64, height: f64, seconds: f64, rings: bool) {
        self.settle();
        self.stop = to;
        self.stale = true;
        // The round trip and the losses of the new length, without moving anything yet.
        let (reach, far) = self.plan();
        if height != 0.0 {
            // Seen from the new line between stop and bridge, the string is now away from it.
            if rings {
                self.sense.moves();
            }
            let slope = Pair([height / self.half(), 0.0]);
            self.follow(-1.0);
            let near = reach.0[0].max(reach.0[1]) as usize;
            for k in 1..=near + PAST {
                let i = self.waves.out_at(k);
                self.waves.cells[i] += slope * (0.5 * k as f64);
                if k < far {
                    let i = self.waves.in_at(k);
                    self.waves.cells[i] += slope * (0.5 * k as f64);
                }
            }
            self.come_in(slope * -0.5);
            self.follow(1.0);
            self.hidden += slope;
            self.energy += slope.squared() * 0.25;
        }
        // Where the string was at the new stop, it is still; now the finger takes it to the board.
        if rings {
            self.hand_over(reach, far, seconds);
            if let Some(l) = &mut self.landing {
                // The height is not a swing, and comes down as it does on a string at rest.
                l.off = Pair([height, 0.0]);
                l.swing -= l.off;
            }
        } else {
            let (_, off, _) = self.replan(reach, far, Pair::ZERO);
            self.landing = Some(Landing { off, ..Landing::from(Pair::ZERO, Pair::ZERO, seconds * self.rate) });
        }
        self.layout(false);
        self.placed();
        self.wake();
    }

    /// The string gets longer: the finger is gone from where it stopped the string, and what is
    /// behind it, at rest until now, joins in.
    fn extend(&mut self, to: f64) {
        self.settle();
        let stop = self.half_now();
        self.stop = to;
        self.stale = true;
        let (reach, far) = self.plan();
        // On its way out and back the wave now meets a stretch where nothing moves. What had passed
        // the old stop by now is as much further behind.
        let more = 2.0 * (self.half() - stop);
        let level = self.waves.out_between(stop);
        let at = stop.ceil() as usize;
        for k in (at..=(reach.0[0].max(reach.0[1]) as usize) + PAST).rev() {
            let from = k as f64 - more;
            let y = if from > stop { self.waves.out_between(from) } else { level };
            let i = self.waves.out_at(k);
            self.waves.cells[i] = y;
        }
        // Between what moves and what was still the string is bent, and flesh takes its time to let go of that.
        let soft = ((LEAVES * self.rate) as usize).min(at / 2);
        let bent = self.waves.out_between(stop - 1.0) - level;
        self.follow(-1.0);
        for j in 1..soft {
            let (i, x) = (self.waves.out_at(at - j), 1.0 - j as f64 / soft as f64);
            self.waves.cells[i] -= bent * (j as f64 * x * x);
        }
        self.follow(1.0);
        self.hand_over(reach, far, 2.0 * LEAVES);
        self.layout(false);
        self.placed();
        self.wake();
    }
}
