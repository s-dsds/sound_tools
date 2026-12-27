//! What the machines do to a sound: a sine in, a spectrum out.

mod common;

use common::*;
use grit_engine::filter::Slope;
use grit_engine::settings::DULL_HZ;
use grit_engine::{Filter, Model, Settings, LATENCY};

const FRAMES: usize = 1 << 16;

/// Sixteen bits and no filters: what is left is the clock's doing.
fn bare(model: Model, rate: f64) -> Settings {
    Settings { model, rate: Some(rate), bits: Some(16), guard: false, filter: Filter::Off, ..Settings::default() }
}

#[test]
fn a_rate_leaves_its_mirror_images_with_the_height_of_steps_and_nothing_else() {
    for (rate, hz) in [(26_040.0, 3_000.0), (8_000.0, 1_100.0), (5_100.0, 700.0), (13_333.0, 5_000.0)] {
        let heights = Heights::of(&sine_through(bare(Model::Rack12, rate), hz, 0.7, FRAMES));
        let mut known = vec![hz];
        for k in 1..40 {
            known.extend([f64::from(k) * rate - hz, f64::from(k) * rate + hz]);
        }
        for &image in known.iter().filter(|image| **image < 17_500.0) {
            // Holding a value for the time of a step: sin(x) / x.
            let x = std::f64::consts::PI * image / rate;
            let want = db((0.7 * (x.sin() / x).abs()) as f32);
            let got = heights.at(image);
            assert!((got - want).abs() < 0.1, "rate {rate}: image at {image:.0} is {got:.1} dB, not {want:.1}");
        }
        // The nearest an alias of ours could be: images above half the host's rate, folded.
        let (place, height) = heights.besides(&known, 24_000.0);
        assert!(height < -80.0, "rate {rate}: {height:.1} dB at {place:.0} Hz belongs to nothing");
    }
}

#[test]
fn what_the_rate_cannot_hold_folds_back_unless_the_input_filter_keeps_it_out() {
    let open = Heights::of(&sine_through(bare(Model::Rack12, 10_000.0), 7_000.0, 0.9, FRAMES));
    assert!(open.at(3_000.0) > -8.0, "10 kHz takes 7 kHz for 3: {:.1} dB", open.at(3_000.0));
    let guarded = Settings { guard: true, ..bare(Model::Rack12, 10_000.0) };
    let kept_out = Heights::of(&sine_through(guarded, 7_000.0, 0.9, FRAMES));
    assert!(kept_out.at(3_000.0) < -28.0, "{:.1} dB", kept_out.at(3_000.0));
}

#[test]
fn the_noise_under_a_tone_is_that_of_the_bits() {
    for bits in [6, 8, 10, 12] {
        // Every frame a sample, so that nothing but the bits is in between.
        let settings = Settings { bits: Some(bits), ..bare(Model::Rack12, 48_000.0) };
        // A whole number of periods, so that the tone can be taken out again to the last bit.
        let hz = 1_361.0 * SR / FRAMES as f64;
        let mut tone = sine_through(settings, hz, 0.7, FRAMES);
        let (mut s, mut c) = (0.0, 0.0);
        let angle = |n: usize| std::f64::consts::TAU * hz * n as f64 / SR;
        for (n, x) in tone.iter().enumerate() {
            s += f64::from(*x) * angle(n).sin();
            c += f64::from(*x) * angle(n).cos();
        }
        let scale = 2.0 / tone.len() as f64;
        for (n, x) in tone.iter_mut().enumerate() {
            *x -= (scale * (s * angle(n).sin() + c * angle(n).cos())) as f32;
        }
        let step = 2f64.powi(1 - bits as i32);
        // Holding each value and the end of the band at 0.45 of the rate leave 0.732 of it.
        let (got, want) = (20.0 * rms(&tone).log10(), 10.0 * (0.732 * step * step / 12.0).log10());
        assert!((got - want).abs() < 0.4, "{bits} bits: noise at {got:.1} dB, theory {want:.1}");
    }
}

#[test]
fn an_uneven_clock_makes_the_noise_that_theory_says() {
    // A time that is off by t changes a sine by its slope: 2 pi f t. Even spread over T: T / sqrt 12.
    let settings = Settings { jitter: 0.5, ..bare(Model::Rack12, 48_000.0) };
    let sound = sine_through(settings, 3_000.0, 0.7, FRAMES);
    let noise = (rms(&sound).powi(2) - sine_height(&sound, 3_000.0).powi(2) / 2.0).max(0.0).sqrt();
    // Of even noise, holding each value and the end of the band at 0.45 of the rate leave 0.732.
    let want = std::f64::consts::TAU * 3_000.0 * 0.5 / 48_000.0 / 12f64.sqrt() * 0.7 / 2f64.sqrt() * 0.732f64.sqrt();
    assert!((20.0 * (noise / want).log10()).abs() < 0.3, "{noise:.5} for {want:.5}");
}

fn sine_height(sound: &[f32], hz: f64) -> f64 {
    let (mut s, mut c) = (0.0, 0.0);
    for (n, x) in sound.iter().enumerate() {
        let a = std::f64::consts::TAU * hz * n as f64 / SR;
        s += f64::from(*x) * a.sin();
        c += f64::from(*x) * a.cos();
    }
    2.0 * s.hypot(c) / sound.len() as f64
}

