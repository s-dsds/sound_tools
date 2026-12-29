//! What it does to the sound: nothing at rest, no clicks, two bands apart.

mod common;
use common::*;
use duck_engine::params::*;
use duck_engine::{curve, Duck, Settings};

fn one_kick(frames: usize, at: usize) -> Vec<f32> {
    let mut key = vec![0.0; frames];
    put(&mut key, at, &kick(0.0, 0.05, SR));
    key
}

#[test]
fn without_a_duck_the_two_bands_are_the_input_bit_by_bit() {
    for sr in [44_100.0, 48_000.0, 96_000.0, 192_000.0] {
        let x = [noise(30_000, -3.0, 1), noise(30_000, -3.0, 2)];
        for split in [80.0, 150.0, 500.0] {
            let y = run(&Settings::default().with(SPLIT, split), &x, None, None, sr);
            for ch in 0..2 {
                assert!(y[ch][..] == x[ch][..y[ch].len()], "{sr} Hz, split at {split}");
            }
        }
    }
}

#[test]
fn a_duck_of_no_depth_and_a_mix_of_nothing_are_the_input_too() {
    let (x, key) = ([noise(30_000, -3.0, 1), noise(30_000, -3.0, 2)], one_kick(30_000, 5000));
    let flat = Settings::default().with(LOW.depth, 0.0).with(HIGH.depth, 0.0);
    for s in [flat, flat.with(SPLIT_ON, 0.0), Settings::default().with(MIX, 0.0)] {
        let y = run(&s, &x, Some(&key), None, SR);
        assert!(y[0][..] == x[0][..y[0].len()]);
    }
}

#[test]
fn after_a_duck_it_is_the_input_again_bit_by_bit() {
    let (x, key) = ([noise(48_000, -3.0, 1), noise(48_000, -3.0, 2)], one_kick(48_000, 5000));
    let y = run(&Settings::default(), &x, Some(&key), None, SR);
    let changed: Vec<usize> = (0..y[0].len()).filter(|i| y[0][*i] != x[0][*i]).collect();
    let (first, last) = (changed[0], *changed.last().unwrap());
    println!("changed from {:.2} ms before the kick to {:.1} ms after it", (5000 - first) as f64 / 48.0, (last - 5000) as f64 / 48.0);
    assert!(first > 5000 - 240 && last < 5000 + 130 * 48);
}

#[test]
fn a_held_sine_has_no_more_over_1_khz_than_its_curve_puts_there() {
    let frames = 48_000;
    let key = one_kick(frames, 20_000);
    for (fall, back, stay) in [(3.0, 90.0, 20.0), (3.0, 60.0, 0.0), (5.0, 90.0, 20.0), (2.0, 90.0, 20.0)] {
        let s = Settings::default().with(SPLIT_ON, 0.0).with(FALL, fall).with(LOW.back, back).with(LOW.stay, stay);
        let mut worst: f64 = -200.0;
        let g = gain_curve(&s, frames, Some(&key), None, SR);
        // Where in its wave the sine is caught does matter.
        for phase in 0..8 {
            let w = |i: usize| (std::f64::consts::TAU * (50.0 * i as f64 / SR + f64::from(phase) / 16.0)).sin();
            let x: Vec<f32> = (0..frames).map(|i| w(i) as f32).collect();
            let y: Vec<f64> = run(&s, &same(x), Some(&key), None, SR)[0].iter().map(|v| f64::from(*v)).collect();
            let top = |x: &[f64]| above(x, 1000.0, SR)[4000..40_000].iter().fold(0.0f64, |m, v| m.max(v.abs()));
            worst = worst.max(db(top(&y)));
            // Multiplied by the drawn curve and nothing else.
            let start = beginnings(&g)[0] - 1;
            let ms = |v: f32| f64::from(v) * 48.0;
            let ideal = |i: usize| w(i) * (1.0 - curve::closed_at(i as f64 - start as f64, ms(fall), ms(stay), ms(back), f64::from(0.3f32)));
            let off = (0..y.len()).map(|i| (y[i] - if i <= start || i as f64 > start as f64 + ms(fall + stay + back) { w(i) } else { ideal(i) }).abs());
            let off = off.fold(0.0, f64::max);
            assert!(off < 1e-4, "{fall} {back}: {off}");
        }
        println!("fall {fall} ms, back {back} ms: {worst:.1} dB under the note's peak over 1 kHz");
        assert!(worst < if fall >= 3.0 { -60.0 } else { -45.0 }, "{fall}: {worst:.1}");
    }
}

