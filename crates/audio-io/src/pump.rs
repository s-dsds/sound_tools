//! The loop of the audio thread: wait for room, have the callback fill a block, pass it on.
//!
//! It knows the device only through [`Card`], so it is the same for every backend, and what a real
//! device does only on a bad day can be tested with one that is made up.

use crate::block::Block;
use crate::clock::{now_ns, BlockTime, Smoother, SECOND};
use crate::format::interleave;
use crate::output::{Callback, Negotiated};
use crate::stats::Meter;
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};

/// A device that takes interleaved frames. Errors are the numbers of `errno`. None of this may
/// allocate or wait, except `wait` and `nap`.
pub trait Card {
    /// Frames that can be written now.
    fn room(&mut self) -> Result<usize, i32>;
    /// Waits until there is room for a period, or for about a tenth of a second. False if there is
    /// still none.
    fn wait(&mut self) -> Result<bool, i32>;
    /// Writes as many of the frames as fit and says how many.
    fn write(&mut self, frames: &[u8]) -> Result<usize, i32>;
    /// Gets the device going again after an error, or says that it cannot.
    fn recover(&mut self, code: i32) -> Result<(), i32>;
    fn nap(&mut self, ns: u64);
}

/// What the audio thread and the rest of the program both see.
#[derive(Default)]
pub struct Shared {
    pub stop: AtomicBool,
    pub meter: Meter,
    /// Why the thread ended by itself: an error number, [`PANICKED`], or 0.
    pub failure: AtomicI32,
}

pub const PANICKED: i32 = -1;

/// So many errors in a row without a block getting through, and the device counts as lost.
const PATIENCE: u32 = 50;

pub struct Pump<'a, C> {
    card: C,
    spec: Negotiated,
    shared: &'a Shared,
    clock: Smoother,
    position: u64,
    planar: Vec<f32>,
    bytes: Vec<u8>,
}

impl<'a, C: Card> Pump<'a, C> {
    pub fn new(card: C, spec: Negotiated, shared: &'a Shared) -> Self {
        let period_ns = f64::from(spec.period_frames) * SECOND / f64::from(spec.sample_rate);
        let buffer_ns = f64::from(spec.buffer_frames) * SECOND / f64::from(spec.sample_rate);
        let samples = spec.period_frames as usize * spec.channels as usize;
        Self {
            card,
            spec,
            shared,
            clock: Smoother::new(period_ns, buffer_ns),
            position: 0,
            planar: vec![0.0; samples],
            bytes: vec![0; samples * spec.format.bytes()],
        }
    }

    /// Runs until told to stop, or until the device cannot be brought back.
    pub fn run(&mut self, callback: &mut Callback) -> Result<(), i32> {
        let period = self.spec.period_frames as usize;
        // The room there was when last looked, less what was written since, and when that was.
        let (mut room, mut seen_ns) = (0, 0);
        let mut errors = 0;
        while !self.stopped() {
            let turn = if room < period {
                self.look().map(|(frames, at)| (room, seen_ns) = (frames, at))
            } else {
                self.block(room - period, seen_ns, callback).map(|()| {
                    room -= period;
                    errors = 0;
                })
            };
            if let Err(code) = turn {
                if code == libc::EPIPE {
                    self.shared.meter.underrun();
                }
                errors += 1;
                if errors > PATIENCE {
                    return Err(code);
                }
                self.card.recover(code)?;
                self.clock.reset();
                room = 0;
            }
        }
        Ok(())
    }

    fn stopped(&self) -> bool {
        self.shared.stop.load(Ordering::Relaxed)
    }

    /// Waits for room for a period. Gives the room and the time it was seen; no room when stopped.
    fn look(&mut self) -> Result<(usize, u64), i32> {
        let period = self.spec.period_frames as usize;
        let mut woken = false;
        while !self.stopped() {
            let room = self.card.room()?;
            if room >= period {
                return Ok((room, now_ns()));
            }
            if woken {
                // Woken too early. Asking again at once could keep a whole core busy, at a priority
                // at which nothing else gets a turn.
                self.card.nap((f64::from(self.spec.period_frames) * SECOND / f64::from(self.spec.sample_rate) / 8.0) as u64);
            }
            woken = self.card.wait()?;
        }
        Ok((0, 0))
    }