/// How much quieter a tone comes out with `settings` than without any output filter.
fn loss(settings: Settings, hz: f64) -> f64 {
    let open = Settings { filter: Filter::Off, dull: false, ..settings };
    let height = |s: Settings| sine_height(&sine_through(s, hz, 0.5, FRAMES / 2), hz);
    20.0 * (height(settings) / height(open)).log10()
}

#[test]
fn each_machine_has_the_filter_it_is_described_with() {
    let of = |model: Model| Settings { model, bits: Some(16), ..Settings::default() };
    let rack = Settings { rate: Some(20_000.0), ..of(Model::Rack12) };
    assert!((loss(rack, 8_000.0) + 3.0).abs() < 0.3, "the rack's corner is the rate by 2.5: {:.2}", loss(rack, 8_000.0));
    let slower = Settings { rate: Some(10_000.0), ..rack };
    assert!((loss(slower, 4_000.0) + 3.0).abs() < 0.3, "and it follows the rate");
    assert_eq!(loss(of(Model::Drum12), 9_000.0), 0.0, "the drum machine's output is open");
    let micro = of(Model::Micro8);
    assert!((loss(micro, 4_900.0) + 3.0).abs() < 0.3, "{:.2}", loss(micro, 4_900.0));
    let dull = loss(Settings { dull: true, ..micro }, DULL_HZ) - loss(micro, DULL_HZ);
    assert!((dull + 3.0).abs() < 0.3, "the switch adds a corner at 3.3 kHz: {dull:.2}");
    assert_eq!(loss(Settings { dull: true, ..rack }, DULL_HZ), loss(rack, DULL_HZ), "which only this machine has");
    let own = Settings { filter: Filter::Own(Slope::Db24, 2_000.0), ..of(Model::Drum12) };
    assert!((loss(own, 2_000.0) + 3.0).abs() < 0.3 && (loss(own, 4_000.0) + 24.1).abs() < 0.8, "{:.2}", loss(own, 4_000.0));
}

#[test]
fn a_loud_sound_is_clipped_by_the_converter_and_nothing_passes_full_scale() {
    for model in Model::ALL {
        let settings = Settings { model, drive: 24.0, filter: Filter::Off, rate: Some(4_000.0), ..Settings::default() };
        let sound = sine_through(settings, 50.0, 0.9, 9_600);
        let top = sound.iter().fold(0.0f32, |m, x| m.max(x.abs()));
        // The steps' own ringing, as of any band-limited edge, comes on top.
        assert!((0.97..1.13).contains(&top), "{model:?}: {top}");
        assert!(rms(&sound) > 0.9, "{model:?} is nearly square: {}", rms(&sound));
    }
}

#[test]
fn silence_stays_silence_and_only_the_noise_control_makes_noise() {
    for model in Model::ALL {
        let settings = Settings { model, drive: 40.0, jitter: 1.0, pitch: 3.0, ..Settings::default() };
        let silence = [vec![0.0; 9_000], vec![0.0; 9_000]];
        let [l, r] = through(settings, &silence, &[256]);
        assert!(l.iter().chain(&r).all(|x| *x == 0.0), "{model:?}");
        let [l, _] = through(Settings { model, noise: Some(-40.0), filter: Filter::Off, ..Settings::default() }, &silence, &[256]);
        let loud = 20.0 * rms(&l[2_000..]).log10();
        assert!((loud + 40.0).abs() < 3.0, "{model:?}: {loud:.1} dB for -40");
    }
}

#[test]
fn sound_dies_away_to_nothing_after_the_input_stops() {
    for model in Model::ALL {
        let mut input = music(48_000);
        input.iter_mut().for_each(|x| x[12_000..].fill(0.0));
        let [l, r] = through(Settings { model, ..Settings::default() }, &input, &[256]);
        assert!(l[24_000..].iter().chain(&r[24_000..]).all(|x| x.abs() < 1e-9), "{model:?}");
    }
}

#[test]
fn with_the_mix_at_zero_the_input_comes_out_as_it_was_only_later() {
    let input = music(6_000);
    let out = through(Settings { mix: 0.0, ..Settings::default() }, &input, &[100]);
    for (x, y) in input.iter().zip(&out) {
        assert_eq!(x[..6_000 - LATENCY], y[LATENCY..]);
    }
}

#[test]
fn dry_and_wet_are_in_time_so_that_a_mix_does_not_hollow_the_sound() {
    // At the highest rate, 16 bits and no filter, the machine adds half a step of holding, no more.
    let settings = Settings { mix: 0.5, ..bare(Model::Rack12, 48_000.0) };
    for hz in [100.0, 1_000.0, 5_000.0] {
        let height = sine_height(&sine_through(settings, hz, 0.5, 9_600), hz);
        assert!((20.0 * (height / 0.5).log10()).abs() < 0.4, "{hz}: {height}");
    }
}

#[test]
fn mono_and_width_bring_the_channels_together() {
    let input = music(9_600);
    let same = |[l, r]: [Vec<f32>; 2]| l.iter().zip(&r).map(|(l, r)| (l - r).abs()).fold(0.0, f32::max);
    let s = Settings { model: Model::Micro8, ..Settings::default() };
    let wide = same(through(s, &input, &[256]));
    let half = same(through(Settings { width: 0.5, ..s }, &input, &[256]));
    assert!(wide > 0.3 && (half / wide - 0.5).abs() < 0.01);
    assert!(same(through(Settings { width: 0.0, ..s }, &input, &[256])) < 1e-6);
    assert_eq!(same(through(Settings { mono: true, ..s }, &input, &[256])), 0.0);
}
