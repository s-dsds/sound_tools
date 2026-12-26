//! Whether pedals, amps and speakers do what their names say.

mod common;
use amp_kit::*;
use common::*;

const SR: f64 = 48_000.0;

/// Gain in dB at `hz` for a quiet tone, once settled. `f` works in place.
fn gain(hz: f64, level: f32, mut f: impl FnMut(&mut [f32])) -> f64 {
    let input = sine(hz, level, SR, 24_000);
    let mut x = input.clone();
    each(&mut x, |_, x| f(x));
    db(tone(&x[12_000..], hz, SR).0 / tone(&input[12_000..], hz, SR).0)
}

fn wah(model: WahModel, pedal: f32) -> WahSettings {
    WahSettings { model, pedal, ..Default::default() }
}

/// The curve of a wah that stands still: (Hz, dB) of the peak, its sharpness, and dB at 100 Hz.
fn mouth(s: &WahSettings) -> (f64, f64, f64, f64) {
    let at = |hz: f64| {
        let mut u = Wah::new(SR);
        u.set(s);
        gain(hz, 0.002, |x| u.process(x))
    };
    let curve: Vec<(f64, f64)> = (0..72).map(|i| 250.0 * (f64::from(i) / 18.0).exp2()).map(|hz| (hz, at(hz))).collect();
    let top = curve.iter().copied().fold((0.0, -99.0), |m, v| if v.1 > m.1 { v } else { m });
    let wide: Vec<f64> = curve.iter().filter(|v| v.1 > top.1 - 6.0).map(|v| v.0).collect();
    (top.0, top.1, top.0 / (wide[wide.len() - 1] - wide[0]).max(1.0), at(100.0))
}

#[test]
fn a_wah_closes_its_mouth_at_the_heel_and_sings_at_the_toe() {
    for model in [WahModel::Weeper, WahModel::Prowler, WahModel::Velvet] {
        let (heel, toe) = (mouth(&wah(model, 0.0)), mouth(&wah(model, 1.0)));
        let s = wah(model, 0.0);
        assert!((heel.0 / f64::from(s.heel)).log2().abs() < 0.08, "{model:?}: {heel:?}");
        assert!((toe.0 / f64::from(s.toe)).log2().abs() < 0.08, "{model:?}: {toe:?}");
        // As in the inductor circuit: sharp and nasal below, wide above, over lows that stay put.
        assert!(heel.2 > 1.4 * toe.2, "{model:?}: {heel:?} and {toe:?}");
        assert!(heel.1 > 4.0 && toe.1 > 4.0, "{model:?}: {heel:?} and {toe:?}");
        if model != WahModel::Prowler {
            assert!((heel.3 - toe.3).abs() < 2.0, "{model:?}: {heel:?} and {toe:?}");
        }
    }
}

#[test]
fn a_foot_can_stamp_as_fast_as_it_likes() {
    let sr = 96_000.0;
    for &model in WahModel::ALL {
        let mut u = Wah::new(sr);
        let mut x = sine(80.0, 0.05, sr, 96_000);
        for (i, x) in x.chunks_mut(32).enumerate() {
            // Heel to toe in 5 ms, there for 20 ms, back in 5.
            let t = (i as f32 * 32.0 / 96_000.0) % 0.05;
            let pedal = if t < 0.025 { (t / 0.005).min(1.0) } else { 1.0 - ((t - 0.025) / 0.005).min(1.0) };
            u.set(&wah(model, pedal));
            u.process(x);
        }
        let click = click(&x[200..]);
        assert!(click < 0.002, "{model:?}: {click}");
    }
}

#[test]
fn hiss_through_a_wah_is_a_vowel_that_opens() {
    let mut rng = Rng(5);
    let hiss: Vec<f32> = (0..24_000).map(|_| 0.2 * rng.noise()).collect();
    for model in [WahModel::Weeper, WahModel::Prowler, WahModel::Velvet] {
        let at = |pedal: f32| {
            let mut x = hiss.clone();
            let mut u = Wah::new(SR);
            u.set(&wah(model, pedal));
            each(&mut x, |_, x| u.process(x));
            (band(&x, 300.0, 600.0, SR), band(&x, 1500.0, 3000.0, SR), db(rms(&x) / rms(&hiss)))
        };
        let (closed, open) = (at(0.0), at(1.0));
        assert!(closed.0 > closed.1 + 10.0, "{model:?}: {closed:?}");
        assert!(open.1 > open.0 + 6.0, "{model:?}: {open:?}");
        assert!(open.2 > -4.0 && open.2 < 5.0, "{model:?}: {open:?}");
    }
}