    /// Has one block filled and written. `spare` is the room that was left beyond it at `seen_ns`.
    fn block(&mut self, spare: usize, seen_ns: u64, callback: &mut Callback) -> Result<(), i32> {
        let Negotiated { sample_rate, channels, period_frames, format, .. } = self.spec;
        // Each frame of spare room became free one frame earlier. This tells apart the blocks of a
        // device that asks for several at once, and makes up for part of a late wake-up.
        let observed_ns = seen_ns.saturating_sub((spare as f64 * SECOND / f64::from(sample_rate)) as u64);
        let start_ns = self.clock.next(observed_ns);
        let time = BlockTime { position: self.position, start_ns, observed_ns, frames: period_frames, sample_rate };
        self.position += u64::from(period_frames);

        let before = now_ns();
        callback(&mut Block::new(&mut self.planar, time));
        self.shared.meter.block((now_ns() - before) as f64, time.duration_ns());

        interleave(format, &self.planar, channels as usize, &mut self.bytes);
        let frame = channels as usize * format.bytes();
        let mut done = 0;
        while done < period_frames as usize {
            match self.card.write(&self.bytes[done * frame..]) {
                Ok(frames) if frames > 0 => done += frames,
                Err(libc::EINTR) => {}
                Ok(_) | Err(libc::EAGAIN) if self.stopped() => break,
                // Less room than it said.
                Ok(_) | Err(libc::EAGAIN) => {
                    self.card.wait()?;
                    self.card.nap(100_000);
                }
                Err(code) => return Err(code),
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::format::SampleFormat;
    use std::sync::{Arc, Mutex};

    /// A card without a clock: every wait makes room for `chunk` frames.
    struct Fake {
        room: usize,
        chunk: usize,
        written: Vec<i16>,
        /// Errors to come out of `write`, one per call; 0 lets the call through.
        errors: Vec<i32>,
        /// At most this many frames per write.
        bite: usize,
        recoveries: usize,
        broken: bool,
        waits: usize,
        naps: usize,
    }

    const BUFFER: usize = 32;

    impl Default for Fake {
        fn default() -> Self {
            Fake {
                room: BUFFER, chunk: 8, written: Vec::new(), errors: Vec::new(), bite: usize::MAX,
                recoveries: 0, broken: false, waits: 0, naps: 0,
            }
        }
    }

    impl Card for &mut Fake {
        fn room(&mut self) -> Result<usize, i32> {
            Ok(self.room)
        }

        fn wait(&mut self) -> Result<bool, i32> {
            self.waits += 1;
            assert!(self.waits < 10_000, "waits for ever");
            self.room = (self.room + self.chunk).min(BUFFER);
            Ok(self.chunk > 0)
        }

        fn write(&mut self, frames: &[u8]) -> Result<usize, i32> {
            if !self.errors.is_empty() {
                let code = self.errors.remove(0);
                if code != 0 {
                    return Err(code);
                }
            }
            let count = (frames.len() / 4).min(self.bite).min(self.room);
            if count == 0 {
                return Err(libc::EAGAIN);
            }
            self.room -= count;
            self.written.extend(frames[..4 * count].chunks_exact(2).map(|b| i16::from_ne_bytes([b[0], b[1]])));
            Ok(count)
        }

        fn recover(&mut self, code: i32) -> Result<(), i32> {
            self.recoveries += 1;
            assert!(self.recoveries < 10_000, "recovers for ever");
            self.room = BUFFER;
            if self.broken { Err(code) } else { Ok(()) }
        }

        fn nap(&mut self, _ns: u64) {
            self.naps += 1;
        }
    }

    const SPEC: Negotiated = Negotiated {
        sample_rate: 48_000, channels: 2, period_frames: 8, buffer_frames: BUFFER as u32, format: SampleFormat::I16,
    };

    /// Runs `blocks` blocks counting up from 1 on the left and down from -1 on the right.
    fn run(card: &mut Fake, blocks: u64) -> (Result<(), i32>, Arc<Shared>, Vec<BlockTime>) {
        let shared = Arc::new(Shared::default());
        let times = Arc::new(Mutex::new(Vec::new()));
        let (inner, log) = (Arc::clone(&shared), Arc::clone(&times));
        let mut callback: Callback = Box::new(move |block: &mut Block| {
            let time = *block.time();
            log.lock().unwrap().push(time);
            for (i, side) in block.split().enumerate() {
                for (n, sample) in side.iter_mut().enumerate() {
                    *sample = (time.position + n as u64 + 1) as f32 / 32_768.0 * if i == 0 { 1.0 } else { -1.0 };
                }
            }
            if time.position / 8 + 1 >= blocks {
                inner.stop.store(true, Ordering::Relaxed);
            }
        });
        let result = Pump::new(card, SPEC, &shared).run(&mut callback);
        let times = times.lock().unwrap().clone();
        (result, shared, times)
    }

    fn counting(frames: i16) -> Vec<i16> {
        (1..=frames).flat_map(|n| [n, -n]).collect()
    }

    #[test]
    fn every_block_reaches_the_card_in_order() {
        let mut card = Fake::default();
        let (result, shared, times) = run(&mut card, 20);
        assert_eq!(result, Ok(()));
        assert_eq!(card.written, counting(160));
        assert_eq!(times.iter().map(|t| t.position).collect::<Vec<_>>(), (0..20).map(|i| 8 * i).collect::<Vec<_>>());
        assert!(times.iter().all(|t| t.frames == 8 && t.sample_rate == 48_000));
        let stats = shared.meter.read();
        assert_eq!((stats.blocks, stats.underruns), (20, 0));
    }

    #[test]
    fn a_card_that_takes_a_few_frames_at_a_time_gets_all_of_them() {
        let mut card = Fake { bite: 3, errors: vec![0, libc::EAGAIN, 0, libc::EINTR], ..Fake::default() };
        let (result, shared, _) = run(&mut card, 6);
        assert_eq!(result, Ok(()));
        assert_eq!(card.written, counting(48));
        assert_eq!(card.recoveries, 0, "a full buffer is not an error");
        assert_eq!(shared.meter.read().underruns, 0);
    }

    #[test]
    fn after_an_underrun_it_is_counted_and_playing_goes_on() {
        let mut card = Fake { errors: vec![0, 0, libc::EPIPE, 0, 0, libc::EPIPE], ..Fake::default() };
        let (result, shared, times) = run(&mut card, 12);
        assert_eq!(result, Ok(()));
        assert_eq!(card.recoveries, 2);
        assert_eq!(shared.meter.read().underruns, 2);
        assert_eq!(times.len(), 12, "the position goes on past what was lost");
        assert_eq!(card.written.len(), 2 * 8 * 10);
    }

    #[test]
    fn a_device_that_is_gone_ends_the_loop_with_its_error() {
        let mut card = Fake { errors: vec![0, libc::ENODEV], broken: true, ..Fake::default() };
        let (result, _, times) = run(&mut card, 100);
        assert_eq!(result, Err(libc::ENODEV));
        assert_eq!(times.len(), 2);
    }

    #[test]
    fn a_device_that_fails_again_and_again_is_given_up() {
        let mut card = Fake { errors: vec![libc::EPIPE; 1_000], ..Fake::default() };
        let (result, shared, _) = run(&mut card, 10_000);
        assert_eq!(result, Err(libc::EPIPE));
        assert!(shared.meter.read().underruns < 100);
    }

    #[test]
    fn a_wait_that_returns_without_room_does_not_spin() {
        let mut card = Fake { chunk: 1, ..Fake::default() };
        let (result, _, _) = run(&mut card, 10);
        assert_eq!(result, Ok(()));
        // Four blocks fit at once; each of the others takes eight waits, seven of them for nothing.
        assert_eq!((card.waits, card.naps), (48, 42));
    }

    #[test]
    fn blocks_that_become_due_together_are_told_apart_in_time() {
        // As when the sound server fetches four periods at a time.
        let mut card = Fake { chunk: 32, ..Fake::default() };
        let (_, _, times) = run(&mut card, 8);
        assert_eq!(times.len(), 8);
        let period = 8e9 / 48_000.0;
        for group in times.chunks(4) {
            for pair in group.windows(2) {
                let step = (pair[1].observed_ns - pair[0].observed_ns) as f64;
                assert!((step - period).abs() < 2.0, "{step}");
            }
        }
        assert!(times.windows(2).all(|p| p[1].start_ns >= p[0].start_ns));
    }

    #[test]
    fn being_told_to_stop_ends_even_a_card_that_never_has_room() {
        let mut card = Fake { room: 0, chunk: 0, ..Fake::default() };
        let shared = Shared::default();
        shared.stop.store(true, Ordering::Relaxed);
        let mut callback: Callback = Box::new(|_| panic!("there is no room"));
        assert_eq!(Pump::new(&mut card, SPEC, &shared).run(&mut callback), Ok(()));
    }
}
