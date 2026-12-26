//! Tests that need to see inside.

use crate::bridge::Support;
use crate::pair::Pair;
use crate::spec::{StringSettings, StringSpec};
use crate::string::StringVoice;
use crate::{Bow, Pluck, Strike, Tip, Touch};

const RATE: f64 = 96_000.0;

impl StringVoice {
    /// Energy of both waves between bridge and stop, in units of resistance times rate.
    pub(crate) fn energy_now(&self) -> f64 {
        let near = self.reach.0[0] as usize;
        let mut e = (self.waves.inc(0) - self.was_in).squared().sum();
        for k in 1..near {
            e += (self.waves.out(k + 1) - self.waves.out(k) - self.held_at(k)).squared().sum();
        }
        for k in 0..self.far - 1 {
            e += (self.waves.inc(k + 1) - self.waves.inc(k) + self.held_at(k + 1)).squared().sum();
        }
        e
    }
    /// One sample on a bridge that does not move; the pull on it across the board in newtons.
    pub(crate) fn sample_alone(&mut self) -> f64 {
        let step = self.arrive();
        let f = self.heard_pull(step).0[1];
        self.step(Pair::ZERO);
        f * self.resistance * self.rate
    }
}

/// Milliseconds until the bowed string slips once a period and goes on doing so.
fn speaks_after(string: usize, stop: f64, bow: &Bow) -> Option<f64> {
    let mut s = StringVoice::new(&StringSpec::for_upright(0, string), &Support::UPRIGHT, RATE, 1);
    s.stop(stop);
    s.bow(Some(*bow));
    let hz = s.hz();
    let (mut slips, mut was) = (vec![], false);
    for i in 0..(0.6 * RATE) as usize {
        s.sample_alone();
        if s.hair.slipping() && !was {
            slips.push(i as f64 / RATE * hz);
        }
        was = s.hair.slipping();
    }
    let good = |w: &[f64]| w.windows(2).all(|p| (p[1] - p[0] - 1.0).abs() < 0.12);
    let first = slips.windows(9).find(|w| good(w)).map(|w| w[0] / hz * 1000.0);
    first.filter(|_| slips.len() > 9 && good(&slips[slips.len() - 8..]))
}

#[test]
fn a_bowed_string_speaks_within_a_seventh_of_a_second_from_the_low_e_up() {
    for (string, stop) in [(0, 0.0), (0, 5.0), (1, 0.0), (2, 4.0), (3, 0.0), (3, 12.0)] {
        for press in [0.35, 0.5, 0.8] {
            let bow = Bow { place: 0.11 * 2f64.powf(-stop / 12.0), speed: 0.25, press, hiss: 0.3 };
            let ms = speaks_after(string, stop, &bow);
            println!("string {string} stop {stop} press {press}: {ms:.0?} ms");
            assert!(ms.is_some_and(|ms| ms < 150.0), "string {string} stop {stop} press {press}: {ms:?} ms");
        }
    }
}

/// A string alone, on a bridge that does not move.
fn alone(spec: &StringSpec, rate: f64) -> StringVoice {
    StringVoice::new(spec, &Support::UPRIGHT, rate, 1)
}

#[test]
fn nothing_but_the_player_adds_energy_whatever_it_touches() {
    let mut most = 0.0f64;
    let dug = [(0.5, 1.3, 0.0, false), (1.0, 1.5, 3.0, false), (0.9, 0.4, 7.0, false), (1.0, -1.2, 5.0, false)];
    let usual = [(1.0, 0.25, 0.0, false), (0.75, 0.1, 9.0, false), (1.0, 0.1, 5.0, true), (0.35, 0.1, 12.0, true)];
    for (growl, angle, stop, fretless) in dug.into_iter().chain(usual) {
        for spec in [StringSpec::for_upright(1, 0), StringSpec::for_bass(3, 1), StringSpec::for_guitar(0, 5)] {
            let mut s = alone(&spec, RATE);
            s.set(&StringSettings { growl, fretless, noise: 0.0, sustain: 1.0, bright: 1.0 });
            s.stop(stop);
            s.touch(0, Touch::palm(0.15));
            s.pluck(&Pluck { place: 0.2, strength: 1.0, angle, tip: Tip::PICK, ring_on: 0.0 });
            while s.finger.on {
                s.sample_alone();
            }
            // Energy a contact spring holds comes back; averaged over a few periods it cannot rise.
            let period = (RATE / s.hz()) as usize;
            let mean = |s: &mut StringVoice| {
                let mut e = 0.0;
                for i in 0..4 * period {
                    s.sample_alone();
                    if i % 16 == 0 {
                        e += s.energy_now();
                    }
                }
                e
            };
            let mut last = mean(&mut s);
            for _ in 0..12 {
                let e = mean(&mut s);
                most = most.max(e / last);
                assert!(e <= last * 1.02, "growl {growl}, angle {angle}, fretless {fretless}: energy rose {}", e / last);
                last = e;
            }
        }
    }
    println!("largest ratio of energy between spans: {most:.4}");
}

#[test]
fn a_rattle_ends_while_the_note_goes_on() {
    let (upright, bass) = (StringSpec::for_upright, StringSpec::for_bass);
    for (i, spec) in [upright(0, 0), upright(1, 1), bass(0, 0), bass(1, 1)].iter().enumerate() {
        for (stop, fretless) in [(0.0, false), (5.0, false), (5.0, true), (12.0, true)] {
            let mut s = alone(spec, RATE);
            s.set(&StringSettings { growl: 1.0, fretless, ..Default::default() });
            s.stop(stop);
            s.pluck(&Pluck { place: 0.2, strength: 0.8, angle: 0.15, tip: Tip::FINGERTIP, ring_on: 0.0 });
            let mut last = 0.0;
            for n in 0..(8.0 * RATE) as usize {
                s.sample_alone();
                if s.board.touching() {
                    last = n as f64 / RATE;
                }
            }
            println!("string {i}, stop {stop}, fretless {fretless}: the board is left alone after {last:.2} s");
            assert!(last > 0.02 && last < 1.0, "string {i}, stop {stop}, fretless {fretless}: {last} s");
        }
    }
}

