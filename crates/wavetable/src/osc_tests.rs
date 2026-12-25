use crate::fft::{analyse, Fft};
use crate::*;

const RATE: f64 = 96_000.0;

fn saw() -> Wavetable {
    let s: Vec<f32> = (0..FRAME).map(|i| 1.0 - 2.0 * (i as f32 + 0.5) / FRAME as f32).collect();
    Wavetable::new("saw", &s)
}

fn target(hz: f32) -> OscTarget {
    OscTarget {
        hz,
        pos: 0.0,
        warp: Warp::Off,
        warp_amount: 0.0,
        fm_mode: FmMode::Phase,
        fm: 0.0,
        unison: 1,
        detune: 0.0,
        spread: 0.0,
        gain: [1.0; 2],
    }
}

/// Mono, `len` samples in blocks of `block`.
fn play(rate: f64, table: &Wavetable, t: &OscTarget, len: usize, block: usize) -> Vec<f32> {
    let mut osc = Osc::new(rate);
    osc.start(t, 0.0, 0.0, 1);
    let (mut l, mut r, mut m) = (vec![0.0; len], vec![0.0; len], vec![0.0; len]);
    for i in (0..len).step_by(block) {
        let e = (i + block).min(len);
        osc.render(table, t, None, [&mut l[i..e], &mut r[i..e]], &mut m[i..e]);
    }
    m
}

/// Strongest audible partial that is not a harmonic, in dB against the strongest harmonic.
fn aliasing(t: &OscTarget, key_bin: usize) -> f64 {
    const N: usize = 1 << 16;
    let t = OscTarget { hz: (key_bin as f64 * RATE / N as f64) as f32, ..*t };
    // The first samples hold the DC blocker's settling.
    let wave: Vec<f64> = play(RATE, &saw(), &t, 2 * N, 64)[N..].iter().map(|v| f64::from(*v)).collect();
    let bins = analyse(&Fft::new(N), &wave, N / 2);
    let audible = (20_000.0 / RATE * N as f64) as usize;
    let (mut tone, mut junk) = (0.0f64, 0.0f64);
    for (k, v) in bins.iter().enumerate().take(audible).skip(1) {
        let size = v[0].hypot(v[1]);
        if k % key_bin == 0 {
            tone = tone.max(size);
        } else {
            junk = junk.max(size);
        }
    }
    20.0 * (junk / tone).max(1e-9).log10()
}

#[test]
fn a_plain_saw_does_not_alias_up_to_c7() {
    // Odd bins near F1, A2, C4, C5, C6 and C7.
    for bin in [29, 75, 179, 357, 715, 1429] {
        let db = aliasing(&target(0.0), bin);
        println!("{:7.1} Hz: {db:.1} dB", bin as f64 * RATE / 65536.0);
        assert!(db < -60.0, "{db:.1} dB at bin {bin}");
    }
}

#[test]
fn warped_saws_alias_little_in_the_bass_range() {
    for warp in Warp::ALL {
        for (name, bin) in [("F1", 29), ("A2", 75), ("C4", 179), ("C5", 357)] {
            let worst = [0.13, 0.37, 0.61, 0.83, 1.0]
                .iter()
                .map(|a| (aliasing(&OscTarget { warp, warp_amount: *a, ..target(0.0) }, bin), *a))
                .fold((-200.0, 0.0), |m, v| if v.0 > m.0 { v } else { m });
            println!("{warp:?} {name}: {:.1} dB at {}", worst.0, worst.1);
            // Feedback turns into noise, and folding makes harmonics without end.
            let limit = match (warp, name) {
                (Warp::Feedback, _) => -28.0,
                (Warp::Fold, "F1") => -48.0,
                (Warp::Fold, _) => -28.0,
                (_, "F1") => -58.0,
                (_, "A2") => -46.0,
                _ => -32.0,
            };
            assert!(worst.0 < limit, "{warp:?} at {name}, amount {}: {:.1} dB", worst.1, worst.0);
        }
    }
}

fn rms(wave: &[f32]) -> f32 {
    (wave.iter().map(|v| v * v).sum::<f32>() / wave.len() as f32).sqrt()
}

fn furthest(a: &[f32], b: &[f32]) -> f32 {
    a.iter().zip(b).fold(0.0, |m, (a, b)| m.max((a - b).abs()))
}

