//! What the three instruments sound like, against what is known of the real ones.

mod common;
use common::*;
use horns_engine::horn::hz;
use horns_engine::instrument;
use horns_engine::measure::{cents, centroid, db, partials, pitch, rms};
use horns_engine::render::{render, RenderNote};

/// Does `check` for every player, each on a thread of its own.
fn each_player(check: impl Fn(usize) -> Vec<String> + Sync) {
    let check = &check;
    let wrong: Vec<String> = std::thread::scope(|scope| {
        let all: Vec<_> = (0..3).map(|who| scope.spawn(move || check(who))).collect();
        all.into_iter().flat_map(|t| t.join().unwrap()).collect()
    });
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// Breaks when the tuning table, the loop length or the rate correction is wrong. The table was
/// measured at 48 kHz; at 96 kHz the highest notes are a little flat.
#[test]
fn every_note_is_in_tune_at_medium_force_at_any_sample_rate() {
    each_player(|who| {
        let what = instrument::of(who);
        let patch = alone(who);
        let mut wrong = Vec::new();
        for (rate, every, most) in [(44_100.0, 9, 6.0), (SR, 2, 5.0), (96_000.0, 9, 15.0)] {
            for key in (what.low..=what.high).filter(|k| k % every == 0 || *k == what.high) {
                let [x, _] = render(&patch, rate, &[RenderNote::new(0.0, 2.0, key, 0.6)], 60.0, 0.6);
                let found = pitch(&x[(0.3 * rate) as usize..], hz(f64::from(key)), rate);
                let off = found.map(|f| cents(hz(f64::from(key)), f));
                if off.is_none_or(|c| c.abs() > most) {
                    wrong.push(format!("{} {key} at {rate}: {off:?} cents", WHO[who]));
                }
            }
        }
        wrong
    });
}

/// Breaks when a model no longer speaks at some pressure, jumps to another resonance or blows up.
#[test]
fn every_note_speaks_at_every_velocity() {
    each_player(|who| {
        let what = instrument::of(who);
        let patch = alone(who);
        let mut wrong = Vec::new();
        for key in what.low..=what.high {
            for velocity in [0.0, 0.3, 1.0] {
                let x = note(&patch, key, velocity, 2.0, 0.45);
                let level = db(rms(part(&x, 0.25, 0.45)));
                let off = pitch(part(&x, 0.25, 0.45), hz(f64::from(key)), SR).map(|f| cents(hz(f64::from(key)), f));
                if !(-55.0..-5.0).contains(&level) || off.is_none_or(|c| c.abs() > 25.0) {
                    wrong.push(format!("{} {key} at {velocity}: {level:.1} dB, {off:?} cents", WHO[who]));
                }
            }
        }
        wrong
    });
}

/// The radiated spectrum of brass gains partials with the pressure (Fletcher and Tarnopolsky
/// 1999); a saxophone does so less. Breaks when force no longer reaches the model, or the
/// steepening of the wave is gone.
#[test]
fn a_loud_note_is_brighter_than_a_soft_one() {
    for (who, key, least) in [(0, 65, 1.5), (1, 53, 1.5), (2, 55, 1.2)] {
        let at = |velocity: f32| centroid(part(&note(&alone(who), key, velocity, 2.0, 0.7), 0.3, 0.7), hz(f64::from(key)), SR);
        let (soft, middle, loud) = (at(0.1), at(0.5), at(1.0));
        println!("{} centroid {soft:.0} {middle:.0} {loud:.0} Hz", WHO[who]);
        assert!(middle > 1.05 * soft && loud > 1.05 * middle && loud > least * soft, "{}: {soft:.0} {middle:.0} {loud:.0} Hz", WHO[who]);
    }
}

/// The steepening alone, seen above 3 kHz, where only it puts much.
#[test]
fn brass_blares_at_full_force() {
    for (who, key) in [(0, 65), (1, 53)] {
        let f = hz(f64::from(key));
        let patch = alone(who).with(&format!("{}_loud", WHO[who]), 1.0);
        let top = |velocity: f32| {
            let p = partials(part(&note(&patch, key, velocity, 2.0, 0.7), 0.3, 0.7), f, SR, (9000.0 / f) as usize);
            let from = (3000.0 / f) as usize;
            db(p[from..].iter().map(|a| a * a).sum::<f64>().sqrt()) - db(p.iter().map(|a| a * a).sum::<f64>().sqrt())
        };
        let (soft, loud) = (top(0.2), top(1.0));
        println!("{} above 3 kHz: {soft:.1} {loud:.1} dB", WHO[who]);
        assert!(loud > soft + 8.0, "{}: {soft:.1} {loud:.1} dB of the whole", WHO[who]);
    }
}

/// Tongued notes of brass and saxophone are there after some 15 to 80 ms. Breaks when the model
/// takes long to start oscillating or starts like a switch.
#[test]
fn notes_start_as_fast_as_on_the_real_instruments() {
    for (who, keys) in [(0, [58, 65, 72]), (1, [46, 53, 60]), (2, [48, 56, 64])] {
        for key in keys {
            let x = note(&alone(who), key, 0.7, 2.0, 0.6);
            let held = rms(part(&x, 0.3, 0.6));
            let size = (1.0 / hz(f64::from(key))).max(0.004);
            let at = levels(&x, size).iter().position(|l| *l > 0.7 * held).unwrap() as f64 * size;
            println!("{} {key}: {:.0} ms", WHO[who], 1000.0 * at);
            assert!((0.004..0.09).contains(&at), "{} {key}: {:.0} ms", WHO[who], 1000.0 * at);
        }
    }
}

/// Breaks when the mutes are not in the way of the sound.
#[test]
fn mutes_change_the_colour_the_way_they_should() {
    let key = 65;
    let f = hz(f64::from(key));
    let band = |mute: &str, hand: f32, from: f64, to: f64| {
        let patch = alone(0).pick("trumpet_mute", mute).with("hand", hand);
        let p = partials(part(&note(&patch, key, 0.8, 2.0, 0.7), 0.3, 0.7), f, SR, (10_000.0 / f) as usize);
        let power = |a: f64, b: f64| p.iter().enumerate().filter(|(i, _)| (a..b).contains(&((i + 1) as f64 * f))).map(|(_, v)| v * v).sum::<f64>();
        10.0 * (power(from, to) / power(0.0, 1e9)).log10()
    };
    let lows = |mute| band(mute, 0.35, 0.0, 700.0);
    let highs = |mute| band(mute, 0.35, 2500.0, 1e9);
    assert!(lows("Straight") < lows("Open") - 5.0, "{} {}", lows("Straight"), lows("Open"));
    assert!(highs("Straight") > highs("Open") + 3.0, "{} {}", highs("Straight"), highs("Open"));
    assert!(highs("Cup") < highs("Open") - 6.0, "{} {}", highs("Cup"), highs("Open"));
    let (shut, open) = (band("Hand", 0.0, 1200.0, 1e9), band("Hand", 1.0, 1200.0, 1e9));
    assert!(open > shut + 12.0, "the hand opens: {shut} {open}");
}

/// Breaks when the noise gets louder than breath is.
#[test]
fn breath_is_heard_but_only_just() {
    each_player(|who| {
        let key = [65, 53, 55][who];
        let f = hz(f64::from(key));
        let noise = |air: f32| {
            let x = note(&alone(who).with("air", air), key, 0.6, 2.0, 1.1);
            let x = part(&x, 0.3, 1.1);
            // Halfway between two partials there is only noise. A short piece hears a band of
            // 1.5 / its length there, which stands for all of the way to the next partial.
            const PIECE: f64 = 0.2;
            let pieces: Vec<&[f32]> = x.chunks_exact((PIECE * SR) as usize).collect();
            let power = |p: &[f32]| (2..30).map(|k| partials(p, (f64::from(k) + 0.5) * f, SR, 1)[0].powi(2) / 2.0).sum::<f64>() * f * PIECE / 1.5;
            let mean = pieces.iter().map(|p| power(p)).sum::<f64>() / pieces.len() as f64;
            db(mean.sqrt()) - db(rms(x))
        };
        let (none, some, much) = (noise(0.0), noise(0.35), noise(1.0));
        let said = format!("{} noise {none:.1} {some:.1} {much:.1} dB", WHO[who]);
        println!("{said}");
        let fine = some > none && much > some + 1.0 && some < -30.0 && much < -16.0;
        (!fine).then_some(said).into_iter().collect()
    });
}
