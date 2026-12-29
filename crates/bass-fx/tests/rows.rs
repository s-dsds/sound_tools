//! Zap and Notch row, measured.

mod common;
use bass_fx::*;
use common::*;
use std::f64::consts::TAU;

/// What becomes of one click.
fn response(sr: f64, s: FilterSettings, seconds: f64) -> Vec<f32> {
    let mut f = Filter::new(sr);
    let mut l = vec![0.0f32; (sr * seconds) as usize];
    l[0] = 0.5;
    let mut r = l.clone();
    for (l, r) in l.chunks_mut(64).zip(r.chunks_mut(64)) {
        f.set(&s);
        f.process(l, r);
    }
    assert_eq!(l, r);
    l
}

/// Loudness in dB and group delay in seconds at a frequency.
fn at(h: &[f32], hz: f64, sr: f64) -> (f64, f64) {
    let (mut a, mut b) = ([0.0; 2], [0.0; 2]);
    for (n, x) in h.iter().enumerate() {
        let (s, c) = (TAU * hz * n as f64 / sr).sin_cos();
        let x = 2.0 * f64::from(*x);
        a = [a[0] + x * c, a[1] - x * s];
        b = [b[0] + n as f64 * x * c, b[1] - n as f64 * x * s];
    }
    let power = a[0] * a[0] + a[1] * a[1];
    (10.0 * power.log10(), (a[0] * b[0] + a[1] * b[1]) / power / sr)
}

#[test]
fn a_zap_is_flat_and_makes_the_notes_at_its_cutoff_late() {
    for sr in [44_100.0, 96_000.0, 192_000.0] {
        for (reso, morph) in [(0.0, 0.0), (0.2, 1.0), (0.5, 0.6), (1.0, 1.0)] {
            let s = FilterSettings { kind: FilterKind::Zap, cutoff: 180.0, reso, morph, ..Default::default() };
            let h = response(sr, s, 3.0);
            for hz in [30.0, 90.0, 180.0, 400.0, 3000.0, 15_000.0] {
                let (level, _) = at(&h, hz, sr);
                assert!(level.abs() < 0.1, "{level:.3} dB at {hz} Hz, reso {reso}, morph {morph}, {sr}");
            }
            let (centre, high) = (at(&h, 180.0, sr).1, at(&h, 5000.0, sr).1);
            println!("reso {reso} morph {morph} at {sr}: {:.1} ms at the cutoff, {:.2} ms at 5 kHz", 1000.0 * centre, 1000.0 * high);
            assert!(high < 0.002);
            if morph == 1.0 {
                assert!(centre > 0.02, "{centre}");
            }
        }
    }
}

#[test]
fn a_notch_row_has_six_gaps_and_the_third_is_at_the_cutoff() {
    let sr = 96_000.0;
    let s = |reso| FilterSettings { kind: FilterKind::NotchRow, cutoff: 800.0, reso, morph: 0.6, ..Default::default() };
    let sharp = response(sr, s(1.0), 0.5);
    for i in -2i32..=3 {
        // At a morph of 60 % they are an octave apart.
        let hz = 800.0 * f64::from(i).exp2();
        let (gap, beside) = (at(&sharp, hz, sr).0, at(&sharp, hz * 1.41, sr).0);
        println!("{hz} Hz: {gap:.1} dB, beside it {beside:.1} dB");
        assert!(gap < -30.0 && beside > -3.0, "{hz} Hz: {gap:.1} and {beside:.1} dB");
    }
    // Without resonance they are shallower and wider.
    let wide = response(sr, s(0.0), 0.5);
    let gap = at(&wide, 800.0, sr).0;
    assert!((-25.0..-9.0).contains(&gap), "{gap}");
    assert!(at(&wide, 800.0 * 1.2, sr).0 < at(&sharp, 800.0 * 1.2, sr).0 - 3.0);
}

/// A sine that is not even touched while the number of sections changes would be silent up here.
#[test]
fn another_number_of_sections_does_not_click() {
    let sr = 96_000.0;
    let mut f = Filter::new(sr);
    let mut l = sine(60.0, 0.5, sr, 96_000);
    let mut r = l.clone();
    for (i, (l, r)) in l.chunks_mut(64).zip(r.chunks_mut(64)).enumerate() {
        let morph = if i > 700 { ((i / 40) % 5) as f32 / 4.0 } else { 0.0 };
        f.set(&FilterSettings { kind: FilterKind::Zap, cutoff: 180.0, reso: 0.3, morph, ..Default::default() });
        f.process(l, r);
    }
    let high = tone_over(&l[48_000..], 4000.0, sr);
    assert!(db(f64::from(high)) < -70.0, "{:.1} dB", db(f64::from(high)));
}

/// The peak of what is over about `hz`.
fn tone_over(x: &[f32], hz: f64, sr: f64) -> f32 {
    let coef = 1.0 - (-TAU * hz / sr).exp() as f32;
    let mut y = x.to_vec();
    for _ in 0..4 {
        let mut low = y[0];
        for v in &mut y {
            low += coef * (*v - low);
            *v -= low;
        }
    }
    peak(&y[2000..])
}