fn noise(len: usize) -> Vec<f32> {
    (0..len as u32).map(|i| (i.wrapping_mul(2_654_435_761).rotate_left(13).wrapping_mul(97_531) >> 8) as f32 / 8_388_608.0 - 1.0).collect()
}

#[test]
fn at_amount_0_every_warp_is_the_plain_wave() {
    let table = saw();
    for hz in [31.0, 43.65, 190.0, 1500.0] {
        let plain = play(RATE, &table, &target(hz), 6000, 64);
        for warp in Warp::ALL {
            let bent = play(RATE, &table, &OscTarget { warp, ..target(hz) }, 6000, 64);
            // Rounding of a phase next to the saw's jump is all that may differ.
            assert!(furthest(&plain, &bent) < 2e-3, "{warp:?} at {hz} Hz: {}", furthest(&plain, &bent));
        }
    }
}

#[test]
fn warps_grow_continuously_from_0_to_full() {
    let table = factory("sine_saw").unwrap();
    for warp in Warp::ALL {
        // Feedback is chaotic near the top by nature.
        let top = if warp == Warp::Feedback { 120 } else { 400 };
        let plain = OscTarget { warp, pos: 0.3, ..target(55.0) };
        let mut last = play(RATE, &table, &plain, 4000, 64);
        for step in 1..=top {
            let next = play(RATE, &table, &OscTarget { warp_amount: step as f32 / 400.0, ..plain }, 4000, 64);
            let diff: Vec<f32> = next.iter().zip(&last).map(|(a, b)| a - b).collect();
            assert!(rms(&diff) < 0.75 * rms(&last).max(0.2), "{warp:?} jumps at {step}/400: {} of {}", rms(&diff), rms(&last));
            last = next;
        }
    }
}

#[test]
fn warps_stay_in_range_and_audible_everywhere() {
    for key in ["saw_square", "yoi", "metal_fm"] {
        let table = factory(key).unwrap();
        for warp in Warp::ALL {
            for hz in [20.0, 43.65, 220.0, 3000.0] {
                for amount in [0.1, 0.5, 0.9, 1.0] {
                    let wave = play(RATE, &table, &OscTarget { warp, warp_amount: amount, ..target(hz) }, 9600, 64);
                    let peak = wave.iter().fold(0.0f32, |m, v| m.max(v.abs()));
                    assert!(peak < 3.0, "{key} {warp:?} {amount} at {hz} Hz peaks at {peak}");
                    assert!(rms(&wave) > 0.05, "{key} {warp:?} {amount} at {hz} Hz is only {}", rms(&wave));
                }
            }
        }
    }
}

#[test]
fn any_number_of_copies_is_equally_loud() {
    let table = saw();
    let loudness = |unison: u8, detune: f32| {
        let len = 96_000 * 4;
        rms(&play(RATE, &table, &OscTarget { unison, detune, spread: 0.7, ..target(98.0) }, len, 64))
    };
    let one = loudness(1, 0.0);
    for unison in 2..=9 {
        for detune in [0.2, 0.5, 1.0] {
            let db = 20.0 * (loudness(unison, detune) / one).log10();
            assert!(db.abs() < 1.5, "{unison} copies, detune {detune}: {db:+.2} dB");
        }
        // Not detuned at all, only the starting phases decide.
        let db = 20.0 * (loudness(unison, 0.0) / one).log10();
        assert!(db.abs() < 3.1, "{unison} copies in tune: {db:+.2} dB");
    }
}

#[test]
fn the_first_moments_of_a_note_are_as_loud_with_any_number_of_copies() {
    let table = saw();
    let one = rms(&play(RATE, &table, &target(98.0), 1960, 64));
    for unison in 2..=9 {
        let db = 20.0 * (rms(&play(RATE, &table, &OscTarget { unison, detune: 0.3, ..target(98.0) }, 1960, 64)) / one).log10();
        assert!(db.abs() < 3.1, "{unison} copies: {db:+.2} dB");
    }
}

