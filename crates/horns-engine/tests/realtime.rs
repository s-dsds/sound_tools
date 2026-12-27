//! What the audio thread needs: no allocation, and next to no work in silence.
//! Every allocation in this test binary is counted, so there is only one test in it.

mod common;
use horns_engine::{factory_patches, Engine, Expression};
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::time::Instant;

struct Counting;

thread_local! {
    // By thread: the test harness has one of its own, which prints.
    static CALLS: Cell<usize> = const { Cell::new(0) };
}

fn count() {
    CALLS.with(|c| c.set(c.get() + 1));
}

// SAFETY: every call goes on to the system's allocator as it came.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        count();
        // SAFETY: the caller keeps the contract of `alloc`.
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        count();
        // SAFETY: the caller keeps the contract of `dealloc`.
        unsafe { System.dealloc(ptr, layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        count();
        // SAFETY: the caller keeps the contract of `realloc`.
        unsafe { System.realloc(ptr, layout, new_size) }
    }
}

#[global_allocator]
static GLOBAL: Counting = Counting;

#[test]
fn playing_never_allocates_or_frees_and_silence_is_free() {
    let patches = factory_patches();
    let mut e = Engine::new(48_000.0);
    let (mut l, mut r) = ([0.0f32; 300], [0.0f32; 300]);
    let before = CALLS.with(Cell::get);
    for p in patches.iter().step_by(3) {
        e.values = p.values;
        for i in 0..60usize {
            match i % 30 {
                0 => (0..8).for_each(|k| e.note_on(52 + 3 * k + (i % 7) as u8, 0.9)),
                4 => e.note_on(61, 0.5),
                6 => e.pitch_bend(0.3),
                8 => e.expression(Some(61), Expression::Volume, 0.5),
                10 => e.expression(None, Expression::Vibrato, 0.5),
                12 => e.note_off(61),
                16 => e.choke(55),
                20 if i > 30 => e.all_off(),
                25 => e.all_notes_off(),
                28 => (0..100).for_each(|k| e.note_on(k, 0.4)),
                _ => {}
            }
            e.process(&mut l, &mut r);
            if i % 10 == 0 {
                std::hint::black_box(e.telemetry());
            }
        }
        e.reset();
    }
    assert_eq!(CALLS.with(Cell::get) - before, 0);

    e.note_on(60, 1.0);
    e.process(&mut l, &mut r);
    e.note_off(60);
    for _ in 0..400 {
        e.process(&mut l, &mut r);
    }
    assert!(e.is_idle());
    let start = Instant::now();
    for _ in 0..9600 {
        e.process(&mut l, &mut r);
    }
    assert!(start.elapsed().as_secs_f64() < 0.3, "a minute of silence takes no time: {:?}", start.elapsed());
}
