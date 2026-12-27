//! A whole sample through a machine at once, for a sample editor.
//!
//! ```
//! use grit_engine::{output_frames, render, Job, Model, Settings};
//!
//! let tone: Vec<f32> = (0..48_000).map(|i| (i as f32 * 0.05).sin() * 0.5).collect();
//! let job = Job { settings: Settings { model: Model::Drum12, ..Settings::default() }, stretch: 1.5, semitones: -3.0 };
//! let new = render(&[tone], 48_000.0, &job);
//! assert_eq!(new[0].len(), output_frames(48_000, &job));
//! ```

use crate::converter::{spread, Clock, Conversion, Outlet, Player, Recorder};
use crate::cycle::stretch;
use crate::filter::Coefs;
use crate::kernel::{Kernel, HALF};
use crate::settings::{from_db, Settings};

/// What [`render`] is to do.
///
/// The sample is taken into the machine's memory with [`Job::settings`], stretched there by cycles
/// ([`Settings::cycle`], [`Settings::crossfade`]), and played back at another pitch the way the machine
/// does that. Of the settings, those that only make sense live have no effect: `pitch`, `hold`,
/// `hold_beats`, `stretch` and `mix` (the result is all machine; blend it with the original if wanted).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Job {
    pub settings: Settings,
    /// Length of the result as a part of the original's, the pitch unchanged: 0.25..=4.
    pub stretch: f64,
    /// Pitch change by playing faster or slower, -24..=24 semitones. This changes the length too, as it
    /// did in the machine: 12 semitones up is half as long. To keep the length, multiply `stretch` by
    /// `2^(semitones / 12)`, where that stays within its range.
    pub semitones: f64,
}

impl Default for Job {
    fn default() -> Self {
        Self::new(Settings::default())
    }
}

impl Job {
    /// Through the machine, length and pitch unchanged.
    pub fn new(settings: Settings) -> Self {
        Self { settings, stretch: 1.0, semitones: 0.0 }
    }

    fn sane(&self) -> Self {
        let clean = |v: f64, lo: f64, hi: f64, other: f64| if v.is_finite() { v.clamp(lo, hi) } else { other };
        Self {
            settings: self.settings.sane(),
            stretch: clean(self.stretch, 0.25, 4.0, 1.0),
            semitones: clean(self.semitones, -24.0, 24.0, 0.0),
        }
    }

    /// Samples taken a second; steps played a second; samples from one step to the next.
    fn paces(&self) -> (f64, f64, f64) {
        let taken = self.settings.taken_rate();
        let ratio = (self.semitones / 12.0).exp2();
        let (steps, step) = self.settings.model.playback(self.settings.machine_rate(), taken, ratio);
        (taken, steps, step)
    }
}

/// Frames [`render`] makes out of `frames`: `frames * stretch / 2^(semitones / 12)`, rounded. The home
/// computer can only play at its clock over a whole number, so its results may be a little (under 1 %)
/// longer or shorter than that.
pub fn output_frames(frames: usize, job: &Job) -> usize {
    let job = job.sane();
    let (taken, steps, step) = job.paces();
    (frames as f64 * job.stretch * taken / (steps * step)).round() as usize
}

/// Puts a whole sample through a machine: a new one of [`output_frames`] frames, with as many channels
/// as there were, at the same sample rate.
///
/// One or two channels are treated as the live effect does; further ones come out silent. Channels of
/// different lengths count as filled up with silence. There is no delay to make up for: the beginning
/// stays at the beginning. The same job on the same sample gives the same result to the last bit.
///
/// Not for the audio thread: it allocates, and takes in the order of a hundredth of the sample's time.
pub fn render(channels: &[Vec<f32>], sample_rate: f64, job: &Job) -> Vec<Vec<f32>> {
    let frames = channels.iter().map(Vec::len).max().unwrap_or(0);
    let mut out = vec![vec![0.0; output_frames(frames, job)]; channels.len()];
    if frames == 0 || !(sample_rate.is_finite() && sample_rate > 0.0) {
        return out;
    }
    let job = job.sane();
    let s = &job.settings;
    let kernel = Kernel::new();
    let conversion = Conversion::new(s);
    let (taken, steps, step) = job.paces();

    let mut memory = record(channels, frames, sample_rate, s, &kernel, &conversion);
    if job.stretch != 1.0 {
        let cycle = s.cycle * 0.001 * taken;
        memory = stretch(&memory, job.stretch, cycle, cycle * s.crossfade, &conversion.quantiser);
    }

    let outlet = Outlet::new(s, s.output_filter().map_or(1.0, |(_, hz)| hz), sample_rate);
    let (width, level) = (s.width as f32, s.level.map_or(0.0, from_db) as f32);
    let pace = steps / sample_rate;
    let mut player = Player::default();
    let mut clock = Clock { phase: 1.0 };
    let mut at = 0.0f64;
    for n in 0..out[0].len() + HALF {
        while let Some(ago) = clock.due(pace) {
            clock.taken();
            let value = memory.get(at as usize).copied().unwrap_or([0.0; 2]);
            player.steps.step(&kernel, ago, value);
            at += step;
        }
        clock.frame(pace);
        let frame = spread(player.take(&outlet), width).map(|y| y * level);
        if n >= HALF {
            for (channel, y) in out.iter_mut().zip(frame) {
                channel[n - HALF] = y;
            }
        }
    }
    out
}

/// The sample as the machine has it in its memory.
fn record(channels: &[Vec<f32>], frames: usize, sample_rate: f64, s: &Settings, kernel: &Kernel, c: &Conversion) -> Vec<[f32; 2]> {
    let taken = s.taken_rate();
    let pace = taken / sample_rate;
    let (slope, part) = s.model.info().input;
    let guard = s.guard.then(|| Coefs::new(slope, part * taken, sample_rate));
    let wanted = (frames as f64 * pace).ceil() as usize;
    let mut memory = Vec::with_capacity(wanted + 1);
    let mut recorder = Recorder::default();
    let mut clock = Clock { phase: 1.0 };
    for n in 0..frames + 2 * HALF {
        let at = |c: usize| channels.get(c).and_then(|x| x.get(n)).copied().unwrap_or(0.0);
        let (l, r) = (at(0), if channels.len() > 1 { at(1) } else { at(0) });
        recorder.push(guard.as_ref(), if s.mono { [0.5 * (l + r); 2] } else { [l, r] });
        if n < HALF {
            continue;
        }
        while let Some(ago) = clock.due(pace) {
            clock.taken();
            memory.push(recorder.take(kernel, c, ago, 1.0 / pace));
        }
        clock.frame(pace);
    }
    memory.truncate(wanted);
    memory
}
