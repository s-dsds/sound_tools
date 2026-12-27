//! Peaks of big sounds: built in pieces, corrected after an edit, and kept in a small file next to
//! the sound so that it can be drawn at once the next time.

use crate::sample::Peaks;
use std::ffi::OsString;
use std::io::{self, Write};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

/// Frames between two questions whether to go on.
const PIECE: usize = 1 << 20;
const MAGIC: &[u8; 8] = b"SKPEAKS1";
const HEADER: usize = 48;
/// Steps of a stored peak at full scale.
const STEPS: f32 = 32_767.0;

/// Peaks of a sound that comes in pieces, of any length each.
#[derive(Default)]
pub struct PeaksBuilder {
    level: Vec<[f32; 2]>,
    frames: usize,
}

impl PeaksBuilder {
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds the next frames. Several channels are mixed; give one alone for peaks of its own.
    pub fn push(&mut self, channels: &[&[f32]]) {
        let frames = channels.iter().map(|c| c.len()).min().unwrap_or(0);
        let mut at = 0;
        while at < frames {
            let filled = self.frames % Peaks::BASE;
            let end = (at + Peaks::BASE - filled).min(frames);
            let mut entry = if filled == 0 { [f32::MAX, f32::MIN] } else { self.level.pop().unwrap_or([f32::MAX, f32::MIN]) };
            extend(&mut entry, channels, at..end);
            self.level.push(entry);
            self.frames += end - at;
            at = end;
        }
    }

    pub fn frames(&self) -> usize {
        self.frames
    }

    /// The peaks so far, to draw a sound while it is still coming in.
    pub fn so_far(&self) -> Peaks {
        Peaks::from_base(self.level.clone(), self.frames)
    }

    pub fn finish(self) -> Peaks {
        Peaks::from_base(self.level, self.frames)
    }
}

/// Widens `entry` by the frames `range`, mixed like [`Peaks::build`] mixes them.
fn extend(entry: &mut [f32; 2], channels: &[&[f32]], range: Range<usize>) {
    let [lo, hi] = entry;
    let mut take = |v: f32| {
        *lo = lo.min(v);
        *hi = hi.max(v);
    };
    if let [only] = channels {
        only[range].iter().for_each(|&v| take(v));
        return;
    }
    let scale = 1.0 / channels.len().max(1) as f32;
    range.for_each(|i| take(channels.iter().map(|c| c[i]).sum::<f32>() * scale));
}

impl Peaks {
    /// Peaks of the mix of `channels` (or of one channel alone), as long as `go_on` agrees: it is
    /// told the frames done, about every million. None once it refuses.
    pub fn build_while(channels: &[&[f32]], go_on: &dyn Fn(usize) -> bool) -> Option<Peaks> {
        let frames = channels.iter().map(|c| c.len()).min().unwrap_or(0);
        let mut builder = PeaksBuilder { level: Vec::with_capacity(frames.div_ceil(Self::BASE)), frames: 0 };
        while builder.frames < frames {
            let from = builder.frames;
            let to = (from + PIECE).min(frames);
            let piece: Vec<&[f32]> = channels.iter().map(|c| &c[from..to]).collect();
            builder.push(&piece);
            if !go_on(to) {
                return None;
            }
        }
        Some(builder.finish())
    }

    /// Corrects the peaks after the frames `range` of the same channels changed in place. When the
    /// length changed as well, everything from `range.start` on is worked out again.
    pub fn update(&mut self, channels: &[&[f32]], range: Range<usize>) {
        let frames = channels.iter().map(|c| c.len()).min().unwrap_or(0);
        let first = (range.start / Self::BASE).min(self.base().len());
        let entries = |first: usize, end: usize| {
            (first..end)
                .map(|e| {
                    let mut entry = [f32::MAX, f32::MIN];
                    extend(&mut entry, channels, e * Self::BASE..((e + 1) * Self::BASE).min(frames));
                    entry
                })
                .collect::<Vec<_>>()
        };
        if frames == self.frames() {
            let end = range.end.min(frames).div_ceil(Self::BASE);
            if first < end {
                self.replace_base(first, &entries(first, end));
            }
        } else {
            // The last entry that is kept must have been a full one.
            let first = first.min(self.frames() / Self::BASE).min(frames / Self::BASE);
            let mut level = self.base()[..first].to_vec();
            level.extend(entries(first, frames.div_ceil(Self::BASE)));
            *self = Peaks::from_base(level, frames);
        }
    }
}

