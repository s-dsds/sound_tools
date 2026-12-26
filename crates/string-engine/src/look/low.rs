//! The low end by frequency: what the box makes of the strings, and what Weight adds. The numbers of both
//! belong to the model of the box and to the effect. They are not copied here: both are measured, as they
//! are when they play.

use super::is_hollow;
use crate::kind::Kind;
use crate::params::Values;
use crate::voices::Setup;
use amp_kit::{Weight, WeightSettings};
use std::f64::consts::TAU;
use std::sync::OnceLock;
use string_model::{Body, BodySettings};

/// The lowest frequency that is measured, and how many octaves from there.
const FROM: f64 = 20.0;
const OCTAVES: usize = 7;

/// Something by frequency, from 20 Hz up.
#[derive(Clone, Debug, PartialEq)]
struct Curve {
    /// Points of an octave.
    dense: usize,
    points: Vec<f32>,
}

impl Curve {
    /// Beyond its ends it goes on as it ended.
    fn at(&self, hz: f32) -> f32 {
        let x = (hz / FROM as f32).log2() * self.dense as f32;
        let last = self.points.len() - 1;
        // Also for what is no number.
        let x = if x > 0.0 { x.min(last as f32) } else { 0.0 };
        let i = (x as usize).min(last - 1);
        self.points[i] + (self.points[i + 1] - self.points[i]) * (x - i as f32)
    }
}

fn places(dense: usize) -> impl Iterator<Item = f64> {
    (0..=OCTAVES * dense).map(move |i| FROM * 2f64.powf(i as f64 / dense as f64))
}

/// The box of an instrument.
#[derive(Clone, Debug, PartialEq)]
pub struct BoxView {
    heard: Curve,
    /// Where it breathes, in Hz: the lowest note of the air in it. All that is made of wood goes up and down
    /// with it as Size is turned.
    pub breath: f32,
}

/// Points of an octave, and how many to either side are heard as one.
const FINE: usize = 16;
const BLUR: usize = 1;
/// Octaves from the lowest in which a box can breathe.
const DEEP: usize = 4;
/// Frames in a second, and how many of them the box may ring: the longest it can is 40 dB down by then.
const RATE: f64 = 8_000.0;
const RINGS: usize = 3_300;
/// In newtons: far over what the box takes for silence.
const PUSH: f32 = 1_000.0;

impl BoxView {
    /// None: it has no box, or the pickup that is chosen does not hear it. Takes a few milliseconds: make one
    /// when Size, Wood or Air has moved, and not for every picture.
    pub fn new(kind: Kind, values: &Values) -> Option<Self> {
        static USUAL: [OnceLock<f32>; 2] = [const { OnceLock::new() }; 2];
        let setup = Setup::new(kind, values);
        let (mut body, usual) = match kind {
            Kind::Upright => (Body::upright(RATE), &USUAL[0]),
            Kind::Roots if is_hollow(kind, setup.select) => (Body::hollow(RATE), &USUAL[1]),
            _ => return None,
        };
        // From right in front of it: farther away there are echoes off the floor, which are not of the box.
        let near = BodySettings { distance: 0.0, ..setup.body };
        let own = ring(&mut body, &near, OCTAVES);
        // Only the breath changes with Air: where the difference is the greatest.
        let other = ring(&mut body, &BodySettings { air: if near.air > 0.5 { 0.0 } else { 1.0 }, ..near }, DEEP);
        let moved = own.iter().zip(&other).map(|(a, b)| (a[0] - b[0]).hypot(a[1] - b[1]));
        let breath = moved.zip(places(FINE)).fold((0.0, FROM), |most, (by, hz)| if by > most.0 { (by, hz) } else { most }).1;
        let mut points = levels(&own);
        let usual = usual.get_or_init(|| {
            let middle = BodySettings { size: 0.5, wood: 0.5, air: 0.5, distance: 0.0, near: 0.0 };
            levels(&ring(&mut body, &middle, OCTAVES)).into_iter().fold(0.0, f32::max)
        });
        points.iter_mut().for_each(|x| *x /= usual);
        Some(Self { heard: Curve { dense: FINE, points }, breath: breath as f32 })
    }