#[test]
fn both_sides_are_equally_loud_when_copies_are_spread() {
    let table = saw();
    for unison in 1..=9 {
        let t = OscTarget { unison, detune: 0.6, spread: 1.0, ..target(98.0) };
        let mut osc = Osc::new(RATE);
        osc.start(&t, 0.0, 0.0, 1);
        let (mut l, mut r, mut m) = (vec![0.0; 384_000], vec![0.0; 384_000], vec![0.0; 384_000]);
        osc.render(&table, &t, None, [&mut l, &mut r], &mut m);
        let db = 20.0 * (rms(&l) / rms(&r)).log10();
        assert!(db.abs() < 1.0, "{unison} copies: {db:+.2} dB");
        let db = 20.0 * (rms(&l) / rms(&m)).log10();
        assert!(db.abs() < 1.5, "{unison} copies, side against mono: {db:+.2} dB");
    }
}

#[test]
fn block_sizes_change_nothing() {
    let table = factory("yoi").unwrap();
    let modulator = noise(3000);
    for warp in Warp::ALL {
        for fm_mode in [FmMode::Phase, FmMode::Ring, FmMode::Am] {
            let t = OscTarget { warp, warp_amount: 0.6, pos: 0.3, fm_mode, fm: 0.3, unison: 5, detune: 0.4, spread: 1.0, ..target(61.0) };
            let run = |sizes: &[usize]| {
                let mut osc = Osc::new(RATE);
                osc.start(&t, 0.1, 0.5, 9);
                let (mut l, mut r, mut m) = (vec![0.0; 3000], vec![0.0; 3000], vec![0.0; 3000]);
                let (mut i, mut k) = (0, 0);
                while i < 3000 {
                    let e = (i + sizes[k % sizes.len()]).min(3000);
                    osc.render(&table, &t, Some(&modulator[i..e]), [&mut l[i..e], &mut r[i..e]], &mut m[i..e]);
                    (i, k) = (e, k + 1);
                }
                (l, r, m)
            };
            assert!(run(&[64]) == run(&[1, 7, 32, 64, 3, 200]), "{warp:?} {fm_mode:?}");
        }
    }
}

#[test]
fn a_restarted_note_is_the_same_bit_for_bit_unless_random() {
    let table = saw();
    let t = OscTarget { unison: 7, detune: 0.4, warp: Warp::Sync, warp_amount: 0.3, ..target(55.0) };
    let mut osc = Osc::new(RATE);
    let mut note = |random: f32, seed: u32| {
        osc.start(&t, 0.25, random, seed);
        let (mut l, mut r, mut m) = (vec![0.0; 5000], vec![0.0; 5000], vec![0.0; 5000]);
        osc.render(&table, &t, None, [&mut l, &mut r], &mut m);
        m
    };
    let first = note(0.0, 1);
    assert_eq!(first, note(0.0, 2));
    assert_ne!(first, note(1.0, 3));
    assert_ne!(note(1.0, 3), note(1.0, 4));
    assert_eq!(note(1.0, 5), note(1.0, 5));
}

#[test]
fn sweeping_everything_never_clicks() {
    // A sine, so any jump stands out: its steepest step is known.
    let sine: Vec<f32> = (0..FRAME).map(|i| (i as f32 / FRAME as f32 * std::f32::consts::TAU).sin()).collect();
    let table = Wavetable::new("sine", &sine);
    let mut osc = Osc::new(RATE);
    let mut t = target(50.0);
    osc.start(&t, 0.0, 0.0, 1);
    let mut wave = Vec::new();
    for k in 0..600 {
        t.hz = 50.0 + 30.0 * (k as f32 * 0.05).sin();
        t.unison = 1 + (k / 60 % 9) as u8;
        t.detune = (k as f32 * 0.03).sin().abs();
        t.warp = [Warp::Off, Warp::BendPlus, Warp::Squeeze][k / 100 % 3];
        t.warp_amount = 0.3;
        let (mut l, mut r, mut m) = ([0.0; 32], [0.0; 32], [0.0; 32]);
        osc.render(&table, &t, None, [&mut l, &mut r], &mut m);
        wave.extend(m);
    }
    let step = wave.windows(2).fold(0.0f32, |m, w| m.max((w[1] - w[0]).abs()));
    assert!(step < 0.12, "a step of {step}");
}

