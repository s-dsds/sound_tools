//! Devices that only run while there is something to hear.
//!
//! The device wakes at the first sound, wherever that falls in the block, and is sent back to sleep
//! (and to its first state) once nothing has gone in or come out for a while, at a moment that is
//! counted from when it woke. So what it does never depends on how the host cuts its blocks.

/// Frames between two looks at whether it may sleep.
const LOOK: usize = 64;
/// Quieter than this (-120 dBFS) is silence.
const SILENT: f32 = 1e-6;

pub(crate) struct Nap {
    awake: bool,
    /// Frames since it woke, within a look.
    clock: usize,
    /// Frames since the last sound in or out.
    quiet: usize,
    /// How many of those it takes to fall asleep: longer than anything the device holds back.
    hold: usize,
}

impl Nap {
    pub fn new(seconds: f64, sample_rate: f64) -> Self {
        Self { awake: false, clock: 0, quiet: 0, hold: (seconds * sample_rate) as usize }
    }

    pub fn asleep(&self) -> bool {
        !self.awake
    }

    /// Asleep at once; the caller resets the device.
    pub fn lie_down(&mut self) {
        *self = Self { awake: false, clock: 0, quiet: 0, hold: self.hold };
    }

    /// Passes a block through `run`, in place. `run` gets the pieces of it during which the device is
    /// awake; for `None` it is to go back to its first state. False: it slept all the time and the
    /// block is as it was.
    pub fn through(&mut self, l: &mut [f32], r: &mut [f32], mut run: impl FnMut(Option<(&mut [f32], &mut [f32])>)) -> bool {
        let n = l.len().min(r.len());
        let mut at = 0;
        let mut worked = false;
        while at < n {
            if !self.awake {
                let Some(first) = (at..n).find(|&i| l[i] != 0.0 || r[i] != 0.0) else { break };
                (self.awake, self.clock, self.quiet) = (true, 0, 0);
                at = first;
            }
            worked = true;
            let end = (at + LOOK - self.clock).min(n);
            let (a, b) = (&mut l[at..end], &mut r[at..end]);
            let before = last_sound(a, b);
            run(Some((a, b)));
            match before.max(last_sound(a, b)) {
                Some(i) => self.quiet = end - at - 1 - i,
                None => self.quiet += end - at,
            }
            self.clock += end - at;
            at = end;
            if self.clock == LOOK {
                self.clock = 0;
                if self.quiet >= self.hold {
                    self.awake = false;
                    run(None);
                }
            }
        }
        worked
    }
}

/// Where the last frame is that can be heard.
fn last_sound(l: &[f32], r: &[f32]) -> Option<usize> {
    l.iter().zip(r).rposition(|(l, r)| !(l.abs() < SILENT && r.abs() < SILENT))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_wakes_and_sleeps_at_the_same_frames_however_the_blocks_are_cut() {
        let work = |cut: usize| {
            let mut nap = Nap::new(0.01, 10_000.0);
            let (mut l, mut r) = (vec![0.0f32; 2000], vec![0.0f32; 2000]);
            for i in [77, 90, 1203] {
                l[i] = 0.5;
            }
            let (mut frames, mut resets) = (0, 0);
            for (l, r) in l.chunks_mut(cut).zip(r.chunks_mut(cut)) {
                nap.through(l, r, |piece| match piece {
                    Some((l, _)) => frames += l.len(),
                    None => resets += 1,
                });
            }
            (frames, resets, nap.asleep())
        };
        assert_eq!(work(2000), work(1));
        assert_eq!(work(2000), work(37));
        let (frames, resets, asleep) = work(2000);
        assert!(frames < 500 && resets == 2 && asleep, "{frames} {resets}");
    }
}