    /// How loud it makes this frequency, against the loudest one of the box with Size, Wood and Air in the
    /// middle: that one is 1. About a sixth of an octave is heard as one, or the peaks would be too thin to be seen.
    pub fn at(&self, hz: f32) -> f32 {
        self.heard.at(hz)
    }
}

fn levels(of: &[[f64; 2]]) -> Vec<f32> {
    let power: Vec<f64> = of.iter().map(|z| z[0] * z[0] + z[1] * z[1]).collect();
    let near = |i: usize| &power[i.max(BLUR) - BLUR..(i + BLUR + 1).min(power.len())];
    (0..power.len()).map(near).map(|near| (near.iter().sum::<f64>() / near.len() as f64).sqrt() as f32).collect()
}

/// What one push on the bridge comes to in front of the box, for every place of so many octaves of a curve:
/// a part in step with the push and one beside it.
fn ring(body: &mut Body, settings: &BodySettings, octaves: usize) -> Vec<[f64; 2]> {
    body.set(settings);
    body.reset();
    // Not quite nothing after it: resonances that die away to the smallest numbers there are cost ten times.
    let mut push = vec![1e-15; RINGS];
    push[0] = PUSH;
    let [mut left, mut right, mut under] = [0; 3].map(|_| vec![0.0f32; RINGS]);
    body.process(&push, &mut left, &mut right, &mut under);
    // One resonator for each place, all of them one frame after the other (Goertzel).
    let turns: Vec<f64> = places(FINE).take(octaves * FINE + 1).map(|hz| TAU * hz / RATE).collect();
    let twice: Vec<f64> = turns.iter().map(|w| 2.0 * w.cos()).collect();
    let (mut a, mut b) = (vec![0.0f64; turns.len()], vec![0.0f64; turns.len()]);
    for (l, r) in left.iter().zip(&right) {
        let x = 0.5 * (f64::from(*l) + f64::from(*r));
        for ((a, b), k) in a.iter_mut().zip(b.iter_mut()).zip(&twice) {
            (*a, *b) = (x + k * *a - *b, *a);
        }
    }
    a.iter().zip(&b).zip(&turns).map(|((a, b), w)| [a - b * w.cos(), b * w.sin()]).collect()
}

/// What Weight does when it is all the way up, by the pitch of a note. Turned down it does as much less of
/// both.
#[derive(Clone, Debug, PartialEq)]
pub struct WeightView {
    lift: Curve,
    under: Curve,
    /// So much of a note its fundamental has to be, against its peak: it is filled up to there if it is less.
    /// One that is all but gone does not get that far, as only so much of it can be made.
    pub full: f32,
}

/// Points of an octave, and how many octaves: over them nothing changes any more.
const COARSE: usize = 12;
const LOW: usize = 4;
/// Of a note that has lost some of its fundamental: how much is left, and how much is above it.
const LOST: (f64, f64) = (0.4, 0.6);

/// It is the same for every sound: made on first use, in some 10 ms, and never again.
pub fn weight() -> &'static WeightView {
    static VIEW: OnceLock<WeightView> = OnceLock::new();
    VIEW.get_or_init(|| {
        let all = || places(COARSE).take(LOW * COARSE + 1);
        // The lowest is filled up all the way, as it needs that the most.
        let mut lift: Vec<f32> = all().map(|hz| weighed(hz, 1.0, LOST).0 as f32).collect();
        let (full, left) = (lift[0], LOST.0 as f32);
        lift.iter_mut().for_each(|x| *x = ((*x - left) / (full - left)).clamp(0.0, 1.0));
        let under = all().map(|hz| weighed(hz, 1.0, (1.0, 0.0)).1 as f32).collect();
        WeightView { lift: Curve { dense: COARSE, points: lift }, under: Curve { dense: COARSE, points: under }, full }
    })
}

