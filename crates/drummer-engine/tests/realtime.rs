//! What the audio thread needs: no allocation, next to no work in silence, a bounded amount of it in a busy part, and
//! the same sound however the time is cut up. Counted are the allocations and frees of the test's own thread.

mod common;
use common::*;
use drummer_engine::keys::{act_of, Act, KEYS};
use drummer_engine::params::{COUNT, TABLE};
use drummer_engine::render::engine;
use drummer_engine::{factory_patches, Note, Who};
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
            let key = 34 + (i * 7 % 28) as u8;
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
    e.note_on(Note { key: 38, channel: 0, id: None }, 1.0);
    let mut blocks = 0;
    while !e.is_idle() {
        e.process(&mut l, &mut r);
        blocks += 1;
        assert!(blocks < 1600, "ten seconds after a stroke it still works");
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

#[test]
fn a_busy_part_keeps_the_number_of_ringing_modes_down() {
    // Counted, since time says little on a machine that does other things.
    let most = |hits: &[(f64, Do)]| {
        let mut e = engine(&kit("Open Room"), SR);
        let mut out = Heard(vec![[vec![], vec![]]; 7]);
        let (mut sum, mut top, mut n) = (0, 0, 0);
        let mut next = 0;
        for b in 0..(4.6 * SR / 256.0) as usize {
            while let Some((_, what)) = hits.get(next).filter(|h| h.0 * SR <= (b * 256) as f64) {
                if let Do::Hit(act, v) = what {
                    e.note_on(note(*act), *v);
                }
                next += 1;
            }
            go_on(&mut e, 256, 256, &mut out);
            (sum, top, n) = (sum + e.modes(), top.max(e.modes()), n + 1);
        }
        (sum / n, top)
    };
    let simple = most(&groove());
    let busy = most(&busy());
    println!("kick, snare and hats: {} modes on average, {} at most; busy {} and {}", simple.0, simple.1, busy.0, busy.1);
    assert!(simple.0 < 440 && busy.0 < 1100 && busy.1 < 1420);
}

#[test]
fn modes_that_sleep_are_missed_by_nobody() {
    // One stroke on a kit at rest: in a groove the wires and the hats are chaotic, and one bit more in the force of a
    // stroke changes more than all that sleeps.
    let strokes = [(Act::Kick, 1.0), (Act::Snare, 0.9), (Act::Snare, 0.25), (Act::Tom(3), 0.6), (Act::Hat, 0.7), (Act::HatOpen, 0.8), (Act::HatFoot, 0.6), (Act::Crash(0), 1.0), (Act::Ride, 0.7)];
    for name in ["Dry Funk", "Open Room"] {
        for (act, velocity) in strokes {
            let run = |awake: bool| {
                // Without what one drum does to the wires of another.
                let mut e = engine(&kit(name).with("buzz", 0.0), SR);
                e.keep_awake(awake);
                e.note_on(note(act), velocity);
                let mut out = Heard(vec![[vec![], vec![]]; 7]);
                let mut sum = 0;
                for _ in 0..(1.5 * SR / 256.0) as usize {
                    go_on(&mut e, 256, 256, &mut out);
                    sum += e.modes();
                }
                (sum, out.mono(0))
            };
            let ((some, x), (all, whole)) = (run(false), run(true));
            let power = |x: &mut dyn Iterator<Item = f32>| x.map(|v| f64::from(v).powi(2)).sum::<f64>();
            let off = 10.0 * (power(&mut x.iter().zip(&whole).map(|(a, b)| a - b)) / power(&mut whole.iter().copied())).max(1e-30).log10();
            println!("{name}, {act:?} {velocity}: {:.0} % of the modes, {off:.0} dB of difference", 100.0 * some as f64 / all as f64);
            assert!(off < -79.0 && some <= all, "{name}, {act:?} {velocity}: {off:.1} dB, {some} of {all}");
        }
    }
}

#[test]
fn how_the_time_is_cut_up_changes_nothing() {
    let mut hits = groove();
    hits.push((1.0, Do::Hit(Act::Flam, 0.7)));
    hits.push((1.05, Do::Hit(Act::Crash(0), 0.9)));
    hits.push((1.31, Do::Hit(Act::CrossStick, 0.9)));
    hits.push((1.4, Do::Set(drummer_engine::params::HAT_FOOT, 0.5)));
    hits.push((1.45, Do::Set(drummer_engine::params::VOLUME, -20.0)));
    hits.push((1.46, Do::Set(drummer_engine::params::BLEED, 1.0)));
    hits.push((1.5, Do::Hit(Act::Buzz, 0.9)));
    hits.push((1.55, Do::Off(Act::Buzz)));
    hits.sort_by(|a, b| a.0.total_cmp(&b.0));
    hits.retain(|h| h.0 < 2.0);
    let whole = play_cut(&kit("Tight Ska"), SR, 2.0, 1 << 20, &hits).0;
    for cut in [1, 31, 64, 441] {
        assert!(play_cut(&kit("Tight Ska"), SR, 2.0, cut, &hits).0 == whole, "in blocks of {cut}");
    }
}

#[test]
fn every_key_plays_at_every_rate_and_nothing_odd_breaks_it() {
    for rate in [22_050.0, 44_100.0, 96_000.0, 192_000.0] {
        for k in 0..KEYS.len() as u8 {
            let act = act_of(36 + k).unwrap();
            let h = play_cut(&kit("Dry Funk"), rate, 0.12, 512, &[(0.0, Do::Hit(act, 1.0))]);
            let top = h.0[0].iter().flatten().fold(0.0f32, |m, x| m.max(x.abs()));
            assert!(top.is_finite() && top < 6.0 && (act == Act::Hush || top > 1e-3), "{act:?} at {rate}: {top}");
        }
    }
    let mut e = engine(&kit("Dry Funk"), f64::NAN);
    for velocity in [f32::NAN, f32::INFINITY, -1.0, 0.0, 7.0] {
        for key in 0..=255 {
            e.note_on(Note { key, channel: 0, id: None }, velocity);
        }
    }
    for i in 0..COUNT + 3 {
        for value in [f32::NAN, f32::MAX, f32::MIN] {
            e.set_value(i, value);
            e.note_on(note(Act::Snare), 1.0);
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
            let mut patch = kit("Open Room").with("volume", 0.0);
            patch.values[i] = param.spec.from_normalized(end);
            let hits: Vec<_> = [Act::Kick, Act::Snare, Act::Tom(1), Act::HatOpen, Act::Crash(0), Act::Ride].map(|a| (0.0, Do::Hit(a, 1.0))).to_vec();
            let h = play(&patch, 0.25, &hits);
            let top = h.0[0].iter().flatten().fold(0.0f32, |m, x| m.max(x.abs()));
            assert!(top.is_finite() && top < 20.0, "{} at {end}: {top}", param.spec.key);
        }
    }
}