/// The peaks of a file as they were kept: one set per channel, and what is needed to draw them
/// before the sound itself is decoded.
pub struct KeptPeaks {
    pub sample_rate: f64,
    pub channels: Vec<Peaks>,
}

/// Where the peaks of the sound file `sound` are kept: next to it, with `.peaks` after its name.
pub fn kept_path(sound: &Path) -> PathBuf {
    let mut name = OsString::from(sound.as_os_str());
    name.push(".peaks");
    PathBuf::from(name)
}

/// Keeps peaks (all of one length) for `sound`: about 60 KB per million frames of a channel. It also
/// remembers the size and date of the sound, so that a changed file is noticed.
pub fn keep(sound: &Path, sample_rate: f64, channels: &[Peaks]) -> io::Result<()> {
    let (size, date) = stamp(sound)?;
    let frames = channels.first().map_or(0, Peaks::frames);
    if channels.iter().any(|p| p.frames() != frames) {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "channels of different lengths"));
    }
    crate::files::replace(&kept_path(sound), |file| {
        let mut out = io::BufWriter::with_capacity(1 << 18, file);
        out.write_all(MAGIC)?;
        out.write_all(&size.to_le_bytes())?;
        out.write_all(&date.to_le_bytes())?;
        out.write_all(&sample_rate.to_le_bytes())?;
        out.write_all(&(frames as u64).to_le_bytes())?;
        out.write_all(&(channels.len() as u64).to_le_bytes())?;
        for peaks in channels {
            // Steps of 16 bit under the loudest peak, rounded outwards: nothing is drawn smaller than it is.
            let top = peaks.base().iter().flatten().filter(|v| v.is_finite()).fold(0.0f32, |m, v| m.max(v.abs()));
            out.write_all(&top.to_le_bytes())?;
            let scale = if top > 0.0 { STEPS / top } else { 0.0 };
            for [lo, hi] in peaks.base() {
                out.write_all(&((lo * scale).floor() as i16).to_le_bytes())?;
                out.write_all(&((hi * scale).ceil() as i16).to_le_bytes())?;
            }
        }
        out.flush()
    })
}

/// The peaks kept for `sound`, unless there are none, the sound has changed since, or the file is
/// damaged.
pub fn kept(sound: &Path) -> Option<KeptPeaks> {
    let bytes = std::fs::read(kept_path(sound)).ok()?;
    let head = bytes.get(..HEADER)?;
    let number = |at: usize| Some(u64::from_le_bytes(head.get(at..at + 8)?.try_into().ok()?));
    if &head[..8] != MAGIC || (number(8)?, number(16)?) != stamp(sound).ok()? {
        return None;
    }
    let sample_rate = f64::from_bits(number(24)?);
    let frames = usize::try_from(number(32)?).ok()?;
    let count = usize::try_from(number(40)?).ok()?;
    let each = frames.div_ceil(Peaks::BASE).checked_mul(4)?.checked_add(4)?;
    if !(sample_rate > 0.0) || count == 0 || bytes.len() != each.checked_mul(count)?.checked_add(HEADER)? {
        return None;
    }
    let channels = bytes[HEADER..]
        .chunks_exact(each)
        .map(|part| {
            let step = f32::from_le_bytes([part[0], part[1], part[2], part[3]]) / STEPS;
            let value = |b: &[u8]| f32::from(i16::from_le_bytes([b[0], b[1]])) * step;
            Peaks::from_base(part[4..].chunks_exact(4).map(|e| [value(&e[..2]), value(&e[2..])]).collect(), frames)
        })
        .collect();
    Some(KeptPeaks { sample_rate, channels })
}

