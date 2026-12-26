//! Every unit behind one face, for racks and windows that do not want to know what is in the box:
//! stereo in, stereo out, a handful of numbers, anywhere in a graph. What there is stands in
//! [`crate::DEVICES`].
//!
//! Units with one channel get a second one when the two sides differ, and only then: it starts as a
//! copy of the first, so nobody hears it come in. Echo and springs, which give only what they add, get
//! a Mix here that can also leave the dry sound out.

use crate::grid::{Glide, Steps, GRID};
use crate::room::blend;
use crate::table::{DeviceSpec, DEVICES, KNOBS};
use crate::*;
use bass_fx::parts::{db, guard, out, unit, Tail};
use dsp_kit::rates::{RATE_BEATS, RATE_LABELS};

/// Frames handed to a unit at once: the step of the engine. Knobs are looked at when one begins.
const STEP: usize = 32;

/// Where the knobs of a device stand, in the order of its table; what is over is 0.
pub(crate) type Values = [f32; KNOBS];

/// What a [`Device`] is made of.
pub(crate) trait Body: Send {
    fn set(&mut self, v: &Values);
    /// At most [`STEP`] frames, both sides equally long.
    fn process(&mut self, l: &mut [f32], r: &mut [f32]);
    fn reset(&mut self);
    fn idle(&self) -> bool;
    fn kick(&mut self, _strength: f32) {}
    fn pitch(&mut self, _hz: f32) {}
    fn tempo(&mut self, _bpm: f64, _beat: f64) {}
    fn hold(&mut self, _on: bool) {}
    fn alone(&mut self, _on: bool) {}
}

/// One device of [`DEVICES`], ready to run. Making one allocates, nothing else does.
pub struct Device {
    spec: &'static DeviceSpec,
    body: Box<dyn Body>,
    values: Values,
    news: bool,
    at: usize,
}

impl Device {
    /// The device with this key, with its knobs at their defaults.
    pub fn new(key: &str, sample_rate: f64) -> Option<Self> {
        DEVICES.iter().find(|d| d.key == key).map(|spec| Self::of(spec, sample_rate))
    }

    pub fn of(spec: &'static DeviceSpec, sample_rate: f64) -> Self {
        let mut values = [0.0; KNOBS];
        values.iter_mut().zip(spec.knobs).for_each(|(v, knob)| *v = knob.default);
        Self { spec, body: (spec.make)(sample_rate), values, news: true, at: 0 }
    }

    pub fn spec(&self) -> &'static DeviceSpec {
        self.spec
    }

    /// Turns knob number `knob`. Any value is safe.
    pub fn turn(&mut self, knob: usize, value: f32) {
        if let (Some(v), Some(spec)) = (self.values.get_mut(knob), self.spec.knobs.get(knob)) {
            let value = spec.sanitize(value);
            self.news |= *v != value;
            *v = value;
        }
    }

    /// All knobs at once, in the order of the table; missing ones stay.
    pub fn set(&mut self, values: &[f32]) {
        values.iter().enumerate().for_each(|(i, v)| self.turn(i, *v));
    }

    pub fn value(&self, knob: usize) -> f32 {
        self.values.get(knob).copied().unwrap_or(0.0)
    }

    /// In place, any length.
    pub fn process(&mut self, l: &mut [f32], r: &mut [f32]) {
        let n = l.len().min(r.len());
        let mut from = 0;
        while from < n {
            if self.at == 0 && std::mem::take(&mut self.news) {
                self.body.set(&self.values);
            }
            let len = (STEP - self.at).min(n - from);
            self.body.process(&mut l[from..from + len], &mut r[from..from + len]);
            self.at = (self.at + len) % STEP;
            from += len;
        }
    }

    /// Silence at once; the next sound finds the knobs where they are.
    pub fn reset(&mut self) {
        self.body.reset();
        (self.news, self.at) = (true, 0);
    }

    /// Nothing left to ring: with silent input there is no need to call.
    pub fn idle(&self) -> bool {
        self.body.idle()
    }

    /// The boot of the engineer, for those with a [`Gesture::Kick`]. 1 is a good one.
    pub fn kick(&mut self, strength: f32) {
        self.body.kick(strength);
    }

    /// Hz of the note that sounds, for those with a [`Gesture::Pitch`].
    pub fn pitch(&mut self, hz: f32) {
        self.body.pitch(hz);
    }

    /// Closes the loop of an echo: what is in it goes round without fading, and nothing new gets in. Others do
    /// not care. Stays until it is said otherwise.
    pub fn hold(&mut self, on: bool) {
        self.body.hold(on);
    }

    /// Echoes and spaces give only what they add, whatever Mix says: the dry sound fades out of them. Others do
    /// not care. Stays until it is said otherwise.
    pub fn alone(&mut self, on: bool) {
        self.body.alone(on);
    }

    /// The song: beats per minute, and where it is, in beats. For those with a [`Gesture::Tempo`], before
    /// every block or whenever it changes.
    pub fn tempo(&mut self, bpm: f64, beat: f64) {
        if bpm.is_finite() && beat.is_finite() {
            self.body.tempo(bpm.clamp(20.0, 999.0), beat);
        }
    }
}

