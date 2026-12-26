//! Where one thing ends on a string and the next begins: hands that come down, go, land and leave while it
//! sounds. All of that has a sound, but none that starts with a tick of the model's own.

use string_model::analysis::*;
use string_model::*;

const RATE: f64 = 48_000.0;
/// Samples in a millisecond.
const MS: usize = 48;

struct Case {
    name: &'static str,
    spec: StringSpec,
    support: &'static Support,
    tip: Tip,
    place: f64,
}

fn cases() -> [Case; 6] {
    let case = |name, spec, support, tip, place| Case { name, spec, support, tip: Tip { vary: 0.0, ..tip }, place };
    let finger = Tip::hardness(0.385);
    [
        case("guitar", StringSpec::for_guitar(0, 2), &Support::SOLID_GUITAR, Tip::PICK, 0.13),
        case("low guitar", StringSpec::for_guitar(1, 0), &Support::SOLID_GUITAR, Tip::PICK, 0.13),
        case("flat bass", StringSpec::for_bass(0, 0), &Support::SOLID_BASS, Tip::THUMB, 0.2),
        case("nickel bass", StringSpec::for_bass(1, 1), &Support::SOLID_BASS, Tip::FINGERTIP, 0.16),
        case("steel upright", StringSpec::for_upright(0, 0), &Support::UPRIGHT, finger, 0.227),
        case("gut upright", StringSpec::for_upright(1, 1), &Support::UPRIGHT, finger, 0.227),
    ]
}

/// A string and all that was heard of it.
struct Take<'a> {
    case: &'a Case,
    rig: Rig,
    sound: Vec<f32>,
}

impl<'a> Take<'a> {
    fn new(case: &'a Case, noise: f64, stop: f64) -> Self {
        let mut rig = Rig::new(&[case.spec], case.support, RATE);
        rig.string(0).set(&StringSettings { noise, growl: 0.3, ..Default::default() });
        rig.string(0).stop(stop);
        Self { case, rig, sound: vec![] }
    }
    fn s(&mut self) -> &mut StringVoice {
        self.rig.string(0)
    }
    fn pluck(&mut self, strength: f64) {
        let c = self.case;
        self.s().pluck(&Pluck { place: c.place, strength, angle: 0.2, tip: c.tip, ring_on: 0.12 });
    }
    fn go(&mut self, ms: usize) {
        let (mut a, mut b) = (vec![0.0; ms * MS], vec![0.0; ms * MS]);
        self.rig.process(&mut a, &mut b);
        self.sound.extend(if self.case.name.contains("upright") { b } else { a });
    }
}

/// Only what is between 1.5 and 8 kHz. Not in blocks: a window would hide what happens at its edge.
fn highs_of(x: &[f32]) -> Vec<f64> {
    let mut y: Vec<f64> = x.iter().map(|v| f64::from(*v)).collect();
    for (hz, q, above) in [(1500.0, 0.541, true), (1500.0, 1.307, true), (8000.0, 0.707, false)] {
        let (sin, cos) = (std::f64::consts::TAU * hz / RATE).sin_cos();
        let (a, side) = (sin / (2.0 * q), if above { -1.0 } else { 1.0 });
        let edge = 0.5 * (1.0 - side * cos);
        let (mut x1, mut x2, mut y1, mut y2) = (0.0, 0.0, 0.0, 0.0);
        for v in &mut y {
            let out = (edge * (*v + side * 2.0 * x1 + x2) + 2.0 * cos * y1 - (1.0 - a) * y2) / (1.0 + a);
            (x2, x1, y2, y1) = (x1, *v, y1, out);
            *v = out;
        }
    }
    y
}

fn energy(x: &[f64], from: usize, ms: usize) -> f64 {
    x[from..from + ms * MS].iter().map(|v| v * v).sum()
}

fn in_db(x: f64, against: f64) -> f64 {
    0.5 * to_db(x.max(1e-20 * against) / against)
}

/// Highs in the first 10 ms of a normal pluck: what everything else here is held against.
fn of_a_pluck(case: &Case, noise: f64) -> f64 {
    let mut t = Take::new(case, noise, 3.0);
    t.pluck(0.5);
    t.go(20);
    energy(&highs_of(&t.sound), 0, 10)
}