/// Size and date (in nanoseconds) of a file.
fn stamp(path: &Path) -> io::Result<(u64, u64)> {
    let about = std::fs::metadata(path)?;
    let date = about.modified()?.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_nanos() as u64);
    Ok((about.len(), date))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sample::SampleData;

    fn sound(n: usize) -> SampleData {
        let wave = |k: usize| (0..n).map(|i| ((i * k % 1009) as f32 / 504.0 - 1.0) * (i % 5000) as f32 / 5000.0).collect();
        SampleData::new(vec![wave(37), wave(71)], 44_100.0)
    }

    fn slices(s: &SampleData) -> Vec<&[f32]> {
        s.channels().iter().map(Vec::as_slice).collect()
    }

    /// Compares every level of two pyramids through what they answer.
    fn assert_same(a: &Peaks, b: &Peaks, within: f32) {
        assert_eq!(a.frames(), b.frames());
        for per_px in [1.0, 300.0, 1100.0, 5000.0, 20_000.0] {
            let mut at = 0.0;
            while at < a.frames() as f64 {
                let (x, y) = (a.range(at, at + per_px, per_px), b.range(at, at + per_px, per_px));
                assert!((x[0] - y[0]).abs() <= within && (x[1] - y[1]).abs() <= within, "{at} at {per_px}: {x:?}, {y:?}");
                at += per_px.max(64.0);
            }
        }
    }

    #[test]
    fn pieces_of_any_length_give_the_peaks_of_the_whole() {
        let s = sound(200_001);
        let mut builder = PeaksBuilder::new();
        let mut at = 0;
        for len in [1, 63, 64, 65, 0, 1000, 77_777, usize::MAX] {
            let end = at + len.min(s.frames() - at);
            builder.push(&slices(&s).iter().map(|c| &c[at..end]).collect::<Vec<_>>());
            at = end;
            assert_eq!(builder.so_far().frames(), at);
        }
        assert_same(&builder.finish(), &Peaks::build(&s), 0.0);
        assert_same(&Peaks::build_while(&slices(&s), &|_| true).unwrap(), &Peaks::build(&s), 0.0);
        assert_eq!(PeaksBuilder::new().finish().range(0.0, 1.0, 1.0), [0.0; 2]);
    }

    #[test]
    fn building_tells_how_far_it_is_and_stops_when_told() {
        let long = vec![0.5f32; 3 * PIECE + 5];
        let seen = std::cell::RefCell::new(Vec::new());
        assert!(Peaks::build_while(&[&long], &|n| { seen.borrow_mut().push(n); true }).is_some());
        assert_eq!(*seen.borrow(), [PIECE, 2 * PIECE, 3 * PIECE, long.len()]);
        assert!(Peaks::build_while(&[&long], &|n| n < 2 * PIECE).is_none());
    }

    #[test]
    fn an_update_of_the_changed_frames_is_as_good_as_building_again() {
        let mut channels = sound(300_000).into_channels();
        let mut peaks = Peaks::build_while(&[&channels[0]], &|_| true).unwrap();
        for range in [100_000..100_001, 0..70, 299_990..300_000, 5000..160_000, 9..9] {
            // Quieter as well as louder: the old extremes must go.
            let scale = if range.len() > 100 { 0.1 } else { 3.0 };
            channels[0][range.clone()].iter_mut().for_each(|v| *v = *v * scale + 0.01);
            peaks.update(&[&channels[0]], range);
            assert_same(&peaks, &Peaks::build_while(&[&channels[0]], &|_| true).unwrap(), 0.0);
        }
        // Cut short and made longer.
        for (at, len) in [(150_000usize, 120_000usize), (100, 400_000), (0, 10), (10, 10_000)] {
            channels[0].truncate(at);
            channels[0].resize(len.max(at), 0.7);
            peaks.update(&[&channels[0]], at..at);
            assert_same(&peaks, &Peaks::build_while(&[&channels[0]], &|_| true).unwrap(), 0.0);
        }
    }

    #[test]
    fn kept_peaks_come_back_until_the_sound_changes() {
        let folder = crate::files::test_folder("peaks");
        let path = folder.join("long take.wav");
        std::fs::write(&path, b"the sound").unwrap();
        assert!(kept(&path).is_none());

        let s = sound(100_001);
        // Louder than full scale is kept as well.
        let loud: Vec<f32> = s.channels()[1].iter().map(|v| v * 4.0).collect();
        let peaks: Vec<Peaks> = [&s.channels()[0], &loud].map(|c| Peaks::build_while(&[c], &|_| true).unwrap()).into();
        keep(&path, 96_000.0, &peaks).unwrap();
        let back = kept(&path).unwrap();
        assert_eq!((back.sample_rate, back.channels.len()), (96_000.0, 2));
        assert_same(&back.channels[0], &peaks[0], 1.0 / 32_000.0);
        assert_same(&back.channels[1], &peaks[1], 4.0 / 32_000.0);
        assert!(std::fs::metadata(kept_path(&path)).unwrap().len() < 20_000);

        // Damaged in length: not believed.
        let whole = std::fs::read(kept_path(&path)).unwrap();
        for len in [0, 7, HEADER, whole.len() - 1] {
            std::fs::write(kept_path(&path), &whole[..len]).unwrap();
            assert!(kept(&path).is_none(), "{len} bytes");
        }
        std::fs::write(kept_path(&path), &whole).unwrap();
        assert!(kept(&path).is_some());
        std::fs::write(&path, b"another sound").unwrap();
        assert!(kept(&path).is_none());
        std::fs::remove_dir_all(folder).unwrap();
    }
}