#[test]
fn at_the_bottom_the_low_band_is_gone_and_the_high_band_stands_where_it_was_set() {
    // Held down for long, so that single tones can be measured.
    let s = Settings::default().with(LENGTHS, 1.0).with(LOW.stay_beats, 2.0).with(HIGH.stay_beats, 2.0);
    let key = one_kick(60_000, 5000);
    let through = |s: &Settings, freq: f64| {
        let y = run(s, &same(sine(freq, 0.0, 60_000, SR)), Some(&key), None, SR);
        db(tone(&y[0][14_000..46_000], freq, SR))
    };
    for freq in [30.0, 43.65, 50.0, 60.0, 100.0, 150.0, 200.0, 300.0, 600.0, 1000.0, 8000.0] {
        println!("{freq} Hz: {:.1} dB, with the high band left alone {:.1}, the high band gone {:.1}", through(&s, freq),
            through(&s.with(HIGH.depth, 0.0), freq), through(&s.with(LOW.depth, 0.0).with(HIGH.depth, 60.0), freq));
    }
    assert!(through(&s, 43.65) < -35.0 && through(&s, 50.0) < -30.0);
    assert!((through(&s, 1000.0) + 5.0).abs() < 0.1 && (through(&s, 8000.0) + 5.0).abs() < 0.05);
    let whole = s.with(SPLIT_ON, 0.0);
    assert!(run(&whole, &same(sine(300.0, 0.0, 60_000, SR)), Some(&key), None, SR)[0][14_000..46_000].iter().all(|v| *v == 0.0));
}

#[test]
fn the_bands_come_back_in_their_own_time() {
    let s = Settings::default().with(LOW.back, 60.0).with(HIGH.back, 300.0).with(HIGH.depth, 20.0);
    let key = one_kick(60_000, 5000);
    let level = |freq: f64, ms: usize| {
        let y = run(&s, &same(sine(freq, 0.0, 60_000, SR)), Some(&key), None, SR);
        db(peak(&y[0][5000 + ms * 48..5000 + (ms + 25) * 48]))
    };
    assert!(level(40.0, 90) > -0.5 && level(3000.0, 90) < -6.0, "{} {}", level(40.0, 90), level(3000.0, 90));
}

#[test]
fn silence_stays_silence_and_a_tail_ends_in_exact_zeros() {
    let key = one_kick(200_000, 5000);
    let y = run(&Settings::default(), &same(vec![0.0; 200_000]), Some(&key), None, SR);
    assert!(y[0].iter().all(|v| *v == 0.0), "the key is not heard");
    let mut x = sine(60.0, 0.0, 200_000, SR);
    x[5500..].fill(0.0);
    let y = run(&Settings::default(), &same(x), Some(&key), None, SR);
    assert!(y[0][30_000..].iter().all(|v| *v == 0.0));
}

#[test]
fn the_key_alone_on_one_side_ducks_both() {
    let (x, key) = (same(vec![1.0; 20_000]), one_kick(20_000, 5000));
    let mut duck = Duck::new(SR);
    duck.set(&Settings::default().with(SPLIT_ON, 0.0));
    let [mut l, mut r] = x;
    duck.process(&mut l, &mut r, Some([&vec![0.0; 20_000], &key]), &Default::default());
    assert!(l == r && l.contains(&0.0));
}
