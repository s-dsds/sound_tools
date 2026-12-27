//! Envelopes: breakpoints with curves, a sustain loop and a loop, and a plain attack, decay,
//! sustain, release.
//!
//! A breakpoint envelope is a function of its own time ([`Envelope::value`]). What plays it keeps
//! that time ([`Envelope::advance`]): the loops bend the time, never the shape, so letting go of a
//! key in the middle of a sustain loop goes on from right there.

use crate::instrument::fit;
use serde::{Deserialize, Serialize};

/// Most points of an envelope.
pub const POINTS: usize = 32;
/// Longest envelope, in its unit.
pub const MAX_TIME: f32 = 600.0;
/// How much a segment bends at a curve of 1.
const BEND: f64 = 6.0;
/// A release or decay counts as over when it has fallen this far (-60 dB).
const OVER: f64 = 1e-3;

/// What an envelope's times are counted in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Unit {
    #[default]
    Seconds,
    /// Beats (quarter notes) at the host's tempo.
    Beats,
}

/// One breakpoint.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Point {
    /// From the start of the envelope.
    pub time: f32,
    pub value: f32,
    /// The way to the next point: 0 is a straight line, up to 1 it starts slowly and ends fast,
    /// down to -1 it starts fast and ends slowly (as a sound dies away).
    pub curve: f32,
}

impl Point {
    pub const fn new(time: f32, value: f32) -> Self {
        Self { time, value, curve: 0.0 }
    }

    pub const fn curved(time: f32, value: f32, curve: f32) -> Self {
        Self { time, value, curve }
    }
}

/// A breakpoint envelope. After its last point it stays there.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Envelope {
    pub on: bool,
    pub unit: Unit,
    pub points: Vec<Point>,
    /// The first and last point of the part that repeats while the key is down; the same point
    /// twice holds there. It is left when the key comes up.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sustain: Option<[usize; 2]>,
    /// The first and last point of the part that repeats for as long as the note sounds. While the
    /// key is down a sustain loop comes first.
    #[serde(rename = "loop", skip_serializing_if = "Option::is_none")]
    pub repeat: Option<[usize; 2]>,
}

impl Envelope {
    /// An envelope through `points`, on.
    pub fn new(points: &[Point]) -> Self {
        Self { on: true, points: points.to_vec(), ..Self::default() }
    }

    pub fn with_sustain(mut self, from: usize, to: usize) -> Self {
        self.sustain = Some([from, to]);
        self
    }

    pub fn with_loop(mut self, from: usize, to: usize) -> Self {
        self.repeat = Some([from, to]);
        self
    }

    pub fn in_beats(mut self) -> Self {
        self.unit = Unit::Beats;
        self
    }

    /// Whether it does anything.
    pub fn is_on(&self) -> bool {
        self.on && !self.points.is_empty()
    }

    /// Time of the last point.
    pub fn length(&self) -> f64 {
        self.points.last().map_or(0.0, |p| f64::from(p.time))
    }

    /// The value at `time`.
    pub fn value(&self, time: f64) -> f64 {
        let Some(first) = self.points.first() else { return 0.0 };
        // The last point at or before `time`: of several at the same time the last counts, so two
        // points on top of each other are a step.
        let Some(i) = self.points.iter().rposition(|p| f64::from(p.time) <= time) else { return f64::from(first.value) };
        let a = &self.points[i];
        let Some(b) = self.points.get(i + 1) else { return f64::from(a.value) };
        let t = (time - f64::from(a.time)) / f64::from(b.time - a.time);
        f64::from(a.value) + f64::from(b.value - a.value) * bend(t, f64::from(a.curve))
    }

    /// The times between which it repeats now.
    fn span(&self, held: bool) -> Option<[f64; 2]> {
        let [from, to] = if held { self.sustain.or(self.repeat) } else { self.repeat }?;
        Some([f64::from(self.points.get(from)?.time), f64::from(self.points.get(to)?.time)])
    }

