//! What the audio thread needs: no allocation, and next to no work in silence.
//! Every allocation in this test binary is counted, so there is only one test in it.

use keys_engine::factory_patches;
use keys_engine::render::engine;
use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;

struct Counting;

static CALLS: AtomicUsize = AtomicUsize::new(0);

// SAFETY: every call goes straight to the system's allocator; only a counter is added.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        CALLS.fetch_add(1, Ordering::SeqCst);
        // SAFETY: the caller's promise is passed on unchanged.
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        CALLS.fetch_add(1, Ordering::SeqCst);
        // SAFETY: as above.
        unsafe { System.dealloc(ptr, layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        CALLS.fetch_add(1, Ordering::SeqCst);
        // SAFETY: as above.
        unsafe { System.realloc(ptr, layout, new_size) }
    }
}

#[global_allocator]
static GLOBAL: Counting = Counting;

#[test]
fn playing_never_allocates_or_frees_and_silence_is_free() {
    let patches = factory_patches();
    let mut e = engine(&patches[0], 48_000.0);
    let (mut l, mut r) = ([0.0f32; 300], [0.0f32; 300]);
    for p in patches {
        let before = CALLS.load(Ordering::SeqCst);
        e.values = p.values;
        for i in 0..120usize {
            match i % 40 {
                0..=7 => e.note_on(29 + (i % 40 * 5) as u8, 0.9),
                9 => e.pedal(1.0),
                12 => e.note_off(34),
                13 => e.note_tuning(Some(39), 3.0),
                14 => e.note_gain(None, 0.7),
                15 => e.pitch_bend(0.3),
                20 => e.pedal(0.0),
                25 => e.choke(29),
                30 if i > 100 => e.all_off(),
                35 => e.all_notes_off(),
                _ => {}
            }
            e.process(&mut l, &mut r);
            if i % 10 == 0 {
                std::hint::black_box(e.telemetry());
            }
        }
        e.reset();
        let calls = CALLS.load(Ordering::SeqCst) - before;
        assert_eq!(calls, 0, "{}", p.name);
    }

    // After the last note has ended, a minute of silence takes no time at all.
    e.values = patches[1].values;
    e.note_on(60, 1.0);
    e.process(&mut l, &mut r);
    e.note_off(60);
    for _ in 0..1600 {
        e.process(&mut l, &mut r);
    }
    assert!(e.is_idle());
    let start = Instant::now();
    for _ in 0..9600 {
        e.process(&mut l, &mut r);
    }
    assert!(start.elapsed().as_secs_f64() < 0.2, "a few thousandths of the time at most: {:?}", start.elapsed());
}