#[test]
fn the_auto_wah_opens_wider_for_louder_notes() {
    let widest = |level: f64| {
        let mut u = Wah::new(SR);
        let mut most = 0.0f32;
        each(&mut pluck(110.0, level, SR, 24_000), |_, x| {
            u.set(&WahSettings { model: WahModel::Envelope, pedal: 0.0, ..Default::default() });
            u.process(x);
            most = most.max(u.peak_hz());
        });
        most
    };
    let (soft, loud) = (widest(0.05), widest(0.5));
    assert!(loud > 1.5 * soft, "{soft} and {loud} Hz");
}

#[test]
fn squeeze_levels_out_and_keeps_the_loudness() {
    let level = |amount: f32, level: f64| {
        let mut u = Comp::new(SR);
        let mut x = vec![0.0; 0];
        (0..4).for_each(|_| x.extend(pluck(110.0, level, SR, 16_000)));
        let before = rms(&x);
        each(&mut x, |_, x| {
            u.set(&CompSettings { amount, ..Default::default() });
            u.process(x);
        });
        (db(before), db(rms(&x)))
    };
    let (soft, loud) = (level(0.8, 0.06), level(0.8, 0.3));
    let (before, after) = (loud.0 - soft.0, loud.1 - soft.1);
    assert!(after < 0.62 * before, "{before:.1} dB apart became {after:.1}");
    for amount in [0.0, 0.25, 0.5, 0.75, 1.0] {
        // Peaks at 0.3.
        let (before, after) = level(amount, 0.2);
        assert!((after - before).abs() < 3.5, "amount {amount}: {before:.1} became {after:.1}");
    }
}

/// Harmonics 2 to 9 of a sine through `f`, in dB below the first.
fn harmonics(hz: f64, level: f32, mut f: impl FnMut(&mut [f32])) -> Vec<f64> {
    let mut x = sine(hz, level, SR, 48_000);
    each(&mut x, |_, x| f(x));
    let x = &x[24_000..];
    let first = tone(x, hz, SR).0;
    (2..10).map(|h| db(tone(x, hz * f64::from(h), SR).0 / first)).collect()
}

#[test]
fn the_fuzz_cleans_up_when_played_softly_and_is_never_even() {
    let at = |level: f32| {
        let mut u = Fuzz::new(SR);
        u.set(&FuzzSettings { gain: 0.6, starve: 0.0, ..Default::default() });
        harmonics(200.0, level, |x| u.process(x))
    };
    let (soft, loud) = (at(0.003), at(0.15));
    assert!(soft[1] < -35.0, "soft: {soft:.0?}");
    assert!(loud[1] > -15.0 && loud[1] < -7.0, "close to a square: {loud:.0?}");
    assert!(loud[0] > -30.0, "one side gives in first: {loud:.0?}");
}

#[test]
fn a_starved_fuzz_chokes_the_tail() {
    let tail = |starve: f32| {
        let mut u = Fuzz::new(SR);
        let mut x = pluck(196.0, 0.3, SR, 144_000);
        each(&mut x, |_, x| {
            u.set(&FuzzSettings { gain: 0.6, starve, ..Default::default() });
            u.process(x);
        });
        db(rms(&x[120_000..]) / rms(&x[2400..12_000]))
    };
    let (full, empty) = (tail(0.0), tail(1.0));
    assert!(empty < full - 20.0, "{full:.0} and {empty:.0} dB");
}

