//! The clean player: breath instead of hiss, a saxophone that opens up, and one more of each size.

mod common;
use common::*;
use horns_engine::horn::hz;
use horns_engine::measure::{band, cents, db, off_harmonic, partials, pitch, powers, rms};
use horns_engine::render::{render, RenderNote};
use horns_engine::Patch;

/// Velocities as a tracker writes them.
const SOFT: f32 = 0x28 as f32 / 127.0;
const HALF: f32 = 0x40 as f32 / 127.0;
const LOUD: f32 = 1.0;
/// A key in the middle of each.
const KEYS: [u8; 5] = [60, 48, 48, 60, 43];

/// Does `check` for each of the five, each on a thread of its own.
fn each(check: impl Fn(usize) -> Vec<String> + Sync) {
    let check = &check;
    let wrong: Vec<String> = std::thread::scope(|scope| {
        let all: Vec<_> = (0..CLEAN.len()).map(|n| scope.spawn(move || check(n))).collect();
        all.into_iter().flat_map(|t| t.join().unwrap()).collect()
    });
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// Middle of the spectrum by power, in Hz.
fn middle(x: &[f32]) -> f64 {
    let (p, step) = powers(x, SR);
    p.iter().enumerate().map(|(i, v)| i as f64 * step * v).sum::<f64>() / p.iter().sum::<f64>()
}

/// The first sounds hiss above 11 kHz before the tone is there, and go on while it is held.
#[test]
fn nothing_hisses_and_nothing_is_heard_before_the_tone() {
    each(|n| {
        let name = CLEAN[n].0;
        let bare = note(&clean(n), KEYS[n], LOUD, 2.0, 1.2);
        let with = note(&clean(n).with("air", 0.35), KEYS[n], LOUD, 2.0, 1.2);
        let breath: Vec<f32> = with.iter().zip(&bare).map(|(a, b)| a - b).collect();
        let held = db(rms(part(&bare, 0.3, 1.0)));
        let speaks = levels(&with, 0.002).iter().position(|l| db(*l) > held - 20.0).unwrap() as f64 * 0.002;
        let before = db(rms(part(&breath, 0.0, speaks))) - held;
        let edges = [88.0f64, 177.0, 354.0, 707.0, 1414.0, 2828.0, 5657.0, 11_314.0, 22_627.0];
        let bands = |x: &[f32]| edges.windows(2).map(|e| band(part(x, 0.0, 1.0), e[0], e[1], SR)).collect::<Vec<_>>();
        let (tone, breath) = (bands(&bare), bands(&breath));
        let most = tone.iter().copied().fold(f64::MIN, f64::max);
        let tone: Vec<f64> = tone.iter().map(|b| b - most).collect();
        let said = format!("{name}: speaks at {:.0} ms, before that breath at {before:.1} dB; breath at 16 kHz {:.1}, tone by bands {tone:.0?}", 1000.0 * speaks, breath[7] - most);
        println!("{said}");
        // The first sounds end at -16 to -25 dB up there: the edge of an endlessly steep wave.
        let fine = before < -30.0 && breath[7] - most < -55.0 && tone[7] < -28.0;
        (!fine).then_some(said).into_iter().collect()
    });
}

#[test]
fn a_still_note_without_breath_is_all_partials() {
    each(|n| {
        let mut wrong = Vec::new();
        for velocity in [SOFT, HALF, LOUD] {
            let x = note(&clean(n), KEYS[n], velocity, 3.0, 2.0);
            let x = part(&x, 0.8, 1.8);
            let f = pitch(x, hz(f64::from(KEYS[n])), SR).unwrap();
            let off = off_harmonic(x, f, SR, 0.0, 24_000.0);
            println!("{} at {velocity:.2}: {off:.1} dB off the partials", CLEAN[n].0);
            if off > -45.0 {
                wrong.push(format!("{} at {velocity:.2}: {off:.1} dB", CLEAN[n].0));
            }
        }
        wrong
    });
}

/// How far the noise of the breath lies under the tone: what is there with it and not without.
#[test]
fn breath_follows_the_tone_and_a_soft_note_is_breathier() {
    each(|n| {
        let noise = |air: f32, velocity: f32| {
            let with = note(&clean(n).with("air", air), KEYS[n], velocity, 3.0, 1.8);
            let bare = note(&clean(n), KEYS[n], velocity, 3.0, 1.8);
            let only: Vec<f32> = with.iter().zip(&bare).map(|(a, b)| a - b).collect();
            let held = |x: &[f32]| db(rms(part(x, 0.5, 1.8)));
            held(&only) - held(&bare)
        };
        let found = [noise(0.35, LOUD), noise(0.35, SOFT), noise(1.0, LOUD)];
        println!("{}: breath {found:.1?} dB", CLEAN[n].0);
        let fine = found.iter().zip([-48.0, -36.0, -36.0]).all(|(a, b)| (a - b).abs() < 2.0);
        (!fine).then(|| format!("{}: {found:.1?}", CLEAN[n].0)).into_iter().collect()
    });
}

#[test]
fn a_saxophone_opens_up_when_it_is_blown_hard() {
    let sound = |patch: &Patch, velocity: f32| note(patch, 48, velocity, 2.0, 1.0);
    let (new, old) = (clean(2), alone(2));
    let mids: Vec<f64> = [0.1, SOFT, 0.45, HALF, 0.65, 0.8, LOUD].iter().map(|v| middle(part(&sound(&new, *v), 0.3, 1.0))).collect();
    println!("tenor on C4: middle of the spectrum {mids:.0?} Hz");
    assert!(mids.windows(2).all(|w| w[1] > w[0]), "{mids:.0?}");
    assert!((400.0..=600.0).contains(&mids[1]) && mids[6] >= 1000.0, "{mids:.0?}");
    let tall = |patch: &Patch| {
        let x = sound(patch, LOUD);
        let p = partials(part(&x, 0.3, 1.0), hz(48.0), SR, 12);
        let all = p.iter().map(|a| a * a).sum::<f64>().sqrt();
        [db(p[3] / all), db(p[7] / all)]
    };
    let (new, old) = (tall(&new), tall(&old));
    println!("fourth and eighth partial {new:.1?} dB, before {old:.1?}");
    assert!(new[0] > old[0] + 15.0 && new[1] > old[1] + 15.0, "{new:.1?} {old:.1?}");
}

/// Every key at medium and full force: in tune, and there in time.
#[test]
fn every_key_is_in_tune_and_speaks_at_once() {
    each(|n| {
        let (name, _, _, low, high) = CLEAN[n];
        // The longest tubes take the longest; a period of the lowest notes is 12 to 15 ms.
        let latest = match name {
            "trombone" => 0.070,
            "baritone" => 0.075,
            _ => 0.060,
        };
        let (mut wrong, mut worst, mut slowest) = (Vec::new(), 0.0f64, 0.0f64);
        for key in low..=high {
            for velocity in [HALF, LOUD] {
                let x = note(&clean(n), key, velocity, 2.0, 0.75);
                let held = part(&x, 0.35, 0.75);
                let f = hz(f64::from(key));
                let off = pitch(held, f, SR).map(|p| cents(f, p));
                let at = there(&x, key, rms(held));
                worst = worst.max(off.map_or(99.0, f64::abs));
                slowest = slowest.max(at);
                if off.is_none_or(|c| c.abs() > 6.0) || at > latest {
                    wrong.push(format!("{name} {key} at {velocity:.2}: {off:.1?} cents, {:.0} ms", 1000.0 * at));
                }
            }
        }
        println!("{name}: {worst:.1} cents at most, there after {:.0} ms at most", 1000.0 * slowest);
        wrong
    });
}

#[test]
fn it_holds_its_pitch_at_other_sample_rates() {
    each(|n| {
        let (name, _, _, low, high) = CLEAN[n];
        let mut wrong = Vec::new();
        for (rate, most) in [(44_100.0, 6.0), (96_000.0, 15.0)] {
            for key in (low..=high).step_by(9) {
                let [x, _] = render(&clean(n), rate, &[RenderNote::new(0.0, 2.0, key, 0.6)], 60.0, 0.6);
                let f = hz(f64::from(key));
                let off = pitch(&x[(0.3 * rate) as usize..], f, rate).map(|p| cents(f, p));
                if off.is_none_or(|c| c.abs() > most) {
                    wrong.push(format!("{name} {key} at {rate}: {off:?}"));
                }
            }
        }
        wrong
    });
}
