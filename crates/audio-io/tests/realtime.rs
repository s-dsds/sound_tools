//! The audio thread never allocates or frees: every allocation and every free on a watched thread
//! is counted. What happens inside ALSA's own library is C and not seen here.

use audio_io::{midi_queue, BlockTime, MidiEvent, Output, OutputConfig, SourceId};
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

struct Counting;

thread_local! {
    static WATCHED: Cell<bool> = const { Cell::new(false) };
    /// Per thread, so tests running side by side do not count each other.
    static EVENTS: Cell<usize> = const { Cell::new(0) };
}

fn note() {
    if WATCHED.with(Cell::get) {
        EVENTS.with(|e| e.set(e.get() + 1));
    }
}

// SAFETY: everything is passed on to the system's allocator as it is.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        note();
        // SAFETY: the caller keeps the conditions of `alloc`.
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        note();
        // SAFETY: the caller keeps the conditions of `dealloc`.
        unsafe { System.dealloc(ptr, layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        note();
        // SAFETY: the caller keeps the conditions of `realloc`.
        unsafe { System.realloc(ptr, layout, new_size) }
    }
}

#[global_allocator]
static GLOBAL: Counting = Counting;

/// Allocations and frees counted on this thread.
fn counted() -> usize {
    EVENTS.with(Cell::get)
}

fn event(time_ns: u64, value: u8) -> MidiEvent {
    MidiEvent { time_ns, source: SourceId(1), bytes: [0xb0, 1, value] }
}

#[test]
fn the_counter_sees_what_the_watched_thread_allocates_and_frees() {
    drop(Box::new(1u64));
    assert_eq!(counted(), 0, "nobody is watching yet");
    WATCHED.with(|w| w.set(true));
    drop(std::hint::black_box(Box::new([1u8; 64])));
    WATCHED.with(|w| w.set(false));
    assert_eq!(counted(), 2);
}

#[test]
fn the_audio_thread_neither_allocates_nor_frees_once_it_runs() {
    let (mut sender, mut receiver) = midi_queue(64);
    let (seen, events) = (Arc::new(AtomicUsize::new(usize::MAX)), Arc::new(AtomicU64::new(0)));
    let (seen_there, events_there) = (Arc::clone(&seen), Arc::clone(&events));
    let config = OutputConfig { device: "null".into(), ..OutputConfig::default() };
    let output = Output::start(config, move |block| {
        // Watched from the first block on and never again unwatched: so the loop around the callback
        // is counted as well, up to the last block.
        WATCHED.with(|w| w.set(true));
        let time = *block.time();
        receiver.for_block(&time, |offset, event| {
            block.channel(0)[offset as usize] = f32::from(event.bytes[2]) / 127.0;
            events_there.fetch_add(1, Ordering::Relaxed);
        });
        seen_there.store(counted(), Ordering::Release);
    })
    .expect("the ALSA device `null` is needed for this test and did not open");
    let end = Instant::now() + Duration::from_secs(10);
    let mut value = 0;
    while output.stats().blocks < 5_000 || events.load(Ordering::Relaxed) < 200 {
        assert!(Instant::now() < end, "the output stands still: {:?}", output.stats());
        value = (value + 1) % 128;
        sender.send(event(audio_io::now_ns(), value));
        output.reset_peak();
        std::thread::sleep(Duration::from_micros(50));
    }
    assert!(output.failure().is_none());
    assert_eq!(seen.load(Ordering::Acquire), 0, "allocations or frees on the audio thread");
}

#[test]
fn taking_midi_neither_allocates_nor_frees() {
    let (mut sender, mut receiver) = midi_queue(16);
    // More than fit, so that dropping is part of it.
    let refused = (0..20u8).filter(|i| !sender.send(event(1_000_000 * u64::from(*i), *i))).count();
    let block = BlockTime { position: 0, start_ns: 10_000_000, observed_ns: 0, frames: 256, sample_rate: 48_000 };
    WATCHED.with(|w| w.set(true));
    let mut taken = 0;
    receiver.for_block(&block, |_, _| taken += 1);
    let next = receiver.next_event();
    let dropped = receiver.dropped();
    receiver.clear();
    let nothing = receiver.next_event();
    WATCHED.with(|w| w.set(false));
    assert_eq!(counted(), 0);
    // Due are those before the start of the block: 0 to 9 ms.
    assert_eq!((taken, next.map(|e| e.bytes[2]), dropped, nothing), (10, Some(10), refused as u64, None));
}
