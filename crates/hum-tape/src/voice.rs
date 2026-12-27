//! One clip that sounds.

use crate::clip::{Prepared, MAX_SPEED};
use crate::kernel::Kernel;
use crate::sound::Reading;
use std::ops::Range;

/// Frames that are worked on at once.
pub(crate) const PIECE: usize = 128;
/// Room for a piece at the highest speed, with the frames that the widest kernel needs around it.
const ROOM: usize = (PIECE + 2 * 32 + 4) * MAX_SPEED as usize;

/// Memory for one voice at a time.
pub(crate) struct Scratch {
    source: [Vec<f32>; 2],
    values: [[f32; PIECE]; 2],
    level: [f32; PIECE],
}

impl Scratch {
    pub fn new() -> Self {
        Self { source: [vec![0.0; ROOM], vec![0.0; ROOM]], values: [[0.0; PIECE]; 2], level: [0.0; PIECE] }
    }
}

/// The settings of the tape that a voice needs.
#[derive(Clone, Copy)]
pub(crate) struct Settings {
    pub reading: Reading,
    /// Frames of the short fades that keep cuts from clicking. At least `PIECE`.
    pub cut: u32,
}

#[derive(Clone, Copy)]
pub(crate) struct Voice {
    /// Which of the tape's two lists the clip is in, and where.
    pub list: usize,
    pub clip: usize,
    /// Frames played since the clip's start.
    at: i64,
    /// Frames until the clip's end.
    left: i64,
    /// Where in the sound the clip's first frame is.
    place: f64,
    /// Frames into the short fade at the start; `cut` when it is over.
    attack: u32,
    /// Frames left of the short fade at the end, once the clip was cut off.
    release: Option<u32>,
    /// The level of a clip whose sound is late, in frames of a short fade. None before the first look.
    gate: Option<u32>,
    /// The level of the long fade at the end, which must not leap when the tempo moves the end.
    fade_out: Option<f64>,
}

impl Voice {
    /// `at` frames after the clip's start, `left` before its end.
    pub fn new((list, clip): (usize, usize), at: i64, left: i64, place: f64, settings: Settings) -> Self {
        // The start of a clip is as sharp as it was cut. Only one that begins in its middle fades in.
        let attack = if at == 0 { settings.cut } else { 0 };
        Self { list, clip, at, left, place, attack, release: None, gate: None, fade_out: None }
    }

    /// Goes on at the same place of the sound with other settings, while this one fades out.
    pub fn successor(&self, clip: (usize, usize), left: i64) -> Self {
        Self { list: clip.0, clip: clip.1, left, attack: 0, release: None, fade_out: None, ..*self }
    }

    pub fn release(&mut self, settings: Settings) {
        self.release.get_or_insert(settings.cut);
    }

    pub fn is_released(&self) -> bool {
        self.release.is_some()
    }

    /// Frames of the short fade that are left; none of it has gone for a voice that is not released.
    pub fn release_left(&self) -> u32 {
        self.release.unwrap_or(u32::MAX)
    }

    pub fn is_over(&self) -> bool {
        self.release.map_or(self.left <= 0, |left| left == 0)
    }

    /// The clip's end has moved, since the tempo has.
    pub fn retime(&mut self, left: i64, settings: Settings) {
        let cut = i64::from(settings.cut);
        // An end that suddenly is this near would be a cut.
        if left <= 0 || (left < cut && self.left - left > cut / 2) {
            self.release(settings);
        }
        self.left = left;
    }

    /// Frames of the clip that are going to sound, with some to spare for a short fade.
    pub fn upcoming(&self, settings: Settings) -> (i64, i64) {
        let left = self.release.map_or(self.left + i64::from(settings.cut), i64::from);
        (self.at, self.at + left)
    }

    pub fn place(&self) -> f64 {
        self.place
    }

    /// Adds the next frames to `out`. Returns how many should have sounded and were not ready.
    pub fn render(&mut self, clip: &Prepared, out: [&mut [f32]; 2], scratch: &mut Scratch, settings: Settings) -> usize {
        let [left, right] = out;
        let mut missed = 0;
        let mut done = 0;
        while done < left.len() && !self.is_over() {
            let until_over = self.release.map_or(self.left, i64::from);
            let len = PIECE.min(left.len() - done).min(until_over as usize);
            let out = [&mut left[done..done + len], &mut right[done..done + len]];
            missed += self.piece(clip, out, scratch, settings);
            done += len;
        }
        missed
    }

    fn piece(&mut self, clip: &Prepared, out: [&mut [f32]; 2], scratch: &mut Scratch, settings: Settings) -> usize {
        let len = out[0].len();
        let next = self.at..self.at + len as i64;
        let ready = settings.reading == Reading::Waiting || self.is_ready(clip, len, settings);
        let gate = self.gate.unwrap_or(if ready { settings.cut } else { 0 });
        let frames = clip.frames(self.place, next.clone());
        let silent = frames.end <= 0 || frames.start >= clip.sound.frames();
        let late = gate == 0 && !ready;

        let mut missed = if late { len } else { 0 };
        self.levels(clip, &mut scratch.level[..len], gate, ready, settings);
        if !late && !silent {
            let stereo = clip.sound.channels() > 1;
            let count = (frames.end - frames.start) as usize;
            let [first, second] = &mut scratch.source;
            missed = if stereo {
                clip.sound.read(frames.start, &mut [&mut first[..count], &mut second[..count]], settings.reading)
            } else {
                clip.sound.read(frames.start, &mut [&mut first[..count]], settings.reading)
            };
            // Counted in frames of the sound so far.
            missed = missed.min(len);
            for (channel, out) in out.into_iter().enumerate() {
                let source = usize::from(stereo && channel == 1);
                if source == channel {
                    let from = &scratch.source[source][..count];
                    clip.values(self.place, next.clone(), frames.start, from, &mut scratch.values[source]);
                }
                let values = scratch.values[source].iter().zip(&scratch.level);
                out.iter_mut().zip(values).for_each(|(out, (value, level))| *out += value * level);
            }
        }
        self.at += len as i64;
        self.left -= len as i64;
        missed
    }

