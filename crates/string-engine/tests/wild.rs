//! Anything at all, played through the whole engine: when the keys are up it ends.

mod common;
use common::*;
use string_engine::kind::{RIGHT_KEY, STYLES};
use string_engine::params::{exposed, table};
use string_engine::render::engine;
use string_engine::rig::{names, Category, Rig};
use string_engine::rigs::rigs;
use string_engine::{factory_patches, Engine, Kind, Patch, RigChange};

#[test]
fn a_bow_that_is_taken_up_again_at_once_leaves_the_string_in_the_end() {
    // The first note is still under its bow when the second one starts on the other set of strings.
    let kind = Kind::Upright;
    for then in ["bow", "finger"] {
        for gap in [0.0, 0.01, 0.03, 0.06] {
            let mut e = engine(&dry(kind).with("play_legato", 0.0), SR);
            let style = |name: &str| kind.style_key() + kind.style_named(name).unwrap() as u8;
            e.note_on(style("bow"), 0.8);
            e.note_on(33, 0.8);
            run(&mut e, 0.5);
            e.note_off(33);
            e.note_off(style("bow"));
            run(&mut e, gap);
            e.note_on(style(then), 0.8);
            e.note_on(33, 0.8);
            run(&mut e, 0.4);
            e.note_off(33);
            e.note_off(style(then));
            assert!(until_idle(&mut e, 4.0).is_some(), "bow, {gap} s, {then}: drones on");
        }
    }
}

/// Keys, styles, strokes, wheels and knobs in any order, and then all keys up. The seconds until it
/// sleeps, or None. Rigs come and go meanwhile. Nothing in the sound rings on by itself: no springs, no room,
/// no loops, and what goes into an echo comes back once.
fn play(kind: Kind, seed: u64) -> (Option<f64>, Vec<String>) {
    let mut rng = Rng(0x1234_5678_9abc + seed * 7919);
    let mut patch = Patch::init(kind);
    let quiet = |p: &mut Patch| {
        p.set("hand_release", 200.0);
        let mut board = p.board();
        for i in 0..board.rig.boxes.len() {
            match board.rig.device(i).map(|m| m.category) {
                Some(Category::Spaces) => board.knobs[i][0] = 0.0,
                Some(Category::Echoes) => _ = board.set(i, "feedback", 0.0) && board.set(i, "spring", 0.0),
                _ => {}
            }
        }
        let late = board.rig.plan().late;
        board.rig.cables.iter_mut().zip(late).filter(|(_, late)| *late).for_each(|(c, _)| *c = None);
        p.set_board(&board);
    };
    let turn = |p: &mut Patch, rng: &mut Rng| {
        let shown: Vec<usize> = exposed(kind).iter().copied().filter(|i| names::in_use(&p.rig, kind, *i)).collect();
        let i = shown[rng.below(shown.len() as u64) as usize];
        let spec = &table(kind)[i].spec;
        p.values[i] = spec.sanitize(spec.min + (spec.max - spec.min) * rng.unit());
        format!("{} {}", names::name(&p.rig, kind, i), names::text(&p.rig, kind, i, p.values[i]))
    };
    let change = |e: &mut Engine, now: &Rig, p: &Patch| {
        // It may still be busy with the last one.
        let mut change = RigChange::new(now, &p.rig, &p.values, SR);
        while !e.set_rig(&mut change) {
            run(e, 0.002);
        }
    };
    let mut log: Vec<String> = (0..exposed(kind).len() / 4).map(|_| turn(&mut patch, &mut rng)).collect();
    patch.grooves = factory_patches(kind)[1].grooves;
    quiet(&mut patch);
    let mut e = engine(&patch, SR);
    let (mut down, mut most) = (Vec::new(), 0.0f64);
    let (low, high) = kind.range();
    for _ in 0..60 {
        let mut on = |key: u8, velocity: f32, down: &mut Vec<u8>| {
            e.note_on(key, velocity);
            down.push(key);
            log.push(format!("on {key}"));
        };
        match rng.below(13) {
            0..=4 => on(low + rng.below(u64::from(high - low) + 1) as u8, rng.unit(), &mut down),
            // The bow is the last but one of twelve and the likeliest to hang.
            5 if kind == Kind::Upright => on(kind.style_key() + kind.style_named("bow").unwrap() as u8, 0.8, &mut down),
            5 | 6 => on(kind.style_key() + rng.below(STYLES as u64) as u8, 0.8, &mut down),
            7 => on(RIGHT_KEY + rng.below(12) as u8, 0.8, &mut down),
            8 | 9 if !down.is_empty() => {
                let key = down.swap_remove(rng.below(down.len() as u64) as usize);
                e.note_off(key);
                log.push(format!("off {key}"));
            }
            10 => {
                e.pitch_bend(rng.unit() * 2.0 - 1.0);
                e.mod_wheel(rng.unit());
            }
            11 => {
                log.push(turn(&mut patch, &mut rng));
                quiet(&mut patch);
                e.set_values(&patch.values);
            }
            12 => {
                let rig = &rigs()[rng.below(rigs().len() as u64) as usize];
                patch.set_board(&rig.board);
                quiet(&mut patch);
                let now = *e.rig();
                change(&mut e, &now, &patch);
                log.push(format!("rig {}", rig.name()));
            }
            _ => {}
        }
        let seconds = [0.001, 0.005, 0.02, 0.05, 0.15][rng.below(5) as usize];
        log.push(format!("{seconds} s"));
        for x in run(&mut e, seconds) {
            assert!(x.iter().all(|v| v.is_finite()), "{kind:?} seed {seed}: {log:?}");
            most = most.max(peak(&x));
        }
    }
    assert!(most <= 1.0, "{kind:?} seed {seed}: {most}");
    down.iter().for_each(|k| e.note_off(*k));
    e.mod_wheel(0.0);
    log.push("all up".into());
    // Falls and dives take their time, and an echo of two bars at a slow tempo comes back late.
    (until_idle(&mut e, 15.0), log)
}

/// More of them with WILD=2000 in the environment.
fn plays_end(kind: Kind) {
    let plays = std::env::var("WILD").ok().and_then(|n| n.parse().ok()).unwrap_or(24);
    let mut longest = 0.0f64;
    for seed in 0..plays {
        match play(kind, seed) {
            (Some(seconds), _) => longest = longest.max(seconds),
            (None, log) => panic!("{kind:?} seed {seed} never ends: {}", log.join(", ")),
        }
    }
    println!("{kind:?}: {plays} plays, the longest took {longest:.2} s to end");
}

#[test]
fn whatever_is_played_on_upright_ends() {
    plays_end(Kind::Upright);
}
#[test]
fn whatever_is_played_on_offbeat_ends() {
    plays_end(Kind::Offbeat);
}
#[test]
fn whatever_is_played_on_wacka_ends() {
    plays_end(Kind::Wacka);
}
#[test]
fn whatever_is_played_on_roots_ends() {
    plays_end(Kind::Roots);
}
