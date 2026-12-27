//! The audio thread never allocates or frees: every allocation and every free made on a watched thread
//! while it does audio-thread work is counted.

mod common;

use common::*;
use layers_engine::*;
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::sync::Arc;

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

// SAFETY: every call goes on to the system's allocator as it came.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        note();
        // SAFETY: the caller's promises are the ones asked for here.
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        note();
        // SAFETY: as above.
        unsafe { System.dealloc(ptr, layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        note();
        // SAFETY: as above.
        unsafe { System.realloc(ptr, layout, size) }
    }
}

#[global_allocator]
static GLOBAL: Counting = Counting;

fn audio<R>(work: impl FnOnce() -> R) -> R {
    WATCHED.with(|w| w.set(true));
    let result = work();
    WATCHED.with(|w| w.set(false));
    result
}

fn counted() -> usize {
    EVENTS.with(Cell::get)
}

#[test]
fn the_counter_sees_what_the_watched_thread_does() {
    let before = counted();
    let boxed = audio(|| Box::new([1u8; 64]));
    audio(|| drop(boxed));
    assert_eq!(counted(), before + 2);
    drop(Box::new(1u64));
    assert_eq!(counted(), before + 2, "other work is not counted");
}

#[test]
fn playing_never_touches_the_heap() {
    // Every program and sample stays here, as a plugin keeps them.
    let programs: Vec<Arc<Program>> = presets::presets()
        .into_iter()
        .map(|p| {
            let mut i = p.state.instrument;
            i.layers.iter_mut().for_each(|l| l.output = (l.choke * 3).min(7));
            let sounds = i.layers.iter().map(|l| if let Source::Wave(w) = l.source { Some(Arc::new(w.make())) } else { None }).collect();
            Arc::new(Program::new(i, sounds))
        })
        .collect();
    let preview = Arc::new(sine(300.0, 3000));
    let mut engine = Engine::new(SR, 512);
    drop(engine.set_program(programs[0].clone()));
    let before = counted();
    let mut heard = 0.0f32;
    let mut values: Vec<f32> = PARAMS.iter().map(|p| p.spec.default).collect();
    let mut seed = 1u32;
    for round in 0..600usize {
        audio(|| {
            let mut dice = |n: u32| {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                (seed >> 12) % n
            };
            if dice(20) == 0 {
                drop(engine.set_program(Arc::clone(&programs[round % programs.len()])));
            }
            let i = dice(params::COUNT as u32) as usize;
            values[i] = PARAMS[i].spec.from_normalized(dice(100) as f32 / 99.0);
            values[params::VOLUME] = 0.0;
            engine.set_controls(&Controls::read(|i| values[i]));
            for _ in 0..dice(4) {
                let (key, id) = ((24 + dice(60)) as u8, dice(50) as i32);
                engine.note_on(Note { key, channel: dice(4) as i16, id }, dice(100) as f32 / 99.0);
                engine.express(Target { id: Some(id), ..Target::ALL }, Expression::Tuning(dice(24) as f32));
            }
            for _ in 0..dice(4) {
                engine.note_off(Target::key((24 + dice(60)) as u8));
            }
            match dice(30) {
                0 => engine.all_off(),
                1 => engine.audition(Some(Arc::clone(&preview))),
                2 => engine.audition(None),
                3 => engine.pedal(dice(2) == 0),
                4 => engine.reset(),
                _ => {}
            }
            engine.process(1 + dice(512) as usize);
        });
        heard = heard.max(engine.telemetry().peaks[0][0]);
    }
    assert!(heard > 0.05 && heard.is_finite());
    assert_eq!(counted(), before);
}