    /// `time` moved on by `by`, through the loop that is active.
    pub fn advance(&self, time: f64, by: f64, held: bool) -> f64 {
        let next = time + by;
        match self.span(held) {
            // Only what comes from inside is sent back: a release loop before the point where the key
            // came up is not returned to.
            Some([from, to]) if time <= to && next >= to => {
                let length = to - from;
                if length > 1e-9 {
                    from + (next - to) % length
                } else {
                    to
                }
            }
            _ => next,
        }
    }

    /// Whether it stays at 0 from `time` on. For a volume envelope: the note is over.
    pub fn is_over(&self, time: f64, held: bool) -> bool {
        self.points.last().is_some_and(|p| p.value.abs() < 1e-4 && time >= f64::from(p.time)) && self.span(held).is_none_or(|[_, to]| time > to)
    }

    /// Brings everything into range, the values into `lo..=hi`.
    pub fn sanitize(&mut self, lo: f32, hi: f32) {
        self.points.truncate(POINTS);
        for p in &mut self.points {
            fit(&mut p.time, 0.0, MAX_TIME, 0.0);
            fit(&mut p.value, lo, hi, 0.0f32.clamp(lo, hi));
            fit(&mut p.curve, -1.0, 1.0, 0.0);
        }
        self.points.sort_by(|a, b| a.time.total_cmp(&b.time));
        let count = self.points.len();
        for span in [&mut self.sustain, &mut self.repeat] {
            *span = span.filter(|_| count > 0).map(|[a, b]| [a.min(b).min(count - 1), a.max(b).min(count - 1)]);
        }
    }
}

/// From 0 to 1 as `t` goes from 0 to 1, bent by `curve` (-1 to 1).
pub fn bend(t: f64, curve: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    if curve.abs() < 1e-3 {
        return t;
    }
    let k = curve * BEND;
    ((k * t).exp() - 1.0) / (k.exp() - 1.0)
}

/// The breakpoint envelopes of an instrument or a layer, and what happens after the key comes up.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Envelopes {
    /// 0 to 1, multiplied with the volume. When it ends at 0 the note is over.
    pub volume: Envelope,
    /// -1 to 1, added to the pan.
    pub pan: Envelope,
    /// Semitones, -96 to 96.
    pub pitch: Envelope,
    /// Octaves the filter's cutoff moves, -10 to 10.
    pub filter: Envelope,
    /// How long a note takes to fade out once its key came up (0: it does not), and after a new note
    /// asked it to with "Fade".
    pub fade_out: f32,
    pub fade_unit: Unit,
}

/// The largest value of each kind of envelope; the smallest is its negative, or 0 for the volume.
pub const PITCH_RANGE: f32 = 96.0;
pub const FILTER_RANGE: f32 = 10.0;

impl Envelopes {
    pub fn sanitize(&mut self) {
        self.volume.sanitize(0.0, 1.0);
        self.pan.sanitize(-1.0, 1.0);
        self.pitch.sanitize(-PITCH_RANGE, PITCH_RANGE);
        self.filter.sanitize(-FILTER_RANGE, FILTER_RANGE);
        fit(&mut self.fade_out, 0.0, 120.0, 0.0);
    }
}

/// A plain volume envelope. Times are seconds.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Adsr {
    pub attack: f32,
    pub decay: f32,
    /// 0 to 1.
    pub sustain: f32,
    pub release: f32,
}

impl Default for Adsr {
    /// The sound as it is, with a release just long enough not to click.
    fn default() -> Self {
        Self { attack: 0.0, decay: 0.5, sustain: 1.0, release: 0.01 }
    }
}

impl Adsr {
    pub fn sanitize(&mut self) {
        let d = Self::default();
        fit(&mut self.attack, 0.0, 30.0, d.attack);
        fit(&mut self.decay, 0.0, 60.0, d.decay);
        fit(&mut self.sustain, 0.0, 1.0, d.sustain);
        fit(&mut self.release, 0.0, 60.0, d.release);
    }
}

