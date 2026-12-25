//! Tests that need to see inside.

use crate::bridge::Support;
use crate::pair::Pair;
use crate::spec::StringSpec;
use crate::string::{StringSettings, StringVoice};
use crate::{Bow, Pluck, Tip, Touch};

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
    for (growl, angle, stop) in [(0.5, 1.3, 0.0), (1.0, 1.5, 3.0), (0.9, 0.4, 7.0), (1.0, -1.2, 5.0)] {
        for spec in [StringSpec::for_upright(1, 0), StringSpec::for_bass(3, 1), StringSpec::for_guitar(0, 5)] {
            let mut s = alone(&spec, RATE);
            s.set(&StringSettings { growl, noise: 0.0, sustain: 1.0, bright: 1.0, ..Default::default() });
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
                assert!(e <= last * 1.02, "growl {growl} angle {angle}: energy rose {}", e / last);
                last = e;
            }
        }
    }
    println!("largest ratio of energy between spans: {most:.4}");
}