#[test]
fn drive_and_fuzz_do_not_jump_in_loudness() {
    let sounds = [chop(SR, 9600), pluck(82.4, 0.4, SR, 24_000), pluck(330.0, 0.3, SR, 24_000)];
    let change = |f: &mut dyn FnMut(&mut [f32])| {
        let all = sounds.iter().map(|x| {
            let mut y = x.clone();
            each(&mut y, |_, x| f(x));
            db(rms(&y) / rms(x))
        });
        all.sum::<f64>() / 3.0
    };
    let steps = [0.0, 0.2, 0.4, 0.6, 0.8, 1.0];
    for &model in AmpModel::ALL {
        for drive in steps {
            let mut u = Amp::new(SR);
            u.set(&AmpSettings { model, drive, ..Default::default() });
            let d = change(&mut |x| u.process(x));
            assert!(d.abs() < 4.5, "{model:?} at {drive}: {d:.1} dB");
        }
    }
    for gain in steps {
        let mut u = Fuzz::new(SR);
        u.set(&FuzzSettings { gain, starve: 0.0, ..Default::default() });
        let d = change(&mut |x| u.process(x));
        assert!(d.abs() < 4.5, "fuzz at {gain}: {d:.1} dB");
    }
}

#[test]
fn tubes_colour_before_they_break_and_transistors_do_not() {
    let at = |model: AmpModel, drive: f32, level: f32| {
        let mut u = Amp::new(SR);
        u.set(&AmpSettings { model, drive, ..Default::default() });
        harmonics(220.0, level, |x| u.process(x))
    };
    for model in [AmpModel::BlackPanel, AmpModel::Tweed, AmpModel::British, AmpModel::FlipTop] {
        let (clean, hot) = (at(model, 0.25, 0.2), at(model, 1.0, 0.4));
        assert!(clean[0] > -60.0 && clean[0] < -15.0, "{model:?} is alive: {clean:.0?}");
        assert!(hot[1] > clean[1] + 6.0, "{model:?} breaks up: {clean:.0?}, {hot:.0?}");
    }
    let clean = at(AmpModel::SolidState, 0.25, 0.2);
    assert!(clean.iter().all(|h| *h < -80.0), "{clean:.0?}");
}

#[test]
fn the_tone_knobs_turn_what_they_say() {
    for &model in AmpModel::ALL {
        let at = |bass: f32, mid: f32, treble: f32, hz: f64| {
            let mut u = Amp::new(SR);
            u.set(&AmpSettings { model, drive: 0.1, bass, mid, treble, ..Default::default() });
            gain(hz, 0.01, |x| u.process(x))
        };
        let turn = |a: f64, b: f64| b - a;
        let bass = turn(at(0.1, 0.5, 0.5, 70.0), at(0.9, 0.5, 0.5, 70.0));
        let mid = turn(at(0.5, 0.1, 0.5, 500.0), at(0.5, 0.9, 0.5, 500.0));
        let treble = turn(at(0.5, 0.5, 0.1, 3500.0), at(0.5, 0.5, 0.9, 3500.0));
        assert!(bass > 4.0 && mid > 2.0 && treble > 4.0, "{model:?}: {bass:.1} {mid:.1} {treble:.1} dB");
    }
}

#[test]
fn a_hard_note_makes_the_supply_sag() {
    let mut u = Amp::new(SR);
    let mut most = 0.0f32;
    each(&mut pluck(82.4, 0.9, SR, 24_000), |_, x| {
        u.set(&AmpSettings { model: AmpModel::Tweed, drive: 0.7, sag: 1.0, ..Default::default() });
        u.process(x);
        most = most.max(u.sagging());
    });
    assert!(most > 0.1, "{most}");
    each(&mut vec![0.0; 48_000], |_, x| u.process(x));
    assert!(u.sagging() < 0.02 * most.max(1.0), "and it comes back: {}", u.sagging());
}

/// Loudest thing below 16 kHz that is no harmonic of a tone, in dB below the tone.
fn strangers(hz: f64, level: f32, f: impl FnMut(&mut [f32])) -> f64 {
    let mut x = sine(hz, level, SR, 48_000);
    let mut f = f;
    each(&mut x, |_, x| f(x));
    let x = &x[24_000..];
    // Harmonics above half the rate come back mirrored, once or more often.
    let mirrored = (2..40).map(|h| {
        let at = (hz * f64::from(h)) % SR;
        (h, if at > SR / 2.0 { SR - at } else { at })
    });
    let worst = mirrored.filter(|(h, at)| hz * f64::from(*h) > SR / 2.0 && *at > 100.0 && *at < 16_000.0);
    db(worst.map(|(_, at)| tone(x, at, SR).0).fold(0.0, f64::max) / tone(x, hz, SR).0)
}