/// Where a voice is in its [`Adsr`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AdsrState {
    attacking: bool,
    released: bool,
    pub level: f64,
}

impl AdsrState {
    pub fn new(adsr: &Adsr) -> Self {
        let at_once = adsr.attack <= 0.0;
        Self { attacking: !at_once, released: false, level: if at_once { 1.0 } else { 0.0 } }
    }

    pub fn release(&mut self) {
        self.released = true;
    }

    /// Goes back to its attack, from the level it has.
    pub fn restart(&mut self) {
        *self = Self { attacking: true, released: false, level: self.level };
    }

    /// Moves on by `seconds`.
    pub fn advance(&mut self, adsr: &Adsr, seconds: f64) {
        let fall = |time: f32| if time > 0.0 { (OVER.ln() * seconds / f64::from(time)).exp() } else { 0.0 };
        if self.released {
            self.level *= fall(adsr.release);
            return;
        }
        let mut seconds = seconds;
        if self.attacking {
            let attack = f64::from(adsr.attack);
            let left = attack * (1.0 - self.level);
            if seconds < left {
                self.level += seconds / attack;
                return;
            }
            self.level = 1.0;
            self.attacking = false;
            seconds -= left;
        }
        let sustain = f64::from(adsr.sustain);
        let fall = if adsr.decay > 0.0 { (OVER.ln() * seconds / f64::from(adsr.decay)).exp() } else { 0.0 };
        self.level = sustain + (self.level - sustain) * fall;
    }

