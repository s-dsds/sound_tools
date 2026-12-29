//! The clean quality, distortion of one band, and the squash that hears a note coming.

mod common;
use bass_fx::*;
use common::*;

const SR: f64 = 48_000.0;
fn distorted(clean: bool, kind: DistKind, drive: f32, turns: usize) -> f64 {
    let mut d = Dist::new(SR);
    d.set_clean(clean);
    d.set(&DistSettings { kind, drive, mix: 1.0, ..Default::default() });
    let mut l = exact_saw(turns, 0.35, SR, 2 * WINDOW);
    let mut r = l.clone();
    for (l, r) in l.chunks_mut(32).zip(r.chunks_mut(32)) {
        d.process(l, r);
    }
    not_of_the_note(&l[WINDOW..], turns, SR)
}

#[test]
fn in_the_clean_quality_distortion_hardly_folds_back() {
    for (kind, drive) in [
        (DistKind::Tube, 0.6),
        (DistKind::SoftClip, 0.6),
        (DistKind::HardClip, 0.6),
        (DistKind::Diode, 0.5),
        (DistKind::Foldback, 0.6),
        (DistKind::SineFold, 0.6),
        (DistKind::Rectify, 0.6),
    ] {
        for turns in [239, 715, 1429] {
            let hz = (turns as f64 * SR / WINDOW as f64).round();
            let (plain, clean) = (distorted(false, kind, drive, turns), distorted(true, kind, drive, turns));
            println!("{kind:?} {hz} Hz: {plain:.1} dB plain, {clean:.1} dB clean");
            let most = if hz < 1000.0 { -85.0 } else { -80.0 };
            assert!(clean < most, "{kind:?} {hz} Hz: {clean:.1} dB");
        }
    }
}

#[test]
fn clean_and_plain_are_equally_loud() {
    for &kind in &DistKind::ALL[..7] {
        let level = |clean: bool| {
            let mut d = Dist::new(SR);
            d.set_clean(clean);
            d.set(&DistSettings { kind, drive: 0.5, mix: 0.7, ..Default::default() });
            let mut l = saw(110.0, 0.35, SR, 48_000);
            let mut r = l.clone();
            d.process(&mut l, &mut r);
            db(rms(&l))
        };
        let (plain, clean) = (level(false), level(true));
        assert!((plain - clean).abs() < 0.2, "{kind:?}: {plain:.2} and {clean:.2} dB");
    }
}

/// Loudness between two frequencies, one Hz at a time.
fn between(x: &[f32], from: usize, to: usize, step: usize) -> f64 {
    let sum: f64 = (from..to).step_by(step).map(|hz| tone(x, hz as f64, SR).powi(2)).sum();
    10.0 * sum.max(1e-20).log10()
}

#[test]
fn a_distortion_of_one_band_leaves_the_others_as_they_were() {
    for clean in [false, true] {
        for (band, own, others) in [
            (DistBand::LowMid, 200.0, [40.0, 9000.0]),
            (DistBand::Mid, 1000.0, [60.0, 12_000.0]),
            (DistBand::High, 5000.0, [100.0, 700.0]),
        ] {
            // Alone in its band a tone is bent; a tone far from it is not.
            let play = |hz: f64| {
                let mut d = Dist::new(SR);
                d.set_clean(clean);
                d.set_band(band);
                d.set(&DistSettings { kind: DistKind::HardClip, drive: 0.6, mix: 1.0, ..Default::default() });
                let mut l = sine(hz, 0.08, SR, 48_000);
                let mut r = l.clone();
                d.process(&mut l, &mut r);
                let x = &l[24_000..];
                (db(tone(x, hz, SR) / 0.08), db(tone(x, 3.0 * hz, SR).max(1e-9) / 0.08))
            };
            let (_, third) = play(own);
            assert!(third > -20.0, "{band:?} {clean}: the third partial has {third:.1} dB");
            for hz in others {
                let (level, third) = play(hz);
                println!("{band:?} clean {clean}, {hz} Hz: {level:.2} dB, its third partial {third:.1} dB");
                assert!(level.abs() < 1.5 && (third < -30.0 || 3.0 * hz > 20_000.0), "{band:?} {hz} Hz: {level:.2} and {third:.1} dB");
            }
        }
    }
}

