//! What is drawn of the chosen sample, and what is measured of it. Kept until the sound is another one.

use crate::job::{Job, Now};
use crate::record::part;
use hum_link::Link;
use hum_song::SampleId;
use sample_kit::{Peaks, SampleData};
use sample_ops::{measure, to_db, Channels};
use std::ops::Range;
use std::sync::Arc;

#[derive(Default)]
pub struct Wave {
    of: Option<SampleId>,
    /// None while it is loading.
    pub data: Option<Arc<SampleData>>,
    pub mix: Option<Arc<Peaks>>,
    /// Of left and right alone, once they are made. The engine only has those of the mix.
    pub sides: Vec<Peaks>,
    making: Option<Job<Vec<Peaks>>>,
}

impl Wave {
    /// Asks the engine what the sound is now. `small` is how many frames are looked at without a thread.
    /// True if it is not the one it was.
    pub fn refresh(&mut self, link: &mut dyn Link, id: Option<SampleId>, small: usize) -> bool {
        let data = id.and_then(|id| link.sound(id));
        let same = self.of == id
            && match (&self.data, &data) {
                (Some(old), Some(new)) => Arc::ptr_eq(old, new),
                (None, None) => true,
                _ => false,
            };
        if same {
            if self.mix.is_none() {
                self.mix = id.and_then(|id| link.peaks(id));
            }
            if let Some(Now::Done(sides)) = self.making.as_mut().map(Job::poll) {
                (self.sides, self.making) = (sides, None);
            }
            return false;
        }
        *self = Self { of: id, mix: id.and_then(|id| link.peaks(id)), data, ..Self::default() };
        if let Some(data) = self.data.clone().filter(|data| data.channels().len() > 1) {
            let build = |data: &SampleData, go_on: &dyn Fn(usize) -> bool| -> Option<Vec<Peaks>> {
                data.channels().iter().map(|channel| Peaks::build_while(&[channel], go_on)).collect()
            };
            if data.frames() <= small {
                self.sides = build(&data, &|_| true).unwrap_or_default();
            } else {
                self.making = Some(Job::start(move |progress| {
                    build(&data, &|_| progress(0.0)).ok_or(sample_ops::Cancelled)
                }));
            }
        }
        true
    }

    pub fn is_busy(&self) -> bool {
        self.making.is_some()
    }
}

/// How loud a part is, in dB.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Levels {
    pub peak: f64,
    pub rms: f64,
    /// In LUFS; None for silence.
    pub loudness: Option<f64>,
}

impl Levels {
    fn of(data: &SampleData, range: Range<usize>, progress: sample_ops::Progress) -> Result<Self, sample_ops::Cancelled> {
        let sound = part(data, range);
        let stats = measure::stats(&sound, sound.all(), Channels::ALL);
        let most = |value: &dyn Fn(&measure::Stats) -> f64| stats.iter().map(value).fold(0.0, f64::max);
        let loudness = measure::loudness(&sound, sound.all(), Channels::ALL, progress)?;
        Ok(Self { peak: to_db(most(&|s| s.peak)), rms: to_db(most(&|s| s.rms)), loudness })
    }
}

/// The levels of the selection, measured when it stands still.
#[derive(Default)]
pub struct Measured {
    of: Option<(Arc<SampleData>, Range<usize>)>,
    pub levels: Option<Levels>,
    job: Option<Job<Levels>>,
}

impl Measured {
    pub fn refresh(&mut self, data: &Arc<SampleData>, range: Range<usize>, small: usize) {
        if self.of.as_ref().is_some_and(|(of, at)| Arc::ptr_eq(of, data) && *at == range) {
            if let Some(Now::Done(levels)) = self.job.as_mut().map(Job::poll) {
                (self.levels, self.job) = (Some(levels), None);
            }
            return;
        }
        *self = Self { of: Some((data.clone(), range.clone())), ..Self::default() };
        if range.len() <= small {
            self.levels = Levels::of(data, range, &|_| true).ok();
        } else {
            let data = data.clone();
            self.job = Some(Job::start(move |progress| Levels::of(&data, range, progress)));
        }
    }

    pub fn is_busy(&self) -> bool {
        self.job.is_some()
    }
}
