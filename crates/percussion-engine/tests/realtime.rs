//! What the audio thread needs: no allocation, next to no work in silence, a bounded amount of it in a busy part, and
//! the same sound however the time is cut up. Counted are the allocations and frees of the test's own thread.

mod common;
use common::*;
use percussion_engine::keys::{act_of, Act, Touch, CONGA, KEYS, TUMBA};
use percussion_engine::params::{COUNT, TABLE};
use percussion_engine::render::engine;
use percussion_engine::{factory_patches, Note, Who};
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
    let patches = factory_patches();
    let before = calls();
    drop(std::hint::black_box(Box::new(1u64)));
    assert_eq!(calls() - before, 2, "the counter counts");
    let mut e = engine(&patches[0], 48_000.0);
    let (mut l, mut r) = ([0.0f32; 300], [0.0f32; 300]);
    for p in &patches {
        let before = calls();
        e.set_values(&p.values);
        for i in 0..96usize {
            let key = 34 + (i * 7 % 31) as u8;
            e.note_on(Note { key, channel: 0, id: Some(i as u32) }, 0.3 + 0.007 * i as f32);
            if i % 5 == 4 {
                e.note_off(Who::key(key));
            }
            e.set_value(i % COUNT, TABLE[i % COUNT].spec.from_normalized(0.4));
            e.process(&mut l, &mut r);
            std::hint::black_box((e.telemetry(), e.modes()));
        }
        e.all_off();
        e.process(&mut l, &mut r);
        e.reset();
        assert_eq!(calls() - before, 0, "{}", p.name);
    }
    e.note_on(Note { key: 61, channel: 0, id: None }, 1.0);
    let mut blocks = 0;
    while !e.is_idle() {
        e.process(&mut l, &mut r);
        blocks += 1;
        assert!(blocks < 1000, "six seconds after a stroke it still works");
    }
    let mut minute = || {
        let start = Instant::now();
        for _ in 0..9600 {
            e.process(&mut l, &mut r);
        }
        start.elapsed().as_secs_f64()
    };
    // A fiftieth of the time at most. A busy machine gets a few tries.
    let best = (0..8).map(|_| minute()).fold(f64::MAX, f64::min);
    assert!(best < 1.2, "{best} s");
    assert!(l.iter().chain(&r).all(|x| *x == 0.0));
}

/// Modes awake while a part is played: on average, at most.
fn cost(part: &[(f64, Act, f32)], seconds: f64) -> (usize, usize) {
    let mut e = engine(&sound("Funk Congas"), SR);
    let mut out = [vec![], vec![]];
    let (mut sum, mut top, mut n, mut next) = (0, 0, 0, 0);
    for b in 0..(seconds * SR / 32.0) as usize {
        while let Some((_, act, v)) = part.get(next).filter(|h| h.0 * SR <= (b * 32) as f64) {
            e.note_on(note(*act), *v);
            next += 1;
        }
        go_on(&mut e, 32, 32, &mut out);
        (sum, top, n) = (sum + e.modes(), top.max(e.modes()), n + 1);
    }
    (sum / n, top)
}

#[test]
fn a_busy_part_keeps_the_number_of_ringing_modes_down() {
    // Counted, since time says little on a machine that does other things.
    let step = 60.0 / 104.0 / 4.0;
    let part = groove(step);
    let busy = cost(&part, 32.0 * step);
    let all: Vec<_> = (0..16).flat_map(|i| KEYS.iter().map(move |k| (f64::from(i) * 0.25, k.act, 0.9))).collect();
    let everything = cost(&all, 4.0);
    println!("congas and shaker: {} modes on average, {} at most; every key four times a second: {} and {}", busy.0, busy.1, everything.0, everything.1);
    assert!(busy.0 < 120 && busy.1 < 200 && everything.1 < 700);
}

#[test]
fn how_the_time_is_cut_up_changes_nothing_and_the_same_seed_plays_the_same() {
    use percussion_engine::params;
    let mut events: Vec<_> = groove(0.09).into_iter().map(|(t, act, v)| (t, Do::Hit(act, v))).collect();
    for (i, k) in KEYS.iter().enumerate() {
        events.push((0.3 + 0.0473 * i as f64, Do::Hit(k.act, 0.8)));
    }
    events.push((0.7, Do::Set(params::SKINS_TUNE, 2.0)));
    events.push((0.9, Do::Set(params::VOLUME, -20.0)));
    events.push((1.1, Do::Set(params::ROOM, 0.0)));
    events.push((1.3, Do::Set(params::ROOM, 0.9)));
    events.push((1.4, Do::Set(params::SHAKER_PAN, 1.0)));
    events.sort_by(|a, b| a.0.total_cmp(&b.0));
    let patch = sound("Street Corner");
    let whole = play_cut(&patch, SR, 3.0, 1 << 20, &events);
    for cut in [1, 31, 64, 441, 1 << 20] {
        assert!(play_cut(&patch, SR, 3.0, cut, &events) == whole, "in blocks of {cut}");
    }
    assert!(play_cut(&patch.with("seed", 2.0), SR, 3.0, 441, &events) != whole, "another player");
}

#[test]
fn every_key_plays_at_every_rate_and_nothing_odd_breaks_it() {
    for rate in [22_050.0, 44_100.0, 96_000.0, 192_000.0] {
        for k in 0..KEYS.len() as u8 {
            let act = act_of(36 + k).unwrap();
            let x = play_cut(&sound("Funk Congas"), rate, 0.12, 512, &[(0.0, Do::Hit(act, 1.0))]);
            let top = x.iter().flatten().fold(0.0f32, |m, x| m.max(x.abs()));
            assert!(top.is_finite() && top < 2.0 && top > 1e-2, "{act:?} at {rate}: {top}");
        }
    }
    let mut e = engine(&sound("Funk Congas"), f64::NAN);
    for velocity in [f32::NAN, f32::INFINITY, -1.0, 0.0, 7.0] {
        for key in 0..=255 {
            e.note_on(Note { key, channel: 0, id: None }, velocity);
        }
    }
    for i in 0..COUNT + 3 {
        for value in [f32::NAN, f32::MAX, f32::MIN] {
            e.set_value(i, value);
            for act in [Act::Skin(CONGA, Touch::Slap), Act::Claps, Act::ShakerBack, Act::Tambourine] {
                e.note_on(note(act), 1.0);
            }
            let (mut l, mut r) = ([0.0f32; 64], [0.0f32; 64]);
            e.process(&mut l, &mut r);
            assert!(l.iter().chain(&r).all(|x| x.is_finite()), "parameter {i} at {value}");
        }
    }
    e.process(&mut [], &mut []);
}

#[test]
fn the_extremes_of_every_parameter_stay_in_bounds() {
    for (i, param) in TABLE.iter().enumerate() {
        for end in [0.0, 1.0] {
            let mut patch = sound("Street Corner");
            patch.values[i] = param.spec.from_normalized(end);
            let hits = [Act::Skin(TUMBA, Touch::Open), Act::Claps, Act::Tambourine, Act::ShakerForward, Act::BellMouth, Act::Clave];
            let x = play_cut(&patch, SR, 0.5, 512, &hits.map(|a| (0.0, Do::Hit(a, 1.0))));
            let top = x.iter().flatten().fold(0.0f32, |m, x| m.max(x.abs()));
            assert!(top.is_finite() && top < 12.0, "{} at {end}: {top}", param.spec.key);
        }
    }
}