/// A unit with one channel, twice.
pub(crate) struct Twin<U, F> {
    one: U,
    two: U,
    apart: bool,
    set: F,
}

/// A stereo unit that works in place.
pub(crate) struct Whole<U, F>(U, F);

macro_rules! bodies {
    (mono: $($mono:ident),+; stereo: $($stereo:ident $(+ $alone:ident)?),+) => {
        $(impl<F: Fn(&mut $mono, &Values) + Send> Body for Twin<$mono, F> {
            fn set(&mut self, v: &Values) {
                (self.set)(&mut self.one, v);
                (self.set)(&mut self.two, v);
            }
            fn process(&mut self, l: &mut [f32], r: &mut [f32]) {
                let same = if self.apart { 0 } else { l.iter().zip(r.iter()).position(|(l, r)| l != r).unwrap_or(l.len()) };
                let ((l, l2), (r, r2)) = (l.split_at_mut(same), r.split_at_mut(same));
                if !l.is_empty() {
                    self.one.process(l);
                    r.copy_from_slice(l);
                }
                if !l2.is_empty() {
                    if !std::mem::replace(&mut self.apart, true) {
                        self.two.clone_from(&self.one);
                    }
                    self.one.process(l2);
                    self.two.process(r2);
                    if self.one.idle() && self.two.idle() {
                        self.apart = false;
                    }
                }
            }
            fn reset(&mut self) {
                self.one.reset();
                self.apart = false;
            }
            fn idle(&self) -> bool {
                self.one.idle() && (!self.apart || self.two.idle())
            }
        }
        impl Twin<$mono, ()> {
            pub fn boxed(sr: f64, set: impl Fn(&mut $mono, &Values) + Send + 'static) -> Box<dyn Body> {
                Box::new(Twin { one: $mono::new(sr), two: $mono::new(sr), apart: false, set })
            }
        })+
        $(impl<F: Fn(&mut $stereo, &Values) + Send> Body for Whole<$stereo, F> {
            fn set(&mut self, v: &Values) {
                (self.1)(&mut self.0, v);
            }
            fn process(&mut self, l: &mut [f32], r: &mut [f32]) {
                self.0.process(l, r);
            }
            fn reset(&mut self) {
                self.0.reset();
            }
            fn idle(&self) -> bool {
                self.0.idle()
            }
            $(fn $alone(&mut self, on: bool) {
                self.0.$alone(on);
            })?
        }
        impl Whole<$stereo, ()> {
            pub fn boxed(sr: f64, set: impl Fn(&mut $stereo, &Values) + Send + 'static) -> Box<dyn Body> {
                Box::new(Whole($stereo::new(sr), set))
            }
        })+
    };
}
bodies!(mono: Comp, Wah, Fuzz, Amp; stereo: Desk, Room + alone, Plate + alone, Tape, Console, Isolator, Phaser, Swirl);