#[test]
fn full_phase_fm_makes_a_wide_spectrum() {
    let sine: Vec<f32> = (0..FRAME).map(|i| (i as f32 / FRAME as f32 * std::f32::consts::TAU).sin()).collect();
    let table = Wavetable::new("sine", &sine);
    let t = OscTarget { fm: 1.0, ..target(93.75) };
    let modulator: Vec<f32> = (0..65_536).map(|i| (i as f32 / 1024.0 * std::f32::consts::TAU).sin()).collect();
    let mut osc = Osc::new(RATE);
    osc.start(&t, 0.0, 0.0, 1);
    let (mut l, mut r, mut m) = (vec![0.0; 65_536], vec![0.0; 65_536], vec![0.0; 65_536]);
    osc.render(&table, &t, Some(&modulator), [&mut l, &mut r], &mut m);
    let wave: Vec<f64> = m[60_416..61_440].iter().map(|v| f64::from(*v)).collect();
    let bins = analyse(&Fft::new(1024), &wave, 64);
    let size = |h: usize| bins[h][0].hypot(bins[h][1]);
    // Bessel functions of 4 pi: strong up to about the 13th sideband, then gone.
    assert!((8..14).map(size).fold(0.0, f64::max) > 0.15);
    assert!(size(24) < 0.002, "{}", size(24));
}

#[test]
fn junk_input_is_harmless() {
    let bad = [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -1.0, 1e30, 0.0];
    let table = Wavetable::new("", &[f32::NAN, 1e38, -1e38, f32::INFINITY]);
    let empty = Wavetable::new("empty", &[]);
    assert_eq!(empty.frames(), 1);
    assert_eq!(Wavetable::new("huge", &vec![0.1; FRAME * 300]).frames(), MAX_FRAMES);
    let modulator = [f32::NAN, f32::INFINITY, 1e30, -5.0];
    for warp in Warp::ALL {
        let mut osc = Osc::new(RATE);
        for hz in bad {
            for v in bad {
                let t = OscTarget {
                    hz, pos: v, warp, warp_amount: v, fm_mode: FmMode::Phase, fm: v, unison: v as u8, detune: v, spread: v, gain: [v; 2],
                };
                let (mut l, mut r, mut m) = ([0.0; 50], [0.0; 50], [0.0; 50]);
                osc.render(&table, &t, Some(&modulator), [&mut l, &mut r], &mut m);
                osc.start(&t, v, v, 0);
                osc.render(&empty, &t, None, [&mut l, &mut r], &mut m);
                assert!(l.iter().chain(&r).chain(&m).all(|v| v.is_finite()), "{warp:?} {hz} {v}");
            }
        }
        // And it still plays afterwards.
        let good = target(100.0);
        let (mut l, mut r, mut m) = ([0.0; 2000], [0.0; 2000], [0.0; 2000]);
        osc.render(&saw(), &good, None, [&mut l, &mut r], &mut m);
        assert!(rms(&m[1000..]) > 0.3);
    }
    for rate in [0.0, f64::NAN, -1.0, f64::INFINITY] {
        assert!(play(rate, &saw(), &target(100.0), 100, 64).iter().all(|v| v.is_finite()));
    }
}

#[test]
fn a_note_sounds_the_same_at_any_rate() {
    let table = factory("yoi").unwrap();
    let loud = |rate: f64, warp: Warp| {
        rms(&play(rate, &table, &OscTarget { warp, warp_amount: 0.5, ..target(55.0) }, rate as usize, 64))
    };
    for warp in Warp::ALL {
        let reference = loud(96_000.0, warp);
        // Without oversampling (44.1 kHz) the very top of bright waves is missing.
        for (rate, most) in [(44_100.0, 1.0), (88_200.0, 0.3), (192_000.0, 0.3)] {
            let db = 20.0 * (loud(rate, warp) / reference).log10();
            assert!(db.abs() < most, "{warp:?} at {rate}: {db:+.2} dB");
        }
    }
}

#[test]
fn drawing_shows_the_wave() {
    let table = saw();
    let mut wave = [0.0f32; 256];
    table.draw(0.5, &mut wave);
    for (i, v) in wave.iter().enumerate().skip(8).take(240) {
        assert!((v - (1.0 - 2.0 * i as f32 / 256.0) * 0.85).abs() < 0.16, "{i}: {v}");
    }
}

#[test]
fn a_64_frame_table_stays_under_3_megabytes() {
    let table = Wavetable::new("", &vec![0.5; 64 * FRAME]);
    assert!(table.bytes() < 3_000_000, "{}", table.bytes());
}