#[test]
fn distortion_stays_free_of_mirrored_tones() {
    for &model in AmpModel::ALL {
        let mut u = Amp::new(SR);
        u.set(&AmpSettings { model, drive: 1.0, ..Default::default() });
        let worst = strangers(1873.0, 0.4, |x| u.process(x));
        assert!(worst < -55.0, "{model:?}: {worst:.0} dB");
    }
    let mut u = Fuzz::new(SR);
    u.set(&FuzzSettings { gain: 1.0, ..Default::default() });
    let worst = strangers(1873.0, 0.4, |x| u.process(x));
    assert!(worst < -45.0, "fuzz: {worst:.0} dB");
}

#[test]
fn another_model_fades_in_without_a_click() {
    let sr = 96_000.0;
    let step = |x: &[f32]| x[4000..].windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f32::max);
    let input = sine(80.0, 0.3, sr, 12_800);
    for i in 0..16 {
        let (a, b) = (i % 4, i / 4);
        let mut u = Wah::new(sr);
        let mut x = input.clone();
        each(&mut x, |i, x| {
            u.set(&wah(WahModel::from_index(if i < 200 { a } else { b }), 0.3));
            u.process(x);
        });
        assert!(step(&x) < 0.02, "wah {a} to {b}: {}", step(&x));
    }
    for i in 0..25 {
        let (a, b) = (i % 5, i / 5);
        let mut u = Amp::new(sr);
        let mut x = input.clone();
        each(&mut x, |i, x| {
            u.set(&AmpSettings { model: AmpModel::from_index(if i < 200 { a } else { b }), ..Default::default() });
            u.process(x);
        });
        assert!(step(&x) < 0.02, "amp {a} to {b}: {}", step(&x));
    }
    for i in 0..64 {
        let (a, b) = (i % 8, i / 8);
        let mut u = Cab::new(sr);
        let (mut l, mut r) = (input.clone(), input.clone());
        for (i, ((x, l), r)) in input.chunks(32).zip(l.chunks_mut(32)).zip(r.chunks_mut(32)).enumerate() {
            u.set(&CabSettings { kind: CabKind::from_index(if i < 200 { a } else { b }), ..Default::default() });
            u.process(x, x, l, r);
        }
        assert!(step(&l) < 0.02, "cab {a} to {b}: {}", step(&l));
    }
}

/// Gain of a cabinet in dB at `hz` in the left channel.
fn speaker(s: &CabSettings, hz: f64) -> f64 {
    let mut u = Cab::new(SR);
    u.set(s);
    gain(hz, 0.1, |x| {
        let input: Vec<f32> = x.to_vec();
        u.process(&input, &input, x, &mut [0.0; 32]);
    })
}

#[test]
fn speakers_take_away_what_is_not_guitar_and_not_bass() {
    let at = |kind: CabKind, hz: f64| speaker(&CabSettings { kind, ..Default::default() }, hz);
    for kind in [CabKind::Open1x12, CabKind::Open2x12, CabKind::Open4x10, CabKind::Closed4x12, CabKind::Chime2x12] {
        assert!(at(kind, 10_000.0) < -18.0, "{kind:?} fizzes: {:.0}", at(kind, 10_000.0));
        assert!(at(kind, 35.0) < -10.0, "{kind:?} rumbles: {:.0}", at(kind, 35.0));
        assert!(at(kind, 2800.0) > -3.0, "{kind:?} speaks: {:.0}", at(kind, 2800.0));
    }
    // Huge, not boomy: the low E is there, and nothing between it and 200 Hz stands out by much.
    for kind in [CabKind::Bass1x15, CabKind::Bass8x10, CabKind::Scoop2x18, CabKind::Wall4x15, CabKind::Folded1x18] {
        let lows: Vec<f64> = [41.2, 55.0, 73.4, 98.0, 130.8, 196.0].map(|hz| at(kind, hz)).to_vec();
        let most = lows.iter().copied().fold(-99.0, f64::max);
        assert!(lows[0] > -6.0 && most < 6.0, "{kind:?}: {lows:.1?}");
        assert!(at(kind, 9000.0) < -20.0, "{kind:?}: {:.0}", at(kind, 9000.0));
    }
    assert!(at(CabKind::Closed4x12, 110.0) > at(CabKind::Open1x12, 110.0) + 1.0, "a closed box has a chest");
}