/// Note lengths a device can follow, and last its own time.
pub(crate) const TIMES: [&str; RATE_LABELS.len() + 1] = {
    let mut labels = ["Free"; RATE_LABELS.len() + 1];
    let mut i = 0;
    while i < RATE_LABELS.len() {
        labels[i] = RATE_LABELS[i];
        i += 1;
    }
    labels
};

/// Beats of choice `v` of [`TIMES`]; None: it is free.
fn beats(v: f32) -> Option<f64> {
    RATE_BEATS.get(v as usize).copied()
}

/// Seconds that choice `v` of [`TIMES`] stands for, or `ms` if it is free.
pub(crate) fn seconds(v: f32, ms: f32, bpm: f64) -> f32 {
    beats(v).map_or(1e-3 * ms, |b| (60.0 * b / bpm) as f32)
}

/// The tremolo, which follows the song: time, Hz, depth, shape.
pub(crate) struct Pulse {
    unit: Trem,
    v: Values,
    bpm: f64,
}

impl Pulse {
    pub fn boxed(sr: f64) -> Box<dyn Body> {
        Box::new(Self { unit: Trem::new(sr), v: [0.0; KNOBS], bpm: 120.0 })
    }
}

impl Body for Pulse {
    fn set(&mut self, v: &Values) {
        self.v = *v;
        let hz = beats(v[0]).map_or(v[1], |b| (self.bpm / 60.0 / b) as f32);
        self.unit.set(&TremSettings { hz, depth: v[2], shape: v[3] });
    }
    fn process(&mut self, l: &mut [f32], r: &mut [f32]) {
        self.unit.process(l, r);
    }
    fn reset(&mut self) {
        self.unit.reset();
    }
    fn idle(&self) -> bool {
        self.unit.idle()
    }
    fn tempo(&mut self, bpm: f64, beat: f64) {
        if self.bpm != bpm {
            self.bpm = bpm;
            let v = self.v;
            self.set(&v);
        }
        if let Some(beats) = beats(self.v[0]) {
            self.unit.align((beat / beats).rem_euclid(1.0));
        }
    }
}

/// The weight below, which has to be told the note.
pub(crate) struct Below(Weight, WeightSettings);

impl Below {
    pub fn boxed(sr: f64) -> Box<dyn Body> {
        Box::new(Self(Weight::new(sr), WeightSettings::default()))
    }
}

impl Body for Below {
    fn set(&mut self, v: &Values) {
        self.1.amount = v[0];
        self.0.set(&self.1);
    }
    fn process(&mut self, l: &mut [f32], r: &mut [f32]) {
        self.0.process(l, r);
    }
    fn reset(&mut self) {
        self.0.reset();
    }
    fn idle(&self) -> bool {
        self.0.idle()
    }
    fn pitch(&mut self, hz: f32) {
        self.1.pitch = hz;
        self.0.set(&self.1);
    }
}

/// A volume knob.
struct Level {
    goal: f64,
    gain: Glide<1>,
    clock: usize,
}

impl Level {
    fn new(sr: f64) -> Self {
        Self { goal: 1.0, gain: Glide::new(0.005, sr), clock: 0 }
    }
    fn reset(&mut self) {
        self.gain.reset();
        self.clock = 0;
    }
}

impl Steps for Level {
    fn clock(&mut self) -> &mut usize {
        &mut self.clock
    }
    fn steer(&mut self) {
        self.gain.step(&[self.goal]);
    }
    fn piece(&mut self, at: usize, l: &mut [f32], r: &mut [f32]) {
        let gain = self.gain.line(0, at);
        for (i, (l, r)) in l.iter_mut().zip(r.iter_mut()).enumerate() {
            (*l, *r) = (out(f64::from(*l) * gain.at(i)), out(f64::from(*r) * gain.at(i)));
        }
    }
}

/// Three heads and a spring, in the time of the song and with a boot against it.
pub(crate) struct Boxed(TapeBox, Values, f64);

