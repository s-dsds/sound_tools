//! The audio thread never allocates or frees: every allocation and every free made on a watched
//! thread while it does audio-thread work is counted.

mod common;
#[path = "common/hosted.rs"]
mod hosted;

use clack_host::events::event_types::NoteExpressionType;
use clack_host::prelude::*;
use common::{callback_requests, id, load, Ev, Rig};
use plugin_kit::Edit;
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use string_engine::params::table;
use string_engine::patch::{Groove, Step};
use string_engine::rig::{models, End, BOXES};
use string_engine::{factory_patches, rigs, Board, Kind, Patch};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant};
use string_shell::core::Core;
use string_shell::processor::Player;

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

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        note();
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        note();
        unsafe { System.dealloc(ptr, layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        note();
        unsafe { System.realloc(ptr, layout, new_size) }
    }
}

#[global_allocator]
static GLOBAL: Counting = Counting;

/// Runs `work` as the audio thread would, counting what it allocates and frees.
fn audio<R>(work: impl FnOnce() -> R) -> R {
    WATCHED.with(|w| w.set(true));
    let result = work();
    WATCHED.with(|w| w.set(false));
    result
}

/// Allocations and frees counted on this thread.
fn counted() -> usize {
    EVENTS.with(Cell::get)
}

const SR: f64 = 48_000.0;

#[test]
fn the_counter_sees_what_the_watched_thread_allocates_and_frees() {
    let before = counted();
    let boxed = audio(|| Box::new([1u8; 64]));
    assert_eq!(counted(), before + 1);
    audio(|| drop(boxed));
    assert_eq!(counted(), before + 2);
    drop(Box::new(1u64));
    assert_eq!(counted(), before + 2, "other work is not counted");
}

/// Twelve boxes, one behind the other, beginning with device `first` of the shelf.
fn full_board(first: usize) -> Board {
    let mut board = Board::EMPTY;
    let mut from = End::Input(0);
    for i in 0..BOXES {
        let model = models().nth((first + i) % models().count()).unwrap();
        let place = board.put(model.key, (100.0 * i as f32, 0.0), &[]).unwrap();
        board.rig.connect(from, End::Box(place), 1.0).unwrap();
        from = End::Box(place);
    }
    board.rig.connect(from, End::Output, 1.0).unwrap();
    board
}

/// Twelve boxes, and a pattern in every slot.
fn everything(kind: Kind) -> Patch {
    let mut patch = Patch::named(kind, "Everything", "Test").with("groove_on", 1.0);
    patch.set_board(&full_board(3 * kind as usize));
    for slot in 0..patch.grooves.len() {
        let mut groove = Groove::empty();
        for (i, step) in groove.steps.iter_mut().enumerate() {
            *step = Step {
                on: (i + slot) % 3 != 0, style: ((i + slot) % 12) as u8, velocity: 0.7, wah: 0.1 * (i % 10) as f32, ..Step::OFF
            };
        }
        patch = patch.groove(slot, groove);
    }
    patch
}

/// What a user does to a rig, one thing after the other.
fn rebuild(core: &Core, round: usize) {
    let shop = rigs::rigs();
    match round % 6 {
        0 => core.edit_rig("Rig", |board| *board = shop[round % shop.len()].board),
        1 => core.edit_rig("Exchange", |board| {
            // A dry sound may have no box at all.
            if let Some(place) = (0..BOXES).find(|p| board.rig.device(*p).is_some()) {
                board.exchange(place, models().nth(round * 7 % models().count()).unwrap().key);
            }
        }),
        2 => core.edit_rig("New box", |board| {
            let at = board.put(models().nth(round * 5 % models().count()).unwrap().key, (0.0, 0.0), &[]);
            let cable = board.rig.cables.iter().position(Option::is_some);
            if let (Some(place), Some(cable)) = (at, cable) {
                board.rig.insert(cable, place);
            }
        }),
        3 => core.edit_rig("Remove box", |board| {
            if let Some(place) = (0..BOXES).rev().find(|p| board.rig.device(*p).is_some()) {
                board.rig.remove(place as u8);
            }
        }),
        4 => drop(core.undo()),
        _ => core.edit_rig("Everything", |board| *board = full_board(round)),
    }
}