impl WeightView {
    /// How much of what a fundamental of this frequency lacks is made up for, 0..=1.
    pub fn lift(&self, hz: f32) -> f32 {
        self.lift.at(hz)
    }
    /// How loud the octave under a note of this pitch is, against the note's fundamental, 0..=1.
    pub fn under(&self, hz: f32) -> f32 {
        self.under.at(hz)
    }
}

/// A steady note of a fundamental and something above it, after Weight: its fundamental, and the octave
/// under that. Of a note with a peak of 1.
fn weighed(hz: f64, amount: f32, (own, above): (f64, f64)) -> (f64, f64) {
    // Whole frames in a cycle, and an even number: then nothing else gets into what is measured.
    let cycle = 2 * (4_000.0 / hz).ceil().max(16.0) as usize;
    let rate = hz * cycle as f64;
    let turn = |i: usize, times: f64| (TAU * times * i as f64 / cycle as f64).sin_cos();
    let (settles, listens) = (((0.3 * rate) as usize / cycle).max(8) * cycle, 4 * cycle);
    // Well under what the effect holds back.
    const QUIET: f64 = 0.25;
    let once: Vec<f32> = (0..cycle).map(|i| (QUIET * (own * turn(i, 1.0).0 + above * turn(i, 6.0).0)) as f32).collect();
    let mut left: Vec<f32> = once.iter().copied().cycle().take(settles + listens).collect();
    let mut right = left.clone();
    let mut weight = Weight::new(rate);
    weight.set(&WeightSettings { amount, pitch: hz as f32 });
    weight.process(&mut left, &mut right);
    let level = |times: f64| {
        let (mut a, mut b) = (0.0, 0.0);
        for (i, x) in left.iter().enumerate().skip(settles) {
            let (sin, cos) = turn(i, times);
            (a, b) = (a + f64::from(*x) * sin, b + f64::from(*x) * cos);
        }
        2.0 * a.hypot(b) / (listens as f64 * QUIET)
    };
    (level(1.0), level(0.5))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::patch::Patch;

    fn view(kind: Kind, values: &[(&str, f32)]) -> BoxView {
        BoxView::new(kind, &values.iter().fold(Patch::init(kind), |p, (key, v)| p.with(key, *v)).values).unwrap()
    }
    const MIDDLE: [(&str, f32); 4] = [("body_size", 0.5), ("body_wood", 0.5), ("body_air", 0.5), ("body_near", 0.0)];

    /// How loud a tone on the bridge is in front of a box, at the rate of a song.
    fn hum(settings: &BodySettings, hz: f64) -> f64 {
        const SR: f64 = 48_000.0;
        let tone: Vec<f32> = (0..48_000).map(|i| (TAU * hz * f64::from(i) / SR).sin() as f32).collect();
        let [mut l, mut r, mut under] = [0; 3].map(|_| vec![0.0f32; tone.len()]);
        let mut body = Body::upright(SR);
        body.set(settings);
        body.process(&tone, &mut l, &mut r, &mut under);
        l[24_000..].iter().zip(&r[24_000..]).map(|(l, r)| f64::from(0.5 * (l + r)).powi(2)).sum::<f64>().sqrt()
    }

    #[test]
    fn the_box_is_drawn_as_it_sounds() {
        for (size, wood, air) in [(0.5f32, 0.5f32, 0.5f32), (0.2, 0.9, 0.1), (0.9, 0.3, 0.8)] {
            let view = view(Kind::Upright, &[("body_size", size), ("body_wood", wood), ("body_air", air), ("body_near", 0.0)]);
            let settings = BodySettings { size: size.into(), wood: wood.into(), air: air.into(), distance: 0.0, near: 0.0 };
            // A few tones beside each other, as a sixth of an octave is one here.
            let heard = |hz: f64| (-4..=4).map(|i| hum(&settings, hz * 2f64.powf(f64::from(i) / 48.0)).powi(2)).sum::<f64>().sqrt();
            let places = [45.0, 62.0, 80.0, 110.0, 160.0, 350.0, 700.0, 1200.0];
            let off = places.map(|hz| 20.0 * (f64::from(view.at(hz as f32)) / heard(hz)).log10());
            let (least, most) = off.iter().fold((f64::MAX, f64::MIN), |m, x| (m.0.min(*x), m.1.max(*x)));
            assert!(most - least < 2.5, "size {size} wood {wood} air {air}: {off:.1?} dB");
        }
    }

    #[test]
    fn a_bigger_box_breathes_deeper_and_more_air_louder() {
        let with = |key: &str, v: f32| view(Kind::Upright, &[&MIDDLE[..], &[(key, v)]].concat());
        let usual = view(Kind::Upright, &MIDDLE);
        let [small, big] = [0.0, 1.0].map(|v| with("body_size", v).breath);
        assert!(big < 0.9 * usual.breath && usual.breath < 0.9 * small, "{big} {} {small}", usual.breath);
        let [still, breathing] = [0.0, 1.0].map(|v| with("body_air", v));
        assert!(breathing.at(usual.breath) > 1.5 * still.at(usual.breath));
        assert!((breathing.breath / still.breath - 1.0).abs() < 0.05, "{} {}", breathing.breath, still.breath);
        for usual in [usual, view(Kind::Roots, &[("pickup_select", 4.0)])] {
            let most = (0..4000).map(|i| usual.at(20.0 + 0.6 * i as f32)).fold(0.0, f32::max);
            assert!((0.98..=1.0).contains(&most), "{most}");
            for odd in [f32::NAN, f32::INFINITY, -5.0, 0.0, 1e30] {
                assert!(usual.at(odd).is_finite());
            }
        }
        // A plank has none, and neither has a bass whose pickup does not hear it.
        for kind in [Kind::Offbeat, Kind::Wacka, Kind::Roots] {
            assert_eq!(BoxView::new(kind, &Patch::init(kind).with("pickup_select", 0.0).values), None, "{kind:?}");
        }
    }

    #[test]
    fn weight_is_drawn_as_it_works() {
        let view = weight();
        let sine = (1.0, 0.0);
        for hz in [24.0, 41.2, 58.0, 71.0, 87.3, 123.0, 150.0, 185.0, 240.0, 300.0, 500.0, 1500.0] {
            let [half, full] = [0.5, 1.0].map(|amount| weighed(hz, amount, sine));
            let shown = f64::from(view.under(hz as f32));
            assert!((shown - full.1).abs() < 0.01, "{hz}: {shown} for {}", full.1);
            assert!((0.5 * shown - half.1).abs() < 0.01, "{hz} half way up: {}", half.1);
            assert!((full.0 - 1.0).abs() < 0.01, "a healthy fundamental stays as it is");
            let lacks = f64::from(view.full) - LOST.0;
            let [half, full] = [0.5, 1.0].map(|amount| (weighed(hz, amount, LOST).0 - LOST.0) / lacks);
            let shown = f64::from(view.lift(hz as f32));
            assert!((shown - full).abs() < 0.02 && (0.5 * shown - half).abs() < 0.02, "{hz}: {shown} for {full} and {half}");
        }
        assert!(view.lift(40.0) > 0.99 && view.lift(400.0) < 0.01 && view.under(30.0) < 0.01 && view.full < 1.0);
        for odd in [f32::NAN, f32::INFINITY, -5.0, 0.0, 1e30] {
            assert!((0.0..=1.0).contains(&view.lift(odd)) && (0.0..=1.0).contains(&view.under(odd)));
        }
    }
}