    /// Looks one short fade ahead: a sound that is going to be late can still end softly.
    fn is_ready(&self, clip: &Prepared, len: usize, settings: Settings) -> bool {
        let ahead = len as i64 + i64::from(settings.cut);
        let ahead = if self.is_released() { len as i64 } else { ahead.min(self.left) };
        clip.sound.ready(clip.frames(self.place, self.at..self.at + ahead))
    }

    /// The product of the clip's gain and all fades, for each frame; moves the short fades on.
    fn levels(&mut self, clip: &Prepared, levels: &mut [f32], gate: u32, ready: bool, settings: Settings) {
        levels.fill(clip.gain);
        let cut = f64::from(settings.cut);
        if (self.at as f64) < clip.fade_in {
            for (i, level) in levels.iter_mut().enumerate() {
                *level *= (((self.at + i as i64) as f64 + 0.5) / clip.fade_in).min(1.0) as f32;
            }
        }
        if clip.fade_out > 0.0 {
            // Exactly the line, unless a change of tempo moved it. Then at most as steep as a short fade.
            let steepest = 1.01 / clip.fade_out.min(cut);
            for (i, level) in levels.iter_mut().enumerate() {
                let line = (((self.left - i as i64) as f64 - 0.5) / clip.fade_out).clamp(0.0, 1.0);
                let before = self.fade_out.unwrap_or(line);
                let now = if (line - before).abs() <= steepest { line } else { before + steepest.copysign(line - before) };
                self.fade_out = Some(now);
                *level *= now as f32;
            }
        }
        if self.attack < settings.cut {
            for level in levels.iter_mut() {
                *level *= ((f64::from(self.attack) + 0.5) / cut).min(1.0) as f32;
                self.attack = (self.attack + 1).min(settings.cut);
            }
        }
        if let Some(left) = &mut self.release {
            for level in levels.iter_mut() {
                *level *= ((f64::from(*left) - 0.5) / cut).max(0.0) as f32;
                *left = left.saturating_sub(1);
            }
        }
        let mut gate = gate;
        if gate < settings.cut || !ready {
            for level in levels.iter_mut() {
                gate = if ready { (gate + 1).min(settings.cut) } else { gate.saturating_sub(1) };
                *level *= (f64::from(gate) / cut) as f32;
            }
        }
        self.gate = Some(gate);
    }
}

impl Prepared {
    /// The place in the sound of a frame of the clip.
    fn place_of(&self, place: f64, frame: i64) -> f64 {
        let along = place + frame as f64 * self.speed;
        self.turned.map_or(along, |last| last - along)
    }

    /// The frames of the sound that these frames of the clip are made of.
    pub fn frames(&self, place: f64, of: Range<i64>) -> Range<i64> {
        let (a, b) = (self.place_of(place, of.start), self.place_of(place, of.end - 1));
        let half = self.kernel.as_ref().map_or(0, |kernel| kernel.half() as i64);
        a.min(b).floor() as i64 - (half - 1).max(0)..a.max(b).floor() as i64 + half + 1
    }

    /// Works the frames of the clip out of those of the sound, which begin with the frame `first`.
    fn values(&self, place: f64, of: Range<i64>, first: i64, source: &[f32], out: &mut [f32]) {
        let len = (of.end - of.start) as usize;
        match (&self.kernel, self.turned) {
            (None, None) => out[..len].copy_from_slice(&source[..len]),
            (None, Some(_)) => out[..len].iter_mut().zip(source[..len].iter().rev()).for_each(|(out, x)| *out = *x),
            (Some(kernel), _) => self.between(kernel, place, of, first, source, out),
        }
    }

    fn between(&self, kernel: &Kernel, place: f64, of: Range<i64>, first: i64, source: &[f32], out: &mut [f32]) {
        for (frame, out) in of.zip(out) {
            let at = self.place_of(place, frame);
            let whole = at.floor();
            let from = whole as i64 - (kernel.half() as i64 - 1) - first;
            *out = kernel.at(&source[from as usize..], at - whole);
        }
    }

    /// Asks the sound to have the frames `from..to` of the clip ready that are within `ahead` frames from `now`.
    pub fn want(&self, place: f64, now: i64, end: i64, urgent: i64, ahead: i64) {
        let (start, soon, last) = (now.max(0), (now + urgent).min(end), (now + ahead).min(end));
        if start < soon {
            self.sound.want(self.frames(place, start..soon), true);
        }
        let rest = start.max(soon);
        if rest < last {
            self.sound.want(self.frames(place, rest..last), false);
        }
    }
}