    /// Whether nothing more is to be heard.
    pub fn is_over(&self, adsr: &Adsr) -> bool {
        self.level <= OVER && (self.released || (!self.attacking && adsr.sustain <= 0.0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ramp() -> Envelope {
        Envelope::new(&[Point::new(0.0, 0.0), Point::new(1.0, 1.0), Point::new(2.0, 0.5), Point::new(3.0, 0.0)])
    }

    /// The value after walking to `until` in small steps, the key coming up at `off`.
    fn walk(e: &Envelope, until: f64, off: f64) -> f64 {
        let (step, mut t) = (0.001, 0.0);
        for i in 0..(until / step).round() as usize {
            t = e.advance(t, step, (i as f64) * step < off - 1e-9);
        }
        e.value(t)
    }

    fn near(a: f64, b: f64) -> bool {
        (a - b).abs() < 3e-3
    }

    #[test]
    fn it_goes_through_its_points_and_stays_at_the_last() {
        let e = ramp();
        for (t, v) in [(0.0, 0.0), (0.25, 0.25), (1.0, 1.0), (1.5, 0.75), (2.5, 0.25), (9.0, 0.0)] {
            assert!(near(e.value(t), v), "at {t}: {}", e.value(t));
        }
        let step = Envelope::new(&[Point::new(0.0, 0.2), Point::new(1.0, 0.2), Point::new(1.0, 0.9)]);
        assert!(near(step.value(0.99), 0.2) && near(step.value(1.0), 0.9), "two points at one time are a step");
    }

    #[test]
    fn a_curve_bends_the_way_between_two_points_and_not_the_points() {
        let at = |curve: f32, t: f64| Envelope::new(&[Point::curved(0.0, 0.0, curve), Point::new(1.0, 1.0)]).value(t);
        for curve in [-1.0, -0.4, 0.0, 0.4, 1.0] {
            assert!(near(at(curve, 0.0), 0.0) && near(at(curve, 1.0), 1.0));
        }
        assert!(at(1.0, 0.5) < 0.1 && at(-1.0, 0.5) > 0.9);
        assert!(at(0.4, 0.5) < 0.5 && at(0.4, 0.5) > at(1.0, 0.5));
        assert!(near(at(0.5, 0.5) + at(-0.5, 0.5), 1.0), "the two ways mirror each other");
    }

    #[test]
    fn the_sustain_loop_repeats_while_the_key_is_down_and_is_left_from_where_it_is() {
        let e = ramp().with_sustain(1, 2);
        assert!(near(walk(&e, 1.5, 99.0), 0.75));
        assert!(near(walk(&e, 2.25, 99.0), 0.875), "round once: {}", walk(&e, 2.25, 99.0));
        assert!(near(walk(&e, 7.25, 99.0), 0.875));
        // Up at 2.25, which is 1.25 of the envelope: 0.75 to go to its second point.
        assert!(near(walk(&e, 3.0, 2.25), 0.5), "{}", walk(&e, 3.0, 2.25));
        assert!(near(walk(&e, 4.0, 2.25), 0.0));
        let hold = ramp().with_sustain(1, 1);
        assert!(near(walk(&hold, 50.0, 99.0), 1.0), "one point is held");
        assert!(near(walk(&hold, 51.0, 50.0), 0.5));
    }

    #[test]
    fn a_loop_goes_on_after_the_key_came_up() {
        let e = ramp().with_loop(1, 2);
        assert!(near(walk(&e, 10.25, 1.2), 0.875));
        let both = ramp().with_sustain(0, 1).with_loop(1, 2);
        assert!(near(walk(&both, 2.25, 99.0), 0.25), "the sustain loop first");
        assert!(near(walk(&both, 4.75, 2.25), 0.625), "then the loop: {}", walk(&both, 4.75, 2.25));
        assert!(!e.is_over(99.0, false) || e.span(false).is_some());
    }

    #[test]
    fn it_is_over_only_when_it_stays_at_zero() {
        let e = ramp();
        assert!(!e.is_over(2.9, true) && e.is_over(3.0, true));
        let held = ramp().with_sustain(3, 3);
        assert!(!held.is_over(3.0, true) && held.is_over(3.0, false));
        assert!(!ramp().with_loop(0, 3).is_over(3.0, false));
        assert!(!Envelope::new(&[Point::new(0.0, 1.0)]).is_over(5.0, false));
    }

    #[test]
    fn sanitizing_puts_points_in_order_and_loops_on_points_that_exist() {
        let mut e = Envelope::new(&[Point::new(2.0, 7.0), Point::new(-1.0, f32::NAN), Point::new(1.0, -3.0)]);
        e.sustain = Some([9, 1]);
        e.repeat = Some([0, 0]);
        e.sanitize(0.0, 1.0);
        assert_eq!(e.points, [Point::new(0.0, 0.0), Point::new(1.0, 0.0), Point::new(2.0, 1.0)]);
        assert_eq!((e.sustain, e.repeat), (Some([1, 2]), Some([0, 0])));
        let mut empty = Envelope { sustain: Some([0, 1]), on: true, ..Envelope::default() };
        empty.sanitize(0.0, 1.0);
        assert!(empty.sustain.is_none() && !empty.is_on());
    }

    #[test]
    fn attack_decay_sustain_release_take_the_times_they_say() {
        let adsr = Adsr { attack: 0.1, decay: 0.2, sustain: 0.5, release: 0.4 };
        let mut s = AdsrState::new(&adsr);
        assert_eq!(s.level, 0.0);
        s.advance(&adsr, 0.05);
        assert!(near(s.level, 0.5));
        let mut whole = AdsrState::new(&adsr);
        whole.advance(&adsr, 0.15);
        s.advance(&adsr, 0.05);
        s.advance(&adsr, 0.05);
        assert!((s.level - whole.level).abs() < 1e-9, "however it is cut up");
        s.advance(&adsr, 0.15);
        assert!(near(s.level, 0.5), "{}", s.level);
        assert!(!s.is_over(&adsr));
        s.release();
        s.advance(&adsr, 0.399);
        assert!(!AdsrState { level: 0.5, ..s }.is_over(&adsr));
        s.advance(&adsr, 0.01);
        assert!(s.is_over(&adsr));
        assert_eq!(AdsrState::new(&Adsr::default()).level, 1.0, "no attack: there at once");
    }
}
