//! A whole sample through a machine.

mod common;

use common::*;
use grit_engine::{output_frames, render, Filter, Job, Model, Settings, LATENCY};

fn fine(model: Model) -> Settings {
    Settings { model, bits: Some(16), rate: Some(28_000.0), filter: Filter::Off, guard: false, ..Settings::default() }
}

#[test]
fn a_stretch_changes_the_length_and_not_the_pitch() {
    let tone = sine(440.0, 0.8, 48_000);
    for model in Model::ALL {
        for stretch in [0.25, 0.5, 0.8, 1.0, 1.37, 2.0, 4.0] {
            let job = Job { stretch, ..Job::new(fine(model)) };
            let out = render(&[tone.clone()], SR, &job);
            let frames = 48_000.0 * stretch;
            assert!((out[0].len() as f64 - frames).abs() < 1.0, "{model:?} times {stretch}: {}", out[0].len());
            let off = cents(pitch(&out[0]), 440.0);
            assert!(off.abs() < 2.0, "{model:?} times {stretch}: {off:.1} cents off");
            let (whole, end) = (rms(&out[0]), rms(&out[0][out[0].len() - 2_000..]));
            assert!(whole > 0.4 && end > 0.3, "{model:?} times {stretch}: sound to the end, {whole:.2} and {end:.2}");
        }
    }
}

#[test]
fn what_happens_in_the_sample_happens_at_the_stretched_time() {
    // Loud from a quarter to a half.
    let tone: Vec<f32> = sine(300.0, 0.8, 48_000).iter().enumerate().map(|(n, x)| if (12_000..24_000).contains(&n) { *x } else { 0.0 }).collect();
    for stretch in [0.5, 3.0] {
        let out = render(&[tone.clone()], SR, &Job { stretch, ..Job::new(fine(Model::Rack12)) });
        let at = |part: f64| (part * out[0].len() as f64) as usize;
        let parts = [rms(&out[0][..at(0.2)]), rms(&out[0][at(0.3)..at(0.45)]), rms(&out[0][at(0.56)..])];
        assert!(parts[0] < 0.01 && parts[1] > 0.45 && parts[2] < 0.01, "times {stretch}: {parts:?}");
    }
}

#[test]
fn a_pitch_change_plays_faster_or_slower_as_the_machine_does() {
    let tone = sine(440.0, 0.8, 48_000);
    for model in Model::ALL {
        for semitones in [-12.0, -5.0, 3.0, 12.0] {
            let job = Job { semitones, ..Job::new(fine(model)) };
            let out = render(&[tone.clone()], SR, &job);
            let ratio = (semitones / 12.0f64).exp2();
            let allowed = match model {
                Model::Micro8 => 14.0,
                // Its own new tones pull a little at the measurement.
                Model::Drum12 => 3.0,
                _ => 0.5,
            };
            let off = cents(pitch(&out[0]), 440.0 * ratio);
            assert!(off.abs() < allowed, "{model:?} by {semitones}: {off:.2} cents off");
            assert!((out[0].len() as f64 * ratio / 48_000.0 - 1.0).abs() < 0.008, "{model:?} by {semitones}: {}", out[0].len());
            assert_eq!(out[0].len(), output_frames(48_000, &job));
            assert!(rms(&out[0][out[0].len() - 1_000..]) > 0.4, "the length fits the sound");
        }
    }
}

#[test]
fn only_the_drum_machine_makes_new_tones_when_it_changes_the_pitch() {
    // The others move their mirror images with the pitch; dropping samples adds what belongs to neither.
    let tone = sine(1_000.0, 0.8, 80_000);
    let worst = |model: Model| {
        let job = Job { semitones: 5.0, ..Job::new(Settings { rate: Some(26_040.0), ..fine(model) }) };
        let new = 1_000.0 * (5.0 / 12.0f64).exp2();
        let sound = render(&[tone.clone()], SR, &job).remove(0);
        Heights::of(&sound[1_000..1_000 + 32_768]).besides(&[new], 12_000.0).1
    };
    assert!(worst(Model::Rack12) < -75.0, "{:.1}", worst(Model::Rack12));
    assert!(worst(Model::Drum12) > -40.0, "{:.1}", worst(Model::Drum12));
}

#[test]
fn it_sounds_like_the_live_effect() {
    let input = music(48_000);
    for model in Model::ALL {
        let settings = Settings { model, drive: 6.0, level: Some(-3.0), width: 0.7, ..Settings::default() };
        let live = through(settings, &input, &[512]);
        let whole = render(&input, SR, &Job::new(settings));
        for (live, whole) in live.iter().zip(&whole) {
            let apart: Vec<f32> = live[LATENCY + 2_000..].iter().zip(&whole[2_000..]).map(|(a, b)| a - b).collect();
            // The clocks begin at different places between two frames, so not to the bit.
            let db = 20.0 * (rms(&apart) / rms(whole)).log10();
            assert!(db < -18.0, "{model:?}: {db:.1} dB apart");
        }
    }
}

#[test]
fn odd_samples_come_out_as_they_should() {
    let job = Job { stretch: 2.0, ..Job::default() };
    assert!(render(&[], SR, &job).is_empty());
    assert_eq!(render(&[vec![]], SR, &job), [Vec::<f32>::new()]);
    assert_eq!(render(&[vec![0.5]], SR, &job)[0].len(), 2);
    let uneven = render(&[vec![0.5; 900], vec![0.5; 300]], SR, &Job::default());
    assert_eq!((uneven[0].len(), uneven[1].len()), (900, 900));
    let silent = render(&[vec![0.0; 5_000], vec![0.0; 5_000]], 44_100.0, &job);
    assert!(silent.iter().flatten().all(|x| *x == 0.0));
    let mad = Job { settings: Settings::default(), stretch: f64::NAN, semitones: f64::INFINITY };
    assert_eq!(render(&[vec![0.5; 900]], SR, &mad)[0].len(), 900);
    assert_eq!(output_frames(1_000, &Job { stretch: 99.0, ..Job::default() }), 4_000, "held to its range");
}
