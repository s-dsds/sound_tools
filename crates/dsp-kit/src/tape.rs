//! A stereo recorder that keeps the most recent part of its input in a ring.
//!
//! Frames are addressed by absolute position: the number of frames written before them. A
//! position keeps naming the same frame until the ring overwrites it, so readers can hold on to
//! positions without caring where the ring wraps. Positions in `oldest()..head()` are readable.

use crate::interp::{self, Sinc};

pub struct Tape {
    left: Vec<f32>,
    right: Vec<f32>,
    /// Frames written so far: the position of the next frame.
    head: u64,
    /// Ring index the next frame goes to.
    write: usize,
    protected: Option<(u64, u64)>,
}

impl Tape {
    /// A tape remembering the last `capacity` frames (at least 1). Allocates; nothing else does.
    pub fn new(capacity: usize) -> Self {
        let capacity = capacity.max(1);
        Self { left: vec![0.0; capacity], right: vec![0.0; capacity], head: 0, write: 0, protected: None }
    }

    pub fn capacity(&self) -> usize {
        self.left.len()
    }

    /// Forgets everything recorded; positions start again at 0. Drops the protection.
    pub fn clear(&mut self) {
        self.head = 0;
        self.write = 0;
        self.protected = None;
    }

    /// Frames written so far, which is also the position of the next frame.
    pub fn head(&self) -> u64 {
        self.head
    }

    /// Position of the oldest frame still on the tape.
    pub fn oldest(&self) -> u64 {
        self.head.saturating_sub(self.left.len() as u64)
    }

    /// Keeps the positions in `start..end` from being overwritten: while the next frame would
    /// land on one of them, [`Tape::push`] refuses it. `None` lifts the protection.
    pub fn protect(&mut self, range: Option<(u64, u64)>) {
        self.protected = range;
    }

    pub fn protected(&self) -> Option<(u64, u64)> {
        self.protected
    }

    /// Records one frame at position `head()`. Returns false, and records nothing, when that
    /// would overwrite a protected frame: the tape pauses until the protection moves or lifts.
    #[inline]
    pub fn push(&mut self, l: f32, r: f32) -> bool {
        if let (Some((start, end)), Some(victim)) = (self.protected, self.head.checked_sub(self.left.len() as u64)) {
            if (start..end).contains(&victim) {
                return false;
            }
        }
        self.left[self.write] = l;
        self.right[self.write] = r;
        self.write += 1;
        if self.write == self.left.len() {
            self.write = 0;
        }
        self.head += 1;
        true
    }

    /// The frame recorded at `position`, if it is still on the tape.
    pub fn get(&self, position: u64) -> Option<[f32; 2]> {
        (position >= self.oldest() && position < self.head).then(|| self.frame(position))
    }

    /// Reads one frame at fractional `pos`, band-limited for reading at `speed`.
    ///
    /// Positions newer than the newest frame read that frame; positions older than the oldest
    /// frame read as silence (a held frame would be a DC step). A whole position read at speed ±1 returns the
    /// recorded frame exactly. Within the kernel's reach of the newest frame, where the kernel
    /// would need frames that do not exist yet, the read interpolates linearly between the two
    /// neighbouring frames, blending into the band-limited read over the next reach. Frames
    /// older than the tape count as silence. An empty tape reads as silence.
    #[inline]
    pub fn read(&self, sinc: &Sinc, pos: f64, speed: f64) -> [f32; 2] {
        if self.head == 0 || pos.is_nan() {
            return [0.0; 2];
        }
        if pos < self.oldest() as f64 {
            return [0.0; 2];
        }
        let newest = (self.head - 1) as f64;
        let pos = pos.min(newest);
        if pos.fract() == 0.0 && speed.abs() == 1.0 {
            return self.frame(pos as u64);
        }
        let reach = interp::reach(speed);
        let behind = newest - pos;
        if behind >= 2.0 * reach {
            return self.band_limited(sinc, pos, speed);
        }
        let near = self.linear(pos);
        if behind <= reach {
            return near;
        }
        let far = self.band_limited(sinc, pos, speed);
        let t = ((behind - reach) / reach) as f32;
        [near[0] + (far[0] - near[0]) * t, near[1] + (far[1] - near[1]) * t]
    }

    /// `position` must be on the tape.
    #[inline]
    fn frame(&self, position: u64) -> [f32; 2] {
        let i = (position % self.left.len() as u64) as usize;
        [self.left[i], self.right[i]]
    }

    fn linear(&self, pos: f64) -> [f32; 2] {
        let base = pos.floor();
        let a = self.frame(base as u64);
        let f = (pos - base) as f32;
        if f == 0.0 {
            return a;
        }
        let b = self.frame((base as u64 + 1).min(self.head - 1));
        [a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f]
    }