#[test]
fn without_any_wet_sound_the_bands_add_up_to_what_came_in() {
    for band in [DistBand::LowMid, DistBand::Mid, DistBand::High] {
        for hz in [50.0, 90.0, 200.0, 450.0, 1500.0, 2500.0, 8000.0] {
            let mut d = Dist::new(SR);
            d.set_band(band);
            d.set(&DistSettings { mix: 0.0, ..Default::default() });
            let mut l = sine(hz, 0.25, SR, 48_000);
            let mut r = l.clone();
            d.process(&mut l, &mut r);
            let level = db(tone(&l[24_000..], hz, SR) / 0.25);
            assert!(level.abs() < 0.02, "{band:?} {hz} Hz: {level:.3} dB");
        }
    }
}

#[test]
fn another_band_comes_in_without_a_click() {
    let mut d = Dist::new(SR);
    let mut l = sine(50.0, 0.3, SR, 96_000);
    let mut r = l.clone();
    for (i, (l, r)) in l.chunks_mut(32).zip(r.chunks_mut(32)).enumerate() {
        d.set_band(DistBand::ALL[(i / 300) % 4]);
        d.set(&DistSettings { kind: DistKind::SoftClip, drive: 0.1, mix: 0.0, ..Default::default() });
        d.process(l, r);
    }
    // Dry throughout, so all there is to hear is the change of phase.
    let high = between(&l[4800..52_800], 3000, 12_000, 97);
    assert!(high < -85.0, "{high:.1} dB");
}

fn squashed(catch: f32, tilt: f32, hz: f64, depth: f32) -> Vec<f32> {
    let mut s = Squash::new(SR);
    s.set_catch(catch);
    s.set_tilt(tilt);
    s.set(&SquashSettings { depth, ..Default::default() });
    let mut l = saw(hz, 0.5, SR, 24_000);
    let mut r = l.clone();
    for (l, r) in l.chunks_mut(32).zip(r.chunks_mut(32)) {
        s.process(l, r);
    }
    l
}

#[test]
fn a_squash_that_catches_lets_no_spike_through() {
    let over = |x: &[f32]| {
        let ms = |a: usize, b: usize| db(f64::from(peak(&x[a * 48..b * 48])));
        ms(0, 60) - ms(200, 400)
    };
    for hz in [43.65, 87.3, 220.0] {
        let (plain, caught) = (over(&squashed(0.0, 0.0, hz, 0.6)), over(&squashed(1.0, 0.5, hz, 0.6)));
        println!("{hz} Hz: the start is {plain:.1} dB over the rest, with Catch {caught:.1} dB");
        assert!(caught < if hz < 50.0 { 4.0 } else { 5.0 }, "{hz}: {caught:.1}");
        assert!(caught > -4.0, "{hz}: the start is gone, {caught:.1}");
    }
}

#[test]
fn catch_makes_the_sound_as_late_as_it_says_and_nothing_else_does() {
    let quiet = |catch: f32| {
        let mut s = Squash::new(SR);
        s.set_catch(catch);
        s.set(&SquashSettings { depth: 0.0, ..Default::default() });
        let mut l = vec![0.0; 4800];
        l[0] = 1.0;
        let mut r = l.clone();
        s.process(&mut l, &mut r);
        (l, s.latency())
    };
    let ((plain, _), (late, frames)) = (quiet(0.0), quiet(0.4));
    assert_eq!(frames, 144);
    assert!(late[..frames].iter().all(|x| *x == 0.0));
    for (a, b) in plain.iter().zip(&late[frames..]) {
        assert!((a - b).abs() < 1e-7);
    }
}

#[test]
fn with_tilt_the_high_band_lets_go_sooner() {
    // A loud moment, then a quiet tone: how long until the gain is back.
    let back = |tilt: f32| {
        let mut s = Squash::new(SR);
        s.set_tilt(tilt);
        s.set(&SquashSettings { depth: 1.0, ..Default::default() });
        let mut l = sine(6000.0, 0.02, SR, 48_000);
        l[..12_000].iter_mut().for_each(|x| *x *= 25.0);
        let mut r = l.clone();
        let gains: Vec<f32> = l
            .chunks_mut(32)
            .zip(r.chunks_mut(32))
            .map(|(l, r)| {
                s.process(l, r);
                s.gains()[2]
            })
            .collect();
        let end = gains[gains.len() - 1];
        gains[12_000 / 32..].iter().position(|g| *g > end - 3.0).unwrap() * 32
    };
    let (even, tilted) = (back(0.0), back(1.0));
    println!("{} ms, tilted {} ms", even / 48, tilted / 48);
    assert!(tilted > 480 && 2 * tilted < even);
}
