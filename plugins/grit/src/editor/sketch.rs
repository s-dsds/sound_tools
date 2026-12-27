//! Pictures of what a machine does, made by putting a short test sound through it: for the cards the
//! machines are chosen from, and for the big pictures while there is no sound.

use grit_engine::spectrum::Spectrum;
use grit_engine::{render, Filter, Job, Settings, PICTURE};
use std::f64::consts::TAU;

/// Sample rate of the sketches.
pub const RATE: f64 = 48_000.0;
/// Frames before the picture begins, for the filters to settle.
const LEAD: usize = 2_048;

/// The same moment before, in and after the machine.
#[derive(Clone)]
pub struct Moment {
    pub dry: Vec<f32>,
    pub steps: Vec<f32>,
    pub wet: Vec<f32>,
}

/// Two tones an octave and a fifth apart, one loud, one soft.
fn test_sound() -> Vec<f32> {
    let tone = |hz: f64, t: f64| (TAU * hz * t).sin();
    (0..LEAD + PICTURE)
        .map(|n| {
            let t = n as f64 / RATE;
            (0.62 * tone(750.0, t) + 0.16 * tone(2_250.0, t)) as f32
        })
        .collect()
}

pub fn moment(settings: Settings) -> Moment {
    let sound = test_sound();
    let through = |settings: Settings| {
        let whole = render(std::slice::from_ref(&sound), RATE, &Job::new(settings)).remove(0);
        // The home computer's clock may leave it a frame short.
        let mut part: Vec<f32> = whole.into_iter().skip(LEAD).take(PICTURE).collect();
        part.resize(PICTURE, 0.0);
        part
    };
    let bare = Settings { filter: Filter::Off, dull: false, level: Some(0.0), ..settings };
    let mut wet = through(settings);
    if settings.mix < 1.0 {
        let mix = settings.mix as f32;
        wet.iter_mut().zip(&sound[LEAD..]).for_each(|(w, d)| *w = d + (*w - d) * mix);
    }
    Moment { dry: sound[LEAD..].to_vec(), steps: through(bare), wet }
}

/// Heights in dB of a moment, one for each of `PICTURE / 2 + 1` frequencies.
pub fn heights(spectrum: &mut Spectrum, sound: &[f32]) -> Vec<f32> {
    spectrum.of(sound).into_iter().map(|h| 20.0 * h.max(1e-6).log10()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use grit_engine::Model;

    #[test]
    fn a_sketch_shows_the_steps_and_the_mirror_images() {
        let m = moment(Settings { model: Model::Micro8, ..Settings::default() });
        assert_eq!((m.dry.len(), m.steps.len(), m.wet.len()), (PICTURE, PICTURE, PICTURE));
        let mut spectrum = Spectrum::new(PICTURE);
        let (dry, steps) = (heights(&mut spectrum, &m.dry), heights(&mut spectrum, &m.steps));
        // 16574 - 750 Hz, in steps of 46.9 Hz.
        let image = 337;
        assert!(steps[image] > -40.0 && dry[image] < -80.0, "{} and {}", steps[image], dry[image]);
    }
}