impl Boxed {
    pub fn boxed(sr: f64) -> Box<dyn Body> {
        Box::new(Self(TapeBox::new(sr), [0.0; KNOBS], 120.0))
    }
}

impl Body for Boxed {
    fn set(&mut self, v: &Values) {
        self.1 = *v;
        let [heads, time, free, feedback, tone, wear, spring, mix] = *v;
        let heads = Heads::from_index(heads as usize);
        self.0.set(&TapeBoxSettings { heads, time: seconds(time, free, self.2), feedback, tone, wear, spring, mix });
    }
    fn process(&mut self, l: &mut [f32], r: &mut [f32]) {
        self.0.process(l, r);
    }
    fn reset(&mut self) {
        self.0.reset();
    }
    fn idle(&self) -> bool {
        self.0.idle()
    }
    fn kick(&mut self, strength: f32) {
        self.0.kick(strength);
    }
    fn hold(&mut self, on: bool) {
        self.0.hold(on);
    }
    fn alone(&mut self, on: bool) {
        self.0.alone(on);
    }
    fn tempo(&mut self, bpm: f64, _beat: f64) {
        if self.2 != bpm {
            self.2 = bpm;
            let v = self.1;
            self.set(&v);
        }
    }
}

/// Speakers: a sound that is the same on both sides goes through one cabinet with two microphones.
/// Once it is not, each side gets a cabinet of its own, of which it keeps its microphone; the second
/// one is faded in, as it starts empty.
pub(crate) struct Cabs {
    one: Cab,
    two: Cab,
    apart: bool,
    share: f32,
    step: f32,
    level: Level,
    kind: CabKind,
}

impl Cabs {
    pub fn boxed(kind: CabKind, sr: f64) -> Box<dyn Body> {
        let step = (1.0 / (0.012 * sr)) as f32;
        let (one, two) = (Cab::new(sr), Cab::new(sr));
        Box::new(Self { one, two, apart: false, share: 0.0, step, level: Level::new(sr), kind })
    }
}

impl Body for Cabs {
    fn set(&mut self, v: &Values) {
        for cab in [&mut self.one, &mut self.two] {
            cab.set(&CabSettings { kind: self.kind, mic: v[0], direct: 0.0 });
            cab.set_age(v[1]);
        }
        self.level.goal = db(f64::from(v[2]));
    }

    fn process(&mut self, l: &mut [f32], r: &mut [f32]) {
        let n = l.len();
        let same = if self.apart { 0 } else { l.iter().zip(r.iter()).position(|(l, r)| l != r).unwrap_or(n) };
        let (mut a, mut b) = ([0.0f32; STEP], [0.0f32; STEP]);
        (a[..n].copy_from_slice(l), b[..n].copy_from_slice(r));
        if same > 0 {
            self.one.process(&a[..same], &a[..same], &mut l[..same], &mut r[..same]);
        }
        if same < n {
            if !std::mem::replace(&mut self.apart, true) {
                self.two.reset();
                self.share = 0.0;
            }
            let mut spare = [0.0f32; STEP];
            let spare = &mut spare[..n - same];
            self.one.process(&a[same..n], &a[same..n], &mut l[same..], &mut r[same..]);
            self.two.process(&b[same..n], &b[same..n], &mut a[same..n], spare);
            for (r, own) in r[same..].iter_mut().zip(spare) {
                self.share = (self.share + self.step).min(1.0);
                *r += (*own - *r) * self.share;
            }
            if self.one.idle() && self.two.idle() {
                self.apart = false;
            }
        }
        self.level.steps(l, r);
    }

    fn reset(&mut self) {
        self.one.reset();
        self.level.reset();
        self.apart = false;
    }

    fn idle(&self) -> bool {
        self.one.idle() && (!self.apart || self.two.idle())
    }
}

/// Echo and springs give only what they add: here the dry sound joins in again, or not.
pub(crate) struct Sent<U, F> {
    unit: U,
    set: F,
    /// Which knob is the mix.
    mix: usize,
    goal: f64,
    gains: Glide<2>,
    clock: usize,
    bpm: f64,
    values: Values,
    /// Nothing dry comes out.
    alone: bool,
    /// The dry sound: it may still pass when nothing is left of the wet one.
    dry: Tail,
}

