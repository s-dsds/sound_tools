//! What the audio thread needs: no allocation, and next to no work in silence.
//! Every allocation in this test binary is counted, so there is only one test in it.

mod common;
use bass_engine::params::index_of;
use bass_engine::render::engine;
use bass_engine::{factory_patches, Program, Source};
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Instant;

struct Counting;

static CALLS: AtomicUsize = AtomicUsize::new(0);

thread_local! {
    /// Only the thread that plays counts: after 60 s the test harness prints on its own, which allocates.
    static PLAYS: Cell<bool> = const { Cell::new(false) };
}

fn count() {
    if PLAYS.get() {
        CALLS.fetch_add(1, Ordering::SeqCst);
    }
}

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        count();
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        count();
        unsafe { System.dealloc(ptr, layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        count();
        unsafe { System.realloc(ptr, layout, new_size) }
    }
}

#[global_allocator]
static GLOBAL: Counting = Counting;

#[test]
fn playing_never_allocates_or_frees_and_silence_is_free() {
    PLAYS.set(true);
    let before = CALLS.load(Ordering::SeqCst);
    drop(std::hint::black_box(vec![1u8; 16]));
    assert_eq!(CALLS.load(Ordering::SeqCst) - before, 2, "the counter counts");
    let mut everything = factory_patches()[0]
        .clone()
        .on(&["osc2", "osc3", "noise", "filter1", "filter2", "dist1", "dist2", "squash", "hyper", "phaser", "fxfilter", "shifter", "eq", "delay", "reverb"])
        .with("voice_mode", 2.0)
        .route(Source::Lfo1, "filter1_cutoff", 0.5);
    everything.fx_order.reverse();
    let clean = everything.clone().with("master_quality", 1.0).with("squash_catch", 1.0).with("dist1_band", 2.0);
    let patches: Vec<_> = factory_patches().iter().cloned().chain([everything, clean]).collect();
    let [quality, lane, catch] = ["master_quality", "wobble_lane", "squash_catch"].map(|key| index_of(key).unwrap());
    let mut e = engine(&patches[0], 48_000.0);
    let (mut l, mut r) = ([0.0f32; 300], [0.0f32; 300]);
    for p in &patches {
        let program = Arc::new(Program::new(p));
        let before = CALLS.load(Ordering::SeqCst);
        e.values = p.values;
        let old = e.set_program(program);
        for i in 0..200usize {
            e.transport(140.0, (i % 50 != 0).then_some(i as f64 * 0.01));
            match i % 40 {
                0 => e.note_on(29 + (i % 7) as u8, 0.9),
                5 => e.note_on(41, 0.5),
                9 => e.note_on(88, 0.5),
                12 => e.note_off(88),
                15 => e.pitch_bend(0.3),
                20 => e.note_off(41),
                25 => e.choke(29),
                30 if i > 100 => e.all_off(),
                35 => e.all_notes_off(),
                // Knobs that change more than a number.
                37 => e.values[quality] = 1.0 - e.values[quality],
                38 => e.values[lane] = (i % 16) as f32,
                39 => e.values[catch] = 1.0 - e.values[catch],
                _ => {}
            }
            e.process(&mut l, &mut r);
            if i % 10 == 0 {
                std::hint::black_box(e.telemetry());
            }
        }
        e.reset();
        let calls = CALLS.load(Ordering::SeqCst) - before;
        drop(old);
        assert_eq!(calls, 0, "{}", p.name);
    }

    // The tail of everything ends, and then a minute of silence takes no time at all.
    e.values = patches[1].values;
    e.note_on(36, 1.0);
    e.process(&mut l, &mut r);
    e.note_off(36);
    for _ in 0..1600 {
        e.process(&mut l, &mut r);
    }
    assert!(e.is_idle());
    let start = Instant::now();
    for _ in 0..9600 {
        e.process(&mut l, &mut r);
    }
    assert!(start.elapsed().as_secs_f64() < 0.06, "a thousandth of the time at most: {:?}", start.elapsed());
}
