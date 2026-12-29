//! What the audio thread needs: no allocation, and next to no work in silence.
//! Counted are the allocations and frees of the test's own thread: the test runner allocates on
//! its threads whenever it has something to say.

use sweep_engine::render::engine;
use sweep_engine::params::COUNT;
use sweep_engine::{factory_patches, Expression, Note, Song, Who};
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::time::Instant;

struct Counting;

thread_local! {
    static CALLS: Cell<usize> = const { Cell::new(0) };
}

fn count() {
    CALLS.with(|c| c.set(c.get() + 1));
}

fn calls() -> usize {
    CALLS.with(Cell::get)
}

// SAFETY: every call goes to the system's allocator as it came; counting changes nothing.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        count();
        // SAFETY: the caller's promises are passed on.
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        count();
        // SAFETY: as above.
        unsafe { System.dealloc(ptr, layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        count();
        // SAFETY: as above.
        unsafe { System.realloc(ptr, layout, new_size) }
    }
}

#[global_allocator]
static GLOBAL: Counting = Counting;

#[test]
fn playing_never_allocates_or_frees_and_silence_is_free() {
    let mut patches = factory_patches();
    // Everything at once.
    let mut all = patches[0].clone().pick("direction", "Backwards").pick("length", "4 beats");
    for key in ["noise_level", "tone_level", "tone_voices", "pulse_depth", "rush", "alarm", "sub_level", "body_level", "smear", "ring_level"] {
        all = all.with(key, 7.0);
    }
    patches.push(all);
    let before = calls();
    drop(std::hint::black_box(Box::new(1u64)));
    assert_eq!(calls() - before, 2, "the counter counts");
    let mut e = engine(&patches[0], 48_000.0);
    let (mut l, mut r) = ([0.0f32; 300], [0.0f32; 300]);
    let who = |key| Who { key: Some(key), channel: None, id: None };
    for p in &patches {
        let before = calls();
        e.set_values(&p.values);
        for i in 0..60usize {
            e.song(Song { beat: (i < 50).then_some(i as f64 * 0.01), bpm: 140.0 + i as f64 });
            let key = 33 + (i % 24) as u8;
            match i % 9 {
                0..=4 => e.note_on(Note { key, channel: 0, id: Some(i as u32) }, 0.9),
                5 => e.note_off(who(key - 2)),
                6 => e.express(who(key - 3), Expression::Tuning(0.3)),
                7 => e.set_value(i % COUNT, 0.4),
                _ => e.pitch_bend(0.3),
            }
            if i == 40 {
                e.choke(who(40));
            }
            if i == 50 {
                e.all_notes_off();
            }
            e.process(&mut l, &mut r);
            if i % 10 == 0 {
                std::hint::black_box(e.telemetry());
            }
        }
        e.all_off();
        e.process(&mut l, &mut r);
        e.reset();
        assert_eq!(calls() - before, 0, "{}", p.name);
    }

    // Once the last note is over, a minute takes no time at all.
    e.note_on(Note { key: 60, channel: 0, id: None }, 1.0);
    e.process(&mut l, &mut r);
    e.all_off();
    for _ in 0..40 {
        e.process(&mut l, &mut r);
    }
    assert!(e.is_idle());
    let mut minute = || {
        let start = Instant::now();
        for _ in 0..9600 {
            e.process(&mut l, &mut r);
        }
        start.elapsed().as_secs_f64()
    };
    // A hundredth of the time at most. A busy machine gets a few tries.
    let best = (0..8).map(|_| minute()).fold(f64::MAX, f64::min);
    assert!(best < 0.6, "{best} s");
}