/// Stereo in, only the effect out.
pub(crate) trait Effect: Send {
    fn effect(&mut self, input: [&[f32]; 2], wet: [&mut [f32]; 2]);
    fn clear(&mut self);
    fn over(&self) -> bool;
    fn boot(&mut self, _strength: f32) {}
    fn hold(&mut self, _on: bool) {}
}

impl Effect for Echo {
    fn hold(&mut self, on: bool) {
        Echo::hold(self, on);
    }
    fn effect(&mut self, input: [&[f32]; 2], wet: [&mut [f32]; 2]) {
        self.process(input, wet);
    }
    fn clear(&mut self) {
        self.reset();
    }
    fn over(&self) -> bool {
        self.idle()
    }
}

impl Effect for Spring {
    fn effect(&mut self, input: [&[f32]; 2], wet: [&mut [f32]; 2]) {
        self.process(input, wet);
    }
    fn clear(&mut self) {
        self.reset();
    }
    fn over(&self) -> bool {
        self.idle()
    }
    fn boot(&mut self, strength: f32) {
        self.kick(strength);
    }
}

impl<U: Effect + 'static, F: Fn(&mut U, &Values, f64) + Send + 'static> Sent<U, F> {
    /// `set` gets the knobs and the tempo.
    pub fn boxed(unit: U, mix: usize, sr: f64, set: F) -> Box<dyn Body> {
        let gains = Glide::new(0.008, sr);
        Box::new(Self { unit, set, mix, goal: 0.0, gains, clock: 0, bpm: 120.0, values: [0.0; KNOBS], alone: false, dry: Tail::new() })
    }
}

impl<U: Effect, F> Steps for Sent<U, F> {
    fn clock(&mut self) -> &mut usize {
        &mut self.clock
    }
    fn steer(&mut self) {
        let [dry, wet] = blend(self.goal);
        self.gains.step(&[if self.alone { 0.0 } else { dry }, wet]);
    }
    fn piece(&mut self, at: usize, l: &mut [f32], r: &mut [f32]) {
        let n = l.len();
        let mut x = [[0.0f32; GRID]; 2];
        x[0][..n].copy_from_slice(l);
        x[1][..n].copy_from_slice(r);
        self.unit.effect([&x[0][..n], &x[1][..n]], [l, r]);
        let (dry, wet) = (self.gains.line(0, at), self.gains.line(1, at));
        for (x, y) in x.iter().zip([l, r]) {
            for (i, (x, y)) in x.iter().zip(y).enumerate() {
                *y = out(f64::from(guard(*x)) * dry.at(i) + f64::from(*y) * wet.at(i));
            }
        }
        self.dry.feed(bass_fx::parts::peak_of(&x[0][..n], &x[1][..n]), n);
    }
}

impl<U: Effect, F: Fn(&mut U, &Values, f64) + Send> Body for Sent<U, F> {
    fn set(&mut self, v: &Values) {
        self.values = *v;
        self.goal = unit(v[self.mix]);
        (self.set)(&mut self.unit, v, self.bpm);
    }
    fn process(&mut self, l: &mut [f32], r: &mut [f32]) {
        self.steps(l, r);
    }
    fn reset(&mut self) {
        self.unit.clear();
        self.gains.reset();
        (self.clock, self.dry) = (0, Tail::new());
    }
    fn idle(&self) -> bool {
        self.unit.over() && self.dry.over(GRID)
    }
    fn kick(&mut self, strength: f32) {
        self.unit.boot(strength);
    }
    fn hold(&mut self, on: bool) {
        self.unit.hold(on);
    }
    fn alone(&mut self, on: bool) {
        self.alone = on;
    }
    fn tempo(&mut self, bpm: f64, _beat: f64) {
        if self.bpm != bpm {
            self.bpm = bpm;
            (self.set)(&mut self.unit, &self.values, bpm);
        }
    }
}