/// A stroke that is the same each time.
const SAME: Pluck = Pluck { place: 0.15, strength: 0.6, angle: 0.2, tip: Tip { vary: 0.0, ..Tip::FINGERTIP }, ring_on: 0.0 };

fn quiet_hands(spec: &StringSpec) -> StringVoice {
    let mut s = alone(spec, RATE);
    s.set(&StringSettings { noise: 0.0, ..Default::default() });
    s
}
fn all_strings() -> Vec<(String, StringSpec)> {
    let mut all = vec![];
    for (name, kinds, strings) in [("upright", 3, 4), ("bass", 4, 4), ("guitar", 3, 6)] {
        for (kind, string) in (0..kinds).flat_map(|k| (0..strings).map(move |s| (k, s))) {
            let spec = match name {
                "upright" => StringSpec::for_upright(kind, string),
                "bass" => StringSpec::for_bass(kind, string),
                _ => StringSpec::for_guitar(kind, string),
            };
            all.push((format!("{name} {kind}, string {string}"), spec));
        }
    }
    all
}

#[test]
fn a_hand_that_comes_off_while_the_string_falls_asleep_is_gone_for_good() {
    let level = |x: &[f64]| 10.0 * (x.iter().map(|v| v * v).sum::<f64>() / x.len() as f64).log10();
    // The first tenth of a second, and one half a second later.
    let note = |s: &mut StringVoice| {
        s.touch(0, Touch::NONE);
        s.pluck(&SAME);
        let x: Vec<f64> = (0..57_600).map(|_| s.sample_alone()).collect();
        [level(&x[..9600]), level(&x[48_000..])]
    };
    let mut bad = vec![];
    let strings = [("guitar", StringSpec::for_guitar(0, 2)), ("bass", StringSpec::for_bass(0, 0)), ("upright", StringSpec::for_upright(1, 0))];
    for (name, spec) in strings {
        let first = note(&mut quiet_hands(&spec));
        for hand in [Touch::NONE, Touch::palm(0.5)] {
            let start = || {
                let mut s = quiet_hands(&spec);
                s.touch(0, hand);
                s.pluck(&SAME);
                s.damp(Some(0.05));
                s
            };
            let mut s = start();
            let sleeps = (0..).take_while(|_| { s.sample_alone(); s.awake }).count();
            for before in [0, 1, 40, 100, 250, 600, 1200, 2400] {
                for wait in [0, 100, 300, 700, 1500, 3000, 4800] {
                    let mut s = start();
                    for _ in 0..sleeps + 1 - before {
                        s.sample_alone();
                    }
                    s.damp(None);
                    for _ in 0..wait {
                        if s.awake {
                            s.sample_alone();
                        }
                    }
                    let slept = !s.awake;
                    let off = note(&mut s).iter().zip(&first).map(|(a, b)| (a - b).abs()).fold(0.0, f64::max);
                    if off > 0.5 {
                        let when = format!("hand off {before} samples before it sleeps, plucked {wait} later");
                        bad.push(format!("{name}, touch {}, {when}, asleep {slept}: off by {off:.1} dB", hand.weight));
                    }
                }
            }
        }
    }
    assert!(bad.is_empty(), "{} are not like a first note:\n{}", bad.len(), bad.join("\n"));
}

#[test]
fn a_string_that_slept_under_a_hand_begins_like_one_that_never_did() {
    type Stroke = (&'static str, fn(&mut StringVoice));
    let strokes: [Stroke; 4] = [
        ("pluck", |s| s.pluck(&SAME)),
        ("strike", |s| s.strike(&Strike { place: 0.1, strength: 0.6, hard: 0.5 })),
        ("hammer", |s| s.hammer(5.0, 0.7)),
        ("bow", |s| s.bow(Some(Bow { place: 0.1, speed: 0.25, press: 0.5, hiss: 0.0 }))),
    ];
    let mut bad = vec![];
    for (name, spec) in all_strings() {
        for (what, stroke) in strokes {
            let play = |s: &mut StringVoice| {
                stroke(s);
                (0..9600).map(|_| s.sample_alone()).collect::<Vec<_>>()
            };
            let first = play(&mut quiet_hands(&spec));
            for hand in [Touch::NONE, Touch::fingers(0.35, 0.9)] {
                let mut s = quiet_hands(&spec);
                s.touch(0, hand);
                s.pluck(&SAME);
                s.damp(Some(0.05));
                while s.awake {
                    s.sample_alone();
                }
                s.damp(None);
                s.touch(0, Touch::NONE);
                let again = play(&mut s);
                let off = first.iter().zip(&again).map(|(a, b)| (a - b).abs()).fold(0.0, f64::max);
                if off > 0.0 {
                    let most = first.iter().fold(0.0f64, |m, v| m.max(v.abs()));
                    bad.push(format!("{name}, {what}, hand {}: off by {:.1e}", hand.weight, off / most));
                }
            }
        }
    }
    assert!(bad.is_empty(), "{} do not begin as new:\n{}", bad.len(), bad.join("\n"));
}