    /// Runs the kernel over the ring, in two pieces when it straddles the physical end.
    fn band_limited(&self, sinc: &Sinc, pos: f64, speed: f64) -> [f32; 2] {
        let lo = self.oldest() as i64;
        let hi = (self.head - 1) as i64;
        let Some((first, last, mut acc)) = sinc.begin(pos, speed, lo, hi) else { return [0.0; 2] };
        let capacity = self.left.len();
        let start = (first as u64 % capacity as u64) as usize;
        // At most `capacity` frames, since first..=last lies within oldest..head.
        let count = (last - first + 1) as usize;
        let split = (capacity - start).min(count);
        acc.add(&self.left[start..start + split], &self.right[start..start + split]);
        if split < count {
            let rest = count - split;
            acc.add(&self.left[..rest], &self.right[..rest]);
        }
        acc.finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Band-limited test signal that never repeats within the test.
    fn signal(i: u64) -> [f32; 2] {
        let t = i as f64 / 48_000.0;
        let l = 0.5 * (std::f64::consts::TAU * 440.0 * t).sin() + 0.3 * (std::f64::consts::TAU * 3_011.0 * t).sin();
        let r = 0.4 * (std::f64::consts::TAU * 1_234.0 * t).cos() + 0.2 * (std::f64::consts::TAU * 97.0 * t).sin();
        [l as f32, r as f32]
    }

    fn filled(capacity: usize, frames: u64) -> (Tape, Vec<Vec<f32>>) {
        let mut tape = Tape::new(capacity);
        let mut reference = vec![Vec::new(), Vec::new()];
        for i in 0..frames {
            let [l, r] = signal(i);
            assert!(tape.push(l, r));
            reference[0].push(l);
            reference[1].push(r);
        }
        (tape, reference)
    }

    #[test]
    fn positions_count_every_frame_written() {
        let (tape, _) = filled(1000, 3456);
        assert_eq!(tape.capacity(), 1000);
        assert_eq!(tape.head(), 3456);
        assert_eq!(tape.oldest(), 2456);
        assert_eq!(tape.get(2455), None);
        assert_eq!(tape.get(3456), None);
        assert_eq!(tape.get(2456), Some(signal(2456)));
        assert_eq!(tape.get(3455), Some(signal(3455)));
        let (tape, _) = filled(1000, 10);
        assert_eq!((tape.oldest(), tape.head()), (0, 10));
    }

    #[test]
    fn reads_across_the_physical_wrap_like_a_linear_buffer() {
        // 3456 frames in a ring of 1000: the physical end sits at positions 3000, 2000, ...
        let (tape, reference) = filled(1000, 3456);
        let sinc = Sinc::new();
        let mut straddling = 0;
        for speed in [1.0, -1.0, 0.37, 1.9, -4.0, 16.0] {
            let reach = interp::reach(speed);
            // Far enough from both ends that neither the edge rule nor the newest-frame rule applies.
            let (lo, hi) = (2456.0 + reach, 3455.0 - 2.0 * reach);
            let mut pos = lo + 0.1;
            while pos <= hi {
                if pos.fract() == 0.0 {
                    // The tape returns whole frames exactly; the kernel only approximately.
                    pos += 0.731;
                    continue;
                }
                let want = sinc.read(&reference, pos, speed);
                let got = tape.read(&sinc, pos, speed);
                assert_eq!(got, want, "pos {pos} speed {speed}");
                if (pos - 3000.0).abs() < reach {
                    straddling += 1;
                }
                pos += 0.731;
            }
        }
        assert!(straddling > 50, "the physical end was crossed {straddling} times");
    }

    #[test]
    fn whole_positions_at_unit_speed_are_exact() {
        let (tape, _) = filled(1000, 3456);
        let sinc = Sinc::new();
        for p in 2456..3456u64 {
            assert_eq!(tape.read(&sinc, p as f64, 1.0), signal(p));
            assert_eq!(tape.read(&sinc, p as f64, -1.0), signal(p));
        }
    }

    #[test]
    fn frames_older_than_the_tape_read_as_silence() {
        let (tape, reference) = filled(1000, 3456);
        let sinc = Sinc::new();
        // The reference with the overwritten frames zeroed.
        let mut zeroed = reference.clone();
        for channel in &mut zeroed {
            channel[..2456].fill(0.0);
        }
        for i in 0..40 {
            let pos = 2456.0 + i as f64 * 0.37;
            let want = sinc.read(&zeroed, pos, 1.3);
            let got = tape.read(&sinc, pos, 1.3);
            for c in 0..2 {
                assert!((got[c] - want[c]).abs() < 1e-6, "pos {pos}: {got:?} vs {want:?}");
            }
        }
        // Positions before the tape are silent, not its oldest frame held.
        assert_eq!(tape.read(&sinc, 2456.0, 1.0), signal(2456));
        assert_eq!(tape.read(&sinc, 2455.9, 1.0), [0.0; 2]);
        assert_eq!(tape.read(&sinc, 0.0, 1.0), [0.0; 2]);
        assert_eq!(tape.read(&sinc, -1e300, 1.0), [0.0; 2]);
    }

    #[test]
    fn reads_near_the_newest_frame_interpolate_linearly_and_blend_into_the_kernel() {
        let (tape, reference) = filled(1000, 3456);
        let sinc = Sinc::new();
        let newest = 3455.0;
        let lerp = |pos: f64| {
            let i = pos.floor() as usize;
            let f = (pos - pos.floor()) as f32;
            let [a, b] = [signal(i as u64), signal((i as u64 + 1).min(3455))];
            [a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f]
        };
        for speed in [0.5, 2.0] {
            let reach = interp::reach(speed);
            // Within reach: linear.
            for i in 0..20 {
                let pos = newest - i as f64 * reach / 20.0 - 0.25;
                assert_eq!(tape.read(&sinc, pos, speed), lerp(pos), "pos {pos}");
            }
            // Between one and two reaches: a mix of both, continuous at each end.
            let at = |behind: f64| tape.read(&sinc, newest - behind, speed);
            let near = lerp(newest - reach - 1e-9);
            assert!((at(reach + 1e-9)[0] - near[0]).abs() < 1e-5);
            let far = sinc.read(&reference, newest - 2.0 * reach + 1e-9, speed);
            assert!((at(2.0 * reach - 1e-9)[0] - far[0]).abs() < 1e-5);
        }
        // Past the newest frame: clamped to it.
        assert_eq!(tape.read(&sinc, 1e9, 3.0), signal(3455));
        assert_eq!(tape.read(&sinc, f64::INFINITY, 1.0), signal(3455));
    }

    #[test]
    fn an_empty_tape_or_a_nan_position_reads_as_silence() {
        let sinc = Sinc::new();
        let tape = Tape::new(100);
        assert_eq!(tape.read(&sinc, 0.0, 1.0), [0.0; 2]);
        assert_eq!(tape.read(&sinc, 5.5, 0.3), [0.0; 2]);
        let (tape, _) = filled(100, 250);
        assert_eq!(tape.read(&sinc, f64::NAN, 1.0), [0.0; 2]);
        for speed in [f64::NAN, f64::INFINITY, 0.0, -1e9] {
            for pos in [150.5, 200.0, 249.9] {
                let [l, r] = tape.read(&sinc, pos, speed);
                assert!(l.is_finite() && r.is_finite());
            }
        }
        let mut tiny = Tape::new(0);
        assert_eq!(tiny.capacity(), 1);
        assert!(tiny.push(0.25, -0.25));
        assert!(tiny.push(0.5, -0.5));
        assert_eq!(tiny.read(&sinc, 1.0, 0.9), [0.5, -0.5]);
        assert_eq!(tiny.read(&sinc, 7.3, 0.9), [0.5, -0.5]);
        assert_eq!(tiny.read(&sinc, 0.7, 0.9), [0.0; 2]);
    }

    #[test]
    fn protection_pauses_recording_and_lifting_it_resumes() {
        let mut tape = Tape::new(100);
        for i in 0..50 {
            assert!(tape.push(i as f32, 0.0));
        }
        tape.protect(Some((40, 60)));
        // Frames 50..140 overwrite positions 0..40, which are not protected.
        for i in 50..140 {
            assert!(tape.push(i as f32, 0.0), "frame {i}");
        }
        assert_eq!(tape.head(), 140);
        // The next frame would overwrite position 40.
        assert!(!tape.push(-1.0, 0.0));
        assert!(!tape.push(-1.0, 0.0));
        assert_eq!(tape.head(), 140, "positions stay consistent while paused");
        assert_eq!(tape.get(40), Some([40.0, 0.0]));
        assert_eq!(tape.get(139), Some([139.0, 0.0]));

        // Moving the protection forward lets exactly the unprotected frames go.
        tape.protect(Some((45, 60)));
        for i in 140..145 {
            assert!(tape.push(i as f32, 0.0));
        }
        assert!(!tape.push(-1.0, 0.0));
        assert_eq!(tape.get(45), Some([45.0, 0.0]));

        tape.protect(None);
        assert!(tape.push(145.0, 0.0));
        assert_eq!(tape.get(145), Some([145.0, 0.0]));
        assert_eq!(tape.oldest(), 46);

        // A protected range ahead of the head does not stop anything until the ring reaches it.
        tape.protect(Some((1000, 2000)));
        for i in 146..1100 {
            assert!(tape.push(i as f32, 0.0));
        }
        assert!(!tape.push(-1.0, 0.0));
        assert_eq!(tape.head(), 1100);

        tape.clear();
        assert_eq!((tape.head(), tape.oldest(), tape.protected()), (0, 0, None));
        assert!(tape.push(7.0, 8.0));
        assert_eq!(tape.get(0), Some([7.0, 8.0]));
    }
}