#[test]
fn old_speakers_are_softer_and_old_tubes_give_in_sooner() {
    let peaks = |age: f32, kind: CabKind| {
        let mut u = Cab::new(SR);
        u.set(&CabSettings { kind, ..Default::default() });
        u.set_age(age);
        // Once round, so that the filters are there.
        u.process(&[0.0; 64], &[0.0; 64], &mut [0.0; 64], &mut [0.0; 64]);
        move |hz: f32| u.curve(hz, 0)
    };
    for kind in [CabKind::Open2x12, CabKind::Chime2x12, CabKind::Bass8x10] {
        let (new, old) = (peaks(0.0, kind), peaks(1.0, kind));
        assert!(old(7000.0) < new(7000.0) - 5.0, "{kind:?}: {:.1} and {:.1}", old(7000.0), new(7000.0));
        assert!((old(800.0) - new(800.0)).abs() < 1.5, "{kind:?} keeps its middle");
    }
    let third = |age: f32| {
        let mut u = Amp::new(SR);
        u.set(&AmpSettings { drive: 0.3, ..Default::default() });
        u.set_age(age);
        let mut x = sine(220.0, 0.25, SR, 48_000);
        each(&mut x, |_, x| u.process(x));
        let x = &x[24_000..];
        db((tone(x, 440.0, SR).0 + tone(x, 660.0, SR).0) / tone(x, 220.0, SR).0)
    };
    assert!(third(1.0) > third(0.0) + 1.5, "{:.1} and {:.1}", third(1.0), third(0.0));
}

#[test]
fn no_cabinet_is_no_cabinet() {
    for hz in [50.0, 1000.0, 8000.0] {
        let g = speaker(&CabSettings { kind: CabKind::Off, mic: 0.3, direct: 0.0 }, hz);
        assert!(g.abs() < 0.1, "{hz}: {g}");
    }
}

#[test]
fn the_cable_adds_to_the_speaker_and_does_not_eat_it() {
    for kind in [CabKind::Bass1x15, CabKind::Bass8x10] {
        let mut amp = Amp::new(SR);
        for hz in [41.2, 55.0, 82.4, 110.0, 220.0, 440.0] {
            amp.reset();
            amp.set(&AmpSettings { model: AmpModel::FlipTop, drive: 0.2, ..Default::default() });
            let input = sine(hz, 0.1, SR, 48_000);
            let mut x = input.clone();
            each(&mut x, |_, x| amp.process(x));
            let level = |direct: f32| {
                let mut u = Cab::new(SR);
                let (mut l, mut r) = (x.clone(), x.clone());
                for ((l, r), (x, dry)) in l.chunks_mut(32).zip(r.chunks_mut(32)).zip(x.chunks(32).zip(input.chunks(32))) {
                    u.set(&CabSettings { kind, mic: 0.35, direct });
                    u.process(x, dry, l, r);
                }
                db(tone(&l[24_000..], hz, SR).0 / 0.1)
            };
            let (speaker, half, cable) = (level(0.0), level(0.5), level(1.0));
            assert!(cable.abs() < 0.2, "{kind:?} at {hz}: the cable alone is {cable:.1}");
            assert!(half > speaker.min(cable) - 1.5, "{kind:?} at {hz}: {speaker:.1} and {cable:.1} make {half:.1}");
        }
    }
}

#[test]
fn a_switch_does_not_click_and_leaves_the_sound_alone_when_off() {
    let sr = 96_000.0;
    let input = sine(80.0, 0.05, sr, 24_000);
    let mut x = input.clone();
    let mut s = Switch::new(sr);
    let mut calls = 0;
    each(&mut x, |i, x| {
        s.mono(i / 100 % 2 == 1, x, |x| {
            calls += 1;
            x.iter_mut().for_each(|v| *v = -0.5 * *v);
        })
    });
    assert!(x[..3200] == input[..3200]);
    assert!(x[3900..6400].iter().zip(&input[3900..]).all(|(a, b)| (a + 0.5 * b).abs() < 1e-7));
    assert!(calls < 480, "{calls} of 750 blocks");
    assert!(click(&x) < 0.002, "{}", click(&x));
}
