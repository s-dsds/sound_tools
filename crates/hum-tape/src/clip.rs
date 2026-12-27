//! What the main thread says of a clip, and what the audio thread needs of it.

use crate::kernel::{stretch, Kernel};
use crate::sound::Sound;
use std::sync::Arc;

/// The fastest a sound is played, in frames of the sound for each frame of the output.
pub const MAX_SPEED: f64 = 16.0;
const MIN_SPEED: f64 = 1.0 / 1024.0;

/// A piece of a sound on the timeline. Where the sound has ended before the clip, or not begun, there is silence.
#[derive(Clone)]
pub struct Clip {
    /// Beats from the start of the song.
    pub start: f64,
    /// Beats.
    pub length: f64,
    pub sound: Arc<dyn Sound>,
    /// Seconds into the sound where the clip begins. In a clip with `reverse` it counts from the end of the sound.
    pub offset: f64,
    /// Linear: 1 is unity.
    pub gain: f32,
    /// Seconds, a straight line up from the clip's start. Two clips that overlap by the length of their fades add up
    /// to one.
    pub fade_in: f64,
    /// Seconds, a straight line down to the clip's end.
    pub fade_out: f64,
    /// Semitones, by playing faster or slower.
    pub pitch: f32,
    /// Plays the sound as if it had been turned round as a whole. See [`turned_offset`].
    pub reverse: bool,
    pub muted: bool,
}

impl Clip {
    /// The sound from its beginning, as it is.
    pub fn new(start: f64, length: f64, sound: Arc<dyn Sound>) -> Self {
        Self {
            start,
            length,
            sound,
            offset: 0.0,
            gain: 1.0,
            fade_in: 0.0,
            fade_out: 0.0,
            pitch: 0.0,
            reverse: false,
            muted: false,
        }
    }
}

/// The offset with which a clip plays the same piece of its sound after `reverse` was switched, on or off.
/// All in seconds: how long the clip lasts at the tempo there, and how long the whole sound is.
pub fn turned_offset(offset: f64, clip_seconds: f64, pitch: f32, sound_seconds: f64) -> f64 {
    sound_seconds - offset - clip_seconds * (f64::from(pitch) / 12.0).exp2()
}

/// A clip in the units of the audio thread: beats on the timeline, frames of the sound within it.
pub(crate) struct Prepared {
    pub start: f64,
    pub end: f64,
    pub sound: Arc<dyn Sound>,
    /// None at a speed of exactly 1, where frames are only copied.
    pub kernel: Option<Arc<Kernel>>,
    pub offset: f64,
    pub speed: f64,
    /// The last frame of a sound that is played backwards.
    pub turned: Option<f64>,
    pub gain: f32,
    /// Frames of the output.
    pub fade_in: f64,
    pub fade_out: f64,
    /// While the list is taken over: a voice plays it already.
    pub claimed: bool,
}

impl Prepared {
    pub fn plays_same_place(&self, other: &Self) -> bool {
        let of = |clip: &Self| (clip.start, clip.offset, clip.speed, clip.turned);
        Arc::ptr_eq(&self.sound, &other.sound) && of(self) == of(other)
    }

    pub fn is_same(&self, other: &Self) -> bool {
        let of = |clip: &Self| (clip.end, clip.gain, clip.fade_in, clip.fade_out);
        self.plays_same_place(other) && of(self) == of(other)
    }
}

/// Makes clips ready for the audio thread and keeps the kernels they share.
pub(crate) struct Workshop {
    sample_rate: f64,
    kernels: Vec<(f64, Arc<Kernel>)>,
}

impl Workshop {
    pub fn new(sample_rate: f64) -> Self {
        Self { sample_rate, kernels: Vec::new() }
    }

    /// Sorted by start; without those that are muted or make no sense.
    pub fn prepare(&mut self, clips: Vec<Clip>) -> Vec<Prepared> {
        let mut prepared: Vec<_> = clips.into_iter().filter_map(|clip| self.clip(clip)).collect();
        prepared.sort_by(|a, b| a.start.total_cmp(&b.start));
        // Kernels of clips that are gone; the audio thread may still hold on to some until its next list.
        self.kernels.retain(|(_, kernel)| Arc::strong_count(kernel) > 1);
        prepared
    }

    fn clip(&mut self, clip: Clip) -> Option<Prepared> {
        let numbers = [clip.start, clip.length, clip.offset, f64::from(clip.gain), f64::from(clip.pitch)];
        if clip.muted || !(clip.length > 0.0) || numbers.iter().any(|x| !x.is_finite()) {
            return None;
        }
        let rate = clip.sound.sample_rate();
        let speed = (rate / self.sample_rate * (f64::from(clip.pitch) / 12.0).exp2()).clamp(MIN_SPEED, MAX_SPEED);
        let as_it_is = (speed - 1.0).abs() < 1e-9;
        let fade = |seconds: f64| if seconds > 0.0 { seconds * self.sample_rate } else { 0.0 };
        Some(Prepared {
            start: clip.start,
            end: clip.start + clip.length,
            offset: (clip.offset * rate).clamp(-1e12, 1e12),
            speed: if as_it_is { 1.0 } else { speed },
            turned: clip.reverse.then_some(clip.sound.frames() as f64 - 1.0),
            gain: clip.gain,
            fade_in: fade(clip.fade_in),
            fade_out: fade(clip.fade_out),
            kernel: (!as_it_is).then(|| self.kernel(speed)),
            sound: clip.sound,
            claimed: false,
        })
    }

    fn kernel(&mut self, speed: f64) -> Arc<Kernel> {
        let stretch = stretch(speed);
        if let Some((_, kernel)) = self.kernels.iter().find(|(s, _)| *s == stretch) {
            return kernel.clone();
        }
        let kernel = Arc::new(Kernel::new(speed));
        self.kernels.push((stretch, kernel.clone()));
        kernel
    }
}