#[test]
fn the_audio_thread_neither_allocates_nor_frees_while_the_sound_is_edited() {
    for kind in Kind::INSTRUMENTS {
        let core = Core::with_folder(kind, None);
        let mut player = Player::new(&core, SR, 512);
        let (mut l, mut r) = (vec![0.0f32; 1024], vec![0.0f32; 1024]);
        let before = counted();
        let mut loudest = 0.0f32;
        let mut run = |player: &mut Player, blocks: usize| {
            let mut litter = false;
            audio(|| {
                for _ in 0..blocks {
                    litter |= player.receive(&core);
                    player.render(&core, &mut l, &mut r, 0);
                    core.store_telemetry(&player.engine.telemetry());
                    loudest = l.iter().fold(loudest, |m, v| m.max(v.abs()));
                }
            });
            // As the host's main thread does when it is asked to.
            if litter {
                core.sweep();
            }
        };
        let factory = factory_patches(kind);
        let low = kind.range().0;
        let shown = string_engine::params::exposed(kind);
        // Every factory sound has its turn, and every parameter moves while something plays.
        for round in 0..factory.len().max(12).max(shown.len() / 8 + 1) {
            let step = round % 12;
            core.load_patch(factory[round % factory.len()].clone());
            core.press_key(low + step as u8, 0.9);
            core.press_key(86, 1.0);
            core.press_key(kind.style_key() + step as u8, 1.0);
            run(&mut player, 4);
            match round % 5 {
                0 => core.load_patch(everything(kind)),
                1 => core.edit(|p| p.grooves[0].steps[step].on ^= true),
                2 => core.hold_keys(&[low + 5, low + 9]),
                3 => {
                    core.undo();
                    core.undo();
                    core.redo();
                }
                _ => {
                    core.let_ring();
                    core.init();
                }
            }
            run(&mut player, 4);
            rebuild(&core, round);
            run(&mut player, 4);
            let moved = shown.iter().skip(8 * round).take(8);
            for (i, &index) in moved.clone().enumerate() {
                core.param_edit(index, Edit::Begin);
                core.param_edit(index, Edit::Value(f64::from(table(kind)[index].spec.from_normalized((i * 5 % 8) as f32 / 7.0))));
            }
            core.pitch_bend(0.5);
            core.mod_wheel(0.7);
            run(&mut player, 2);
            moved.for_each(|&index| core.param_edit(index, Edit::End));
            run(&mut player, 4);
            core.release_key(low + step as u8);
            core.release_key(86);
            core.release_key(kind.style_key() + step as u8);
            if round % 4 == 3 {
                core.all_off();
            }
            run(&mut player, 2);
            assert_eq!(counted(), before, "{}, round {round}: {} allocations or frees", kind.name(), counted() - before);
        }
        assert!(loudest > 0.05, "{} played: {loudest}", kind.name());
        audio(|| player.reset(&core));
        assert_eq!(counted(), before);
        core.shutdown();
    }
}

