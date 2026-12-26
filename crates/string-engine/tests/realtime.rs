//! Nothing allocates once it is created, and nothing is freed: every allocation of this thread is counted.

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use string_engine::kind::{Kind, RIGHT_KEY};
use string_engine::params::{exposed, table};
use string_engine::patch::{Degree, Grid, Groove, Part, Patch, Step, Stroke};
use string_engine::player::Player;
use string_engine::rig::Unit;
use string_engine::rigs::rigs;
use string_engine::{Engine, RigChange, Telemetry};

struct Counting;

thread_local! {
    static ALLOCATIONS: Cell<usize> = const { Cell::new(0) };
}

fn count() {
    // While a thread ends there is nobody left to count for.
    let _ = ALLOCATIONS.try_with(|n| n.set(n.get() + 1));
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

/// A small deterministic random source.
struct Rng(u64);
impl Rng {
    fn below(&mut self, n: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 20) % n
    }
    fn unit(&mut self) -> f32 {
        self.below(10_001) as f32 / 10_000.0
    }
}

fn busy_patch(kind: Kind, rng: &mut Rng) -> Patch {
    let mut patch = Patch::init(kind);
    for groove in &mut patch.grooves {
        *groove = Groove::empty();
        groove.grid = Grid::ALL[rng.below(4) as usize];
        for step in &mut groove.steps {
            *step = Step {
                on: rng.below(3) > 0,
                style: rng.below(12) as u8,
                velocity: rng.unit(),
                degree: Degree::ALL[rng.below(14) as usize],
                part: Part::ALL[rng.below(4) as usize],
                stroke: Stroke::ALL[rng.below(3) as usize],
                shift: rng.below(5) as i8 - 2,
                wah: rng.unit(),
                ..Step::OFF
            };
        }
    }
    patch
}

#[test]
fn playing_never_allocates() {
    let mut allocated = Vec::new();
    for kind in Kind::INSTRUMENTS {
        let mut rng = Rng(kind as u64 * 977 + 5);
        // The list of what an instrument shows is made on first use, by this test and not the player.
        assert!(!exposed(kind).is_empty());
        let mut patch = busy_patch(kind, &mut rng);
        let mut player = Player::new(kind, 48_000.0);
        player.set_grooves(&patch.grooves);
        let mut view = Telemetry::default();
        let mut movements = 0;
        let before = ALLOCATIONS.with(Cell::get);
        for round in 0..30_000 {
            match rng.below(12) {
                0..=3 => {
                    let key = kind.style_key() + rng.below(u64::from(RIGHT_KEY + 12 - kind.style_key())) as u8;
                    if round % 3 == 0 {
                        player.note_on_string(key, rng.unit(), (round / 3 % 9) as u8);
                    } else {
                        player.note_on(key, rng.unit());
                    }
                }
                4..=7 => player.note_off(rng.below(128) as u8),
                8 => {
                    let i = exposed(kind)[rng.below(exposed(kind).len() as u64) as usize];
                    let spec = &table(kind)[i].spec;
                    patch.values[i] = spec.sanitize(spec.min + (spec.max - spec.min) * rng.unit());
                    player.set_values(&patch.values);
                }
                9 => player.mod_wheel(rng.unit()),
                10 => player.pressure(rng.unit()),
                _ => player.pitch_bend(rng.unit() * 2.0 - 1.0),
            }
            match round % 5_000 {
                4_000 => player.all_notes_off(),
                4_500 => player.all_off(),
                4_900 => player.reset(),
                4_950 => player.set_grooves(&patch.grooves),
                _ => {}
            }
            let beat = (round % 700 > 100).then_some(f64::from(round % 700) * 0.011);
            player.transport(120.0, beat);
            player.advance(256, |_, _| movements += 1);
            player.show(&mut view);
        }
        allocated.push(ALLOCATIONS.with(Cell::get) - before);
        assert!(movements > 10_000, "{kind:?} plays: {movements}");
    }
    assert_eq!(allocated, [0; 4]);
}

/// One change after the other, made ahead, as another thread would make them.
fn changes(first: &Patch) -> Vec<RigChange> {
    let mut patch = first.clone();
    let mut now = first.rig;
    let mut next = |board| {
        patch.set_board(board);
        let change = RigChange::new(&now, &patch.rig, &patch.values, 48_000.0);
        now = patch.rig;
        change
    };
    rigs().iter().chain(rigs().iter().rev()).map(|r| next(&r.board)).collect()
}

#[test]
fn the_engine_never_allocates_either() {
    let mut allocated = Vec::new();
    for kind in Kind::INSTRUMENTS {
        let mut rng = Rng(kind as u64 * 5 + 77);
        assert!(!exposed(kind).is_empty());
        let mut patch = busy_patch(kind, &mut rng);
        let mut e = Engine::new(kind, 48_000.0, 512);
        let (mut l, mut r) = (vec![0.0; 512], vec![0.0; 512]);
        let (mut sum, mut slept) = (0.0, 0);
        let mut e_rig = changes(&Patch::init(kind));
        let mut taken = 0;
        let mut old: Vec<Unit> = Vec::with_capacity(1000);
        let before = ALLOCATIONS.with(Cell::get);
        e.set_grooves(&patch.grooves);
        e.set_values(&patch.values);
        for round in 0..3_000 {
            match rng.below(12) {
                pick @ 0..=3 => {
                    let key = kind.style_key() + rng.below(u64::from(RIGHT_KEY + 12 - kind.style_key())) as u8;
                    if pick == 0 { e.note_on_string(key, rng.unit(), (round % 9) as u8) } else { e.note_on(key, rng.unit()) }
                }
                4..=6 => e.note_off(rng.below(128) as u8),
                7 | 8 => {
                    let i = exposed(kind)[rng.below(exposed(kind).len() as u64) as usize];
                    let spec = &table(kind)[i].spec;
                    patch.values[i] = spec.sanitize(spec.min + (spec.max - spec.min) * rng.unit());
                    e.set_values(&patch.values);
                }
                9 => e.mod_wheel(rng.unit()),
                10 => e.choke(rng.below(128) as u8),
                _ => e.pitch_bend(rng.unit() * 2.0 - 1.0),
            }
            if round % 11 == 0 && round % 500 < 400 {
                e.kick((round / 11 % 14) as u8, rng.unit());
            }
            match round % 500 {
                400 => e.all_notes_off(),
                450 => e.all_off(),
                460 => slept += usize::from(e.is_idle()),
                490 => e.reset(),
                495 => e.set_grooves(&patch.grooves),
                _ => {}
            }
            if rng.below(40) == 0 && taken < e_rig.len() && e.set_rig(&mut e_rig[taken]) {
                patch.values = e_rig[taken].values;
                taken += 1;
            }
            old.extend(std::iter::from_fn(|| e.retired()));
            let n = 1 + rng.below(512) as usize;
            e.transport(120.0, (round % 70 > 10).then_some(f64::from(round % 70) * 0.021));
            e.process(&mut l[..n], &mut r[..n]);
            sum += f64::from(l[0].abs()) + f64::from(e.telemetry().peak[0]);
        }
        allocated.push(ALLOCATIONS.with(Cell::get) - before);
        assert!(sum > 1.0 && slept < 6, "{kind:?} plays");
        assert!(taken > 40 && old.len() > 100, "{kind:?}: {taken} rigs came, {} old devices went", old.len());
    }
    assert_eq!(allocated, [0; 4]);
}
