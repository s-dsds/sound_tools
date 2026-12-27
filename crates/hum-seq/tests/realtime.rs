//! The player never allocates or frees: every allocation and every free of a watched thread is counted.

mod common;

use common::*;
use hum_seq::{Event, MachineId, Plan, Player, Sink};
use hum_song::*;
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::sync::Arc;

struct Counting;

thread_local! {
    static WATCHED: Cell<bool> = const { Cell::new(false) };
    /// Per thread, so tests running side by side do not count each other.
    static COUNT: Cell<usize> = const { Cell::new(0) };
}

fn note() {
    if WATCHED.with(Cell::get) {
        COUNT.with(|count| count.set(count.get() + 1));
    }
}

// SAFETY: hands everything on to the system's allocator as it came.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        note();
        // SAFETY: the caller keeps the rules of `alloc`.
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        note();
        // SAFETY: `ptr` came from `System` with this layout.
        unsafe { System.dealloc(ptr, layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        note();
        // SAFETY: as above.
        unsafe { System.realloc(ptr, layout, new_size) }
    }
}

#[global_allocator]
static GLOBAL: Counting = Counting;

/// What the audio thread does. Returns how many allocations and frees it made.
fn counted(work: impl FnOnce()) -> usize {
    let before = COUNT.with(Cell::get);
    WATCHED.with(|watched| watched.set(true));
    work();
    WATCHED.with(|watched| watched.set(false));
    COUNT.with(Cell::get) - before
}

/// Only counts.
#[derive(Default)]
struct Tally(usize);

impl Sink for Tally {
    fn event(&mut self, _machine: MachineId, _event: Event) {
        self.0 += 1;
    }
}

/// As the engine does it: a block in as many segments as it takes.
fn block(player: &mut Player, tally: &mut Tally, frames: usize) {
    let mut left = frames;
    while left > 0 {
        left -= player.segment(left, tally).frames;
    }
}

#[test]
fn the_counter_sees_what_is_allocated_and_freed() {
    let mut kept = None;
    assert_eq!(counted(|| kept = Some(Box::new([1u8; 64]))), 1);
    assert_eq!(counted(|| drop(kept.take())), 1);
}

#[test]
fn playing_seeking_looping_swapping_and_setting_never_allocate_or_free() {
    let song = big::song();
    let first = plan(&song);
    let mut player = Player::new(first.clone(), 48_000.0);
    let mut tally = Tally::default();

    // A second song that differs in everything the player looks at during a swap, and has a longer list of each.
    let mut other = song.clone();
    let (all, lines) = (song.patterns[0].id, song.patterns[1].id);
    for n in 0..20 {
        add_lane(&mut other, &[(all, f64::from(n), 9.0, 0), (lines, 9.0 + f64::from(n), 5.0, 1)]);
        add_envelope(&mut other, EnvTarget::Param(at(BASS, CUTOFF)), &[(0.0, 0.0, Shape::Line), (20.0, 1.0, Shape::Line)]);
    }
    set_cell(&mut other, 0, 0, 2, "F-5");
    other.lane_mut(song.lanes[0].id).unwrap().clips.remove(1);
    let second = Arc::new(Plan::compile(&other, Some(&first)));

    let mut plans = [first, second];
    let count = counted(|| {
        player.play();
        for round in 0..400 {
            for frames in [64, 256, 1000, 37] {
                block(&mut player, &mut tally, frames);
            }
            player.set_param(at(KNOBS, 2), f64::from(round) / 400.0, &mut tally);
            player.set_param(at(LEAD, 1234), 1.0, &mut tally);
            // The old plan stays here, so nothing is dropped.
            let new = plans[1].clone();
            plans[1] = player.swap_plan(new);
            plans.swap(0, 1);
            match round % 8 {
                1 => player.seek(f64::from(round) / 27.0),
                2 => player.set_loop(Some((2.0, 2.5))),
                3 => player.set_loop(None),
                4 => assert!(player.play_pattern(all, 3, round % 16 == 4)),
                5 => player.play_song(),
                6 => player.stop(&mut tally),
                7 => player.play(),
                _ => _ = (player.transport(), player.audition()),
            }
        }
        // Long enough for the loop of the song.
        for _ in 0..4000 {
            block(&mut player, &mut tally, 256);
        }
    });
    assert_eq!(count, 0);
    assert!(tally.0 > 20_000, "{} events", tally.0);
    assert_eq!(player.lost(), 0);
}

#[test]
fn a_song_with_more_than_the_player_has_room_for_loses_columns_and_does_not_allocate() {
    let mut song = song();
    let columns = |_| track(1, vec![notes(4, &[(0, "C-5")]), values(at(LEAD, CUTOFF), 4, &[(0, 1, true), (3, 9, false)])]);
    let pattern = add_pattern(&mut song, 4, (0..64).map(columns).collect());
    for _ in 0..40 {
        add_lane(&mut song, &[(pattern, 0.0, 2.0, 0), (pattern, 2.0, 2.0, 0)]);
    }
    let plan = plan(&song);
    let mut player = Player::new(plan.clone(), 48_000.0);
    let mut tally = Tally::default();
    let count = counted(|| {
        player.play();
        block(&mut player, &mut tally, 60_000);
        drop(player.swap_plan(plan.clone()));
        block(&mut player, &mut tally, 60_000);
        player.stop(&mut tally);
    });
    assert_eq!(count, 0);
    assert!(player.lost() > 0);
}