#[test]
fn a_chord_rings_on_while_devices_come_and_go_and_none_is_made_or_freed_there() {
    for kind in Kind::INSTRUMENTS {
        let core = Core::with_folder(kind, None);
        let mut player = Player::new(&core, SR, 256);
        let low = kind.range().0 + 5;
        core.hold_keys(&[low, low + 7, low + 12]);
        let done = AtomicBool::new(false);
        let litter = AtomicBool::new(false);
        // How many rigs the engine took, and whether it has the one of the sound by now.
        let (taken, up_to_date) = (AtomicUsize::new(0), AtomicBool::new(false));
        // The audio thread at its own pace, the user at another.
        let counted = std::thread::scope(|scope| {
            let audio_thread = scope.spawn(|| {
                let (mut l, mut r) = ([0.0f32; 256], [0.0f32; 256]);
                let mut last = *player.engine.rig();
                audio(|| {
                    while !done.load(Ordering::Acquire) {
                        if player.receive(&core) {
                            litter.store(true, Ordering::Release);
                        }
                        player.render(&core, &mut l, &mut r, 0);
                        core.store_telemetry(&player.engine.telemetry());
                        if *player.engine.rig() != last {
                            last = *player.engine.rig();
                            taken.fetch_add(1, Ordering::Release);
                        }
                        up_to_date.store(true, Ordering::Release);
                    }
                });
                counted()
            });
            for round in 0..48 {
                rebuild(&core, round);
                // Struck again: a rig may let nothing of the last one through.
                core.hold_keys(&[low, low + 7, low + 12]);
                // Now and then the next one comes before the engine has taken this one.
                for _ in 0..if round % 4 == 0 { 0 } else { 12 } {
                    up_to_date.store(false, Ordering::Release);
                    let end = Instant::now() + Duration::from_secs(20);
                    while !up_to_date.load(Ordering::Acquire) {
                        assert!(Instant::now() < end, "the audio thread stands still");
                        std::thread::sleep(Duration::from_micros(200));
                    }
                }
                if litter.swap(false, Ordering::AcqRel) {
                    core.sweep();
                }
            }
            done.store(true, Ordering::Release);
            audio_thread.join().unwrap()
        });
        assert_eq!(counted, 0, "{}: allocations or frees", kind.name());
        let taken = taken.load(Ordering::Relaxed);
        assert!(taken > 24, "{}: only {taken} rigs arrived", kind.name());
        // And what the engine ends with is the sound.
        for _ in 0..64 {
            player.receive(&core);
            player.render(&core, &mut [0.0; 256], &mut [0.0; 256], 0);
        }
        assert_eq!(player.engine.rig().boxes.map(|b| b.map(|b| b.device)), core.doc().rig.boxes.map(|b| b.map(|b| b.device)));
        core.shutdown();
    }
}

#[test]
fn processing_neither_allocates_nor_frees_whatever_the_host_sends() {
    for kind in Kind::INSTRUMENTS {
        let mut rig = Rig::new(kind);
        let states: Vec<String> =
            std::iter::once(everything(kind)).chain(factory_patches(kind).iter().cloned()).map(|p| p.to_json()).collect();
        let table = table(kind);
        let (mut l, mut r) = (vec![0.0f32; 2048], vec![0.0f32; 2048]);
        let mut processor = rig.processor.take().unwrap();
        let before = counted();
        let (mut loudest, mut moved) = (0.0f32, 0);
        for round in 0..60usize.max(3 * states.len()) {
            if round % 3 == 2 {
                assert!(load(&mut rig.instance, states[round / 3 % states.len()].as_bytes()));
            }
            let frames = [256, 1, 2048, 37, 1000][round % 5];
            let mut list: Vec<(u32, usize)> = (0..24).map(|i| ((i * 13 % frames) as u32, i)).collect();
            list.sort();
            let mut events = EventBuffer::new();
            for (time, i) in list {
                // From the style keys to the right hand.
                let k = 20 + ((round + i) % 76) as u8;
                let event = match i % 12 {
                    0 | 1 => Ev::On(k, 0.8),
                    2 => Ev::Off(k - 1),
                    3 => Ev::Express(k, NoteExpressionType::Tuning, 3.0),
                    4 => Ev::Express(k, NoteExpressionType::Pressure, 0.6),
                    5 => Ev::Midi([0xe0, 5, (round % 128) as u8]),
                    6 => Ev::Midi([0xb0, 64, if round % 2 == 0 { 127 } else { 0 }]),
                    7 => Ev::Midi([0xd0, 90, 0]),
                    8 => Ev::Midi([0x90, 88, 100]),
                    9 => Ev::Choke(k),
                    _ => {
                        // Every parameter gets its turn, at any value.
                        let index = moved % table.len();
                        moved += 1;
                        Ev::Param(index, f64::from(table[index].spec.from_normalized((i * 37 % 100) as f32 / 99.0)))
                    }
                };
                event.push(&mut events, time);
            }
            let mut out_events = EventBuffer::new();
            let input = InputEvents::from_buffer(&events);
            let mut output = OutputEvents::from_buffer(&mut out_events);
            let channels = if round % 4 == 1 { vec![&mut l[..frames]] } else { vec![&mut l[..frames], &mut r[..frames]] };
            let mut outputs = rig.ports.with_output_buffers([AudioPortBuffer {
                latency: 0, channels: AudioPortBufferType::f32_output_only(channels),
            }]);
            let inputs = InputAudioBuffers::empty();
            let song = common::transport_at(120.0, round as f64 * 0.1);
            let song = (round % 7 != 0).then_some(&song);
            audio(|| processor.process(&inputs, &mut outputs, &input, &mut output, None, song)).unwrap();
            assert!(l[..frames].iter().all(|v| v.is_finite() && v.abs() <= 1.0), "{}, round {round}", kind.name());
            loudest = l[..frames].iter().fold(loudest, |m, v| m.max(v.abs()));
            rig.instance.call_on_main_thread_callback();
        }
        assert!(loudest > 0.05 && moved > table.len(), "{} played: {loudest}, {moved} movements", kind.name());
        assert_eq!(counted(), before, "{}: {} allocations or frees while processing", kind.name(), counted() - before);
        audio(|| processor.reset());
        assert_eq!(counted(), before);
        assert!(callback_requests(&rig.instance) > 0, "the names of the right hand keys changed with {:?}", id(0));
        rig.processor = Some(processor);
    }
}