#[test]
fn a_hand_that_comes_down_on_a_string_does_not_click_and_is_not_late() {
    // How long it took to -40 dB when it still came down with a click (ms), at 0.03, 0.1 and 0.3 s.
    let took = [
        [30.7, 101.3, 289.7],
        [32.0, 101.7, 284.0],
        [50.0, 104.7, 293.3],
        [37.7, 104.0, 296.7],
        [63.3, 112.0, 266.0],
        [41.3, 100.7, 239.7],
    ];
    for (case, took) in cases().iter().zip(took) {
        let noise = if case.name.contains("bass") { 0.16 } else { 0.4 };
        let own = of_a_pluck(case, noise);
        for (damp, took) in [0.03, 0.1, 0.3].into_iter().zip(took) {
            let (mut worst, mut late) = (f64::MIN, 0.0);
            for stop in [0.0, 3.0, 7.0] {
                let play = |damp: Option<f64>| {
                    let mut t = Take::new(case, noise, stop);
                    t.pluck(0.5);
                    t.go(250);
                    t.s().damp(damp);
                    t.go(450);
                    t.sound
                };
                let (damped, free) = (play(Some(damp)), highs_of(&play(None)));
                let highs = highs_of(&damped);
                for at in (250..310).step_by(2) {
                    worst = worst.max(in_db(energy(&highs, at * MS, 10) - energy(&free, at * MS, 10), own));
                }
                // Without the slow thud of the hand itself.
                let mut thin: Vec<f64> = damped.iter().map(|v| f64::from(*v)).collect();
                let q = (-std::f64::consts::TAU * 35.0 / RATE).exp();
                for _ in 0..2 {
                    let (mut last, mut y) = (0.0, 0.0);
                    for v in &mut thin {
                        y = q * (y + *v - last);
                        last = *v;
                        *v = y;
                    }
                }
                let start = energy(&thin, 230 * MS, 20);
                late += (0..430).find(|ms| energy(&thin, (250 + ms) * MS, 20) < 1e-4 * start).unwrap_or(430) as f64 / 3.0;
            }
            println!("{} at {damp} s: {worst:+.0} dB against a pluck, -40 dB after {late:.1} ms ({took})", case.name);
            assert!(worst < -20.0, "{} at {damp} s: a click {worst:+.1} dB against the start of a pluck", case.name);
            assert!((late / took - 1.0).abs() < 0.1, "{} at {damp} s: -40 dB after {late:.1} ms, not {took}", case.name);
        }
    }
}

/// The most that `act` has in its first `ms` beyond what it has on a string at rest and what the old note
/// has without it, against the start of a normal pluck, on a string that was not damped at all and on one
/// that is still being damped.
fn beyond(case: &Case, from: f64, ms: usize, act: &dyn Fn(&mut Take)) -> [f64; 2] {
    let own = of_a_pluck(case, 0.0);
    let highs = |loud: Option<f64>, damp: Option<f64>, gap: usize, act: Option<&dyn Fn(&mut Take)>| {
        let mut t = Take::new(case, 0.0, from);
        loud.iter().for_each(|v| t.pluck(*v));
        t.go(if damp.is_some() { 250 } else { 60 });
        t.s().damp(damp);
        t.go(gap);
        t.s().damp(None);
        let at = t.sound.len();
        act.iter().for_each(|f| f(&mut t));
        t.go(ms + 5);
        // The filter's own delay is about 4 samples.
        energy(&highs_of(&t.sound), at - 4, ms)
    };
    let first = highs(None, None, 5, Some(act));
    let most = |damps: &[Option<f64>], gaps: &[usize]| {
        let all = damps.iter().flat_map(|d| gaps.iter().flat_map(move |g| [0.9, 0.5].map(|loud| (*d, *g, loud))));
        let more = all.map(|(d, g, loud)| highs(Some(loud), d, g, Some(act)) - highs(Some(loud), d, g, None) - first);
        in_db(more.fold(0.0, f64::max), own)
    };
    [most(&[None], &[9, 20, 50, 100, 300]), most(&[Some(0.03), Some(0.1), Some(0.3)], &[5, 20, 50])]
}

#[test]
fn a_stroke_on_a_string_that_still_sounds_does_not_tick() {
    // It ticked from -14 (guitars) to +14 dB (flats) when the old note was cut within 2 ms.
    let most = [-16.0, -14.0, -3.0, -12.0, -17.0, -22.0];
    for (case, most) in cases().iter().zip(most) {
        // On the same fret, on one above and on one below, where the old note goes on as the new one does.
        let same = beyond(case, 3.0, 5, &|t| t.pluck(0.25));
        let up = beyond(case, 3.0, 5, &|t| {
            t.s().stop(8.0);
            t.pluck(0.25);
        });
        let down = beyond(case, 7.0, 5, &|t| {
            t.s().stop(2.0);
            t.pluck(0.25);
        });
        let worst = [same, up, down].concat().into_iter().fold(f64::MIN, f64::max);
        println!("{}: ringing and damped {same:.1?}, up {up:.1?}, down {down:.1?} dB against the start of a pluck", case.name);
        assert!(worst < most, "{}: a tick {worst:+.1} dB against the start of a pluck", case.name);
    }
}

#[test]
fn a_finger_lands_on_a_string_that_sounds_and_leaves_it_in_its_own_time() {
    // A finger on a dark string is louder up there than its pluck; with clicks of the model's own it was up
    // to 25 dB more.
    let most = [0.0, -4.0, 18.0, 13.0, 10.0, 6.0];
    for (case, most) in cases().iter().zip(most) {
        let hammer = beyond(case, 3.0, 15, &|t| t.s().hammer(7.0, 0.5));
        let pull = beyond(case, 7.0, 15, &|t| t.s().pull(3.0, 0.5));
        let down = beyond(case, 3.0, 15, &|t| t.s().stop(8.0));
        let up = beyond(case, 7.0, 15, &|t| t.s().stop(2.0));
        let worst = [hammer, pull, down, up].concat().into_iter().fold(f64::MIN, f64::max);
        println!("{}: hammer {hammer:.1?}, pull {pull:.1?}, laid down {down:.1?}, lifted {up:.1?} dB", case.name);
        assert!(worst < most, "{}: a tick {worst:+.1} dB against the start of a pluck", case.name);
    }
}