#[test]
fn an_effect_neither_allocates_nor_frees_whatever_somebody_does_at_the_desk() {
    let kind = Kind::Dubwise;
    let core = Core::with_folder(kind, None);
    let mut player = Player::new(&core, SR, 512);
    let (factory, shown) = (factory_patches(kind), string_engine::params::exposed(kind));
    let pads = ["desk_drop", "desk_hold", "desk_kick", "throw", "desk_hand1", "desk_hand2"];
    let before = counted();
    let (mut loudest, mut tails) = (0.0f32, 0.0);
    for round in 0..(2 * factory.len()).max(shown.len() / 4 + 1) {
        core.load_patch(factory[round % factory.len()].clone());
        if round % 3 == 2 {
            rebuild(&core, round);
        }
        for step in 0..6 {
            let pad = string_engine::params::index_of(pads[(round + step) % pads.len()]).unwrap();
            for index in [pad, shown[(4 * round + step) % shown.len()]] {
                let value = if index == pad { (step % 2) as f32 } else { table(kind)[index].spec.from_normalized((step * 5 % 7) as f32 / 6.0) };
                core.param_edit(index, Edit::Begin);
                core.param_edit(index, Edit::Value(f64::from(value)));
                core.param_edit(index, Edit::End);
            }
            let (mut l, mut r) = ([0.0f32; 1024], [0.0f32; 1024]);
            for i in 0..1024 {
                l[i] = 0.3 * (i as f32 * 0.07).sin();
                r[i] = if i == 5 { f32::NAN } else { l[i] };
            }
            let litter = audio(|| {
                let litter = player.receive(&core);
                player.render(&core, &mut l, &mut r, 0);
                core.store_telemetry(&player.engine.telemetry());
                tails += player.engine.tail().unwrap_or(0.0);
                litter
            });
            loudest = l.iter().fold(loudest, |m, v| m.max(v.abs()));
            if litter {
                core.sweep();
            }
        }
        assert_eq!(counted(), before, "round {round}: {} allocations or frees", counted() - before);
    }
    assert!(loudest > 0.2 && tails > 1.0, "{loudest} {tails}");
    core.shutdown();
}

#[test]
fn sounds_that_a_host_loads_while_it_plays_neither_allocate_nor_free_on_the_audio_thread() {
    use plugin_host::Event;
    for kind in Kind::ALL {
        let mut plugin = hosted::hosted(kind);
        let mut playing = hosted::Playing::new(&mut plugin);
        let key = i16::from(kind.range().0) + 12;
        let (before, mut loudest) = (counted(), 0.0f32);
        for index in 0..plugin.sounds().len() {
            let notes = [Event::note_on(0, key, 0.9)];
            let notes = if kind.is_effect() { &[][..] } else { &notes };
            loudest = audio(|| playing.block(notes).iter().fold(loudest, |m, v| m.max(v.abs())));
            plugin.load_sound(index).unwrap();
            for _ in 0..4 {
                loudest = audio(|| playing.block(&[]).iter().fold(loudest, |m, v| m.max(v.abs())));
                plugin.poll();
            }
            assert_eq!(counted(), before, "{kind:?}, sound {index}: {} allocations or frees", counted() - before);
        }
        assert!(loudest > 0.05, "{kind:?} played: {loudest}");
        plugin.deactivate(playing.processor).unwrap();
    }
}
