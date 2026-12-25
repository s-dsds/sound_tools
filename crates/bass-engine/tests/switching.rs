//! Switching things while a note sounds.

mod common;
use bass_engine::params::index_of;
use bass_engine::patch::{TableRef, UserTable};
use bass_engine::render::engine;
use bass_engine::{Engine, Patch, Program};
use common::*;
use std::sync::Arc;

/// The loudest click after `change` relative to the peak, in dB: the worst of twelve moments
/// spread over the wave.
fn worst_click(patch: &Patch, change: &dyn Fn(&mut Engine)) -> f32 {
    worst_click_of(patch, &|e, step| {
        if step == 0 {
            change(e);
        }
    })
}

/// The same for changes that take a while: `change` is called before each of 40 control steps.
fn worst_click_of(patch: &Patch, change: &dyn Fn(&mut Engine, usize)) -> f32 {
    (0..12)
        .map(|k| {
            let at = 24_000 + k * 131;
            let mut e = engine(patch, SR);
            e.transport(BPM, Some(0.0));
            e.note_on(36, 1.0);
            let (mut l, mut r) = (vec![0.0; at + 6000], vec![0.0; at + 6000]);
            e.process(&mut l[..at], &mut r[..at]);
            for (step, (l, r)) in l[at..].chunks_mut(32).zip(r[at..].chunks_mut(32)).enumerate() {
                if step < 40 {
                    change(&mut e, step);
                }
                e.process(l, r);
            }
            db(click(&l[at - 200..at + 3000]) / peak(&l[12_000..]))
        })
        .fold(-200.0, f32::max)
}

fn set(key: &str, value: f32) -> impl Fn(&mut Engine) {
    let i = index_of(key).unwrap();
    move |e| e.values[i] = value
}

/// Checks a list of changes and names all that click.
fn none_click(list: &[(&str, Patch, &str, f32)], limit: f32) {
    let loud: Vec<String> = list
        .iter()
        .map(|(name, patch, key, value)| (name, worst_click(patch, &set(key, *value))))
        .filter(|(_, c)| *c > limit)
        .map(|(name, c)| format!("{name}: {c:.1} dB"))
        .collect();
    assert!(loud.is_empty(), "{}", loud.join("\n"));
}

fn wave(f: impl Fn(f32) -> f32) -> TableRef {
    let samples = (0..2048).map(|i| f(i as f32 / 2048.0 * std::f32::consts::TAU)).collect();
    TableRef::User(Arc::new(UserTable { name: "Wave".into(), samples }))
}

/// Osc 1 alone, playing a sine.
fn osc() -> Patch {
    let mut p = bare().with("sub_on", 0.0).with("osc1_on", 1.0);
    p.tables = std::array::from_fn(|_| wave(f32::sin));
    p
}

/// A sine on the effects bus.
fn wet() -> Patch {
    bare().with("sub_route", 3.0)
}

#[test]
fn another_wavetable_fades_in() {
    for other in [wave(|x| -x.sin()), wave(f32::cos)] {
        let mut q = osc();
        q.tables[0] = other;
        let program = Arc::new(Program::new(&q));
        let c = worst_click(&osc(), &|e| drop(e.set_program(program.clone())));
        assert!(c < -45.0, "{c}");
    }
}

#[test]
fn programs_coming_faster_than_they_fade_do_not_click_and_the_last_one_plays() {
    let programs: Vec<_> = [wave(|x| -x.sin()), wave(f32::cos), wave(|x| (2.0 * x).sin())]
        .into_iter()
        .map(|t| {
            let mut q = osc();
            q.tables[0] = t;
            Arc::new(Program::new(&q))
        })
        .collect();
    let c = worst_click_of(&osc(), &|e, step| drop(e.set_program(programs[step % 3].clone())));
    assert!(c < -40.0, "{c}");
    let mut e = engine(&osc(), SR);
    e.note_on(36, 1.0);
    for i in 0..21 {
        drop(e.set_program(programs[i % 3].clone()));
        run(&mut e, 40.0 / SR);
    }
    run(&mut e, 0.02);
    let mut l = vec![0.0; 9600];
    e.process(&mut l, &mut vec![0.0; 9600]);
    assert!(tone(&l, 130.81, SR) > 10.0 * tone(&l, 65.406, SR), "the one of two cycles");
}

#[test]
fn the_engine_never_holds_the_last_copy_of_a_program_it_let_go_of() {
    let mut e = Engine::new(SR, 512);
    e.note_on(36, 1.0);
    // The caller keeps each until the engine does not hold it any more, as the plugin does.
    let mut kept: Vec<Arc<Program>> = Vec::new();
    let mut returned = 0;
    for _ in 0..50 {
        let program = Arc::new(Program::new(&osc()));
        kept.push(program.clone());
        let old = e.set_program(program);
        // Not even the one the engine was made with: the plugin drops what it gets at once.
        assert!(Arc::strong_count(&old) > 1);
        returned += kept.iter().filter(|k| Arc::ptr_eq(k, &old)).count();
        run(&mut e, 0.01);
        drop(old);
        kept.retain(|k| Arc::strong_count(k) > 1);
        assert!(kept.len() <= 3, "{} held", kept.len());
    }
    assert!(returned >= 46, "each comes back in the end, {returned} so far");
}

#[test]
fn routes_fade_over() {
    let low = bare().on(&["filter1"]).with("filter1_cutoff", 150.0);
    let o = osc().on(&["filter1"]).with("filter1_cutoff", 150.0);
    none_click(
        &[
            ("sub, filter 1 to clean", low.clone().with("sub_route", 0.0), "sub_route", 4.0),
            ("sub, clean to filter 1", low.clone(), "sub_route", 0.0),
            ("sub, filter 1 to both", low.clone().with("sub_route", 0.0), "sub_route", 2.0),
            ("osc, filter 1 to effects", o.clone(), "osc1_route", 3.0),
            ("osc, filter 1 to effects, ringing", o.clone().with("filter1_reso", 0.95), "osc1_route", 3.0),
            ("osc, both to clean", o.with("osc1_route", 2.0), "osc1_route", 4.0),
            ("osc, effects to clean", osc().with("osc1_route", 3.0).on(&["dist1"]), "osc1_route", 4.0),
        ],
        -45.0,
    );
}

#[test]
fn fm_sources_fade_over() {
    let fm = osc().on(&["osc2"]).with("osc2_level", 0.0).with("osc1_fm_source", 1.0).with("osc1_fm", 0.4);
    let sub = fm.clone().with("sub_on", 1.0).with("sub_level", 0.0);
    none_click(
        &[
            ("source off", fm.clone(), "osc2_on", 0.0),
            ("source on", fm.with("osc2_on", 0.0), "osc2_on", 1.0),
            ("another source", sub.clone(), "osc1_fm_source", 3.0),
            ("sub as a source off", sub.with("osc1_fm_source", 3.0), "sub_on", 0.0),
        ],
        -45.0,
    );
}

#[test]
fn the_shape_of_the_sub_fades_over() {
    none_click(&[("triangle", bare(), "sub_shape", 1.0), ("back to sine", bare().with("sub_shape", 1.0), "sub_shape", 0.0)], -45.0);
}

#[test]
fn effects_with_a_delay_line_come_on_without_an_edge() {
    let comb = wet().with("fxfilter_kind", 11.0);
    let flanger = wet().with("phaser_kind", 1.0).with("phaser_mix", 1.0);
    none_click(
        &[
            ("hyper", wet().with("hyper_mix", 1.0), "hyper_on", 1.0),
            ("delay", wet().with("delay_mix", 1.0).with("delay_time", 20.0).with("delay_duck", 0.0), "delay_on", 1.0),
            ("reverb", wet().with("reverb_mix", 1.0), "reverb_on", 1.0),
            ("flanger", flanger.clone(), "phaser_on", 1.0),
            ("flanger to phaser", flanger.clone().on(&["phaser"]), "phaser_kind", 0.0),
            ("phaser to flanger", flanger.on(&["phaser"]).with("phaser_kind", 0.0), "phaser_kind", 1.0),
            ("fx comb", comb, "fxfilter_on", 1.0),
        ],
        -45.0,
    );
}

#[test]
fn voice_filters_switch_without_an_edge() {
    let f = bare().with("sub_route", 0.0).on(&["filter1"]).with("filter1_cutoff", 150.0).with("filter1_reso", 0.5);
    let kind = |k: f32| f.clone().with("filter1_kind", k);
    none_click(
        &[
            ("comb on", kind(11.0).with("filter1_on", 0.0), "filter1_on", 1.0),
            ("comb off", kind(11.0), "filter1_on", 0.0),
            ("ladder to comb", kind(0.0), "filter1_kind", 11.0),
            ("band to comb", kind(6.0), "filter1_kind", 11.0),
            ("high to comb -", kind(7.0), "filter1_kind", 12.0),
            ("comb to comb -", kind(11.0), "filter1_kind", 12.0),
            ("high 12 to 24", kind(7.0), "filter1_kind", 8.0),
            ("low 12 to high 24", kind(3.0), "filter1_kind", 8.0),
        ],
        -45.0,
    );
}

#[test]
fn a_note_right_after_all_off_fades_in() {
    for wait in [0, 2, 5, 9] {
        let c = worst_click_of(&bare(), &|e, step| {
            if step == 0 {
                e.all_off();
            }
            if step == wait {
                e.note_on(36, 1.0);
            }
        });
        assert!(c < -45.0, "{c}");
    }
}

#[test]
fn a_delay_that_fell_silent_does_not_replay_what_it_held() {
    // A long reverb in front of nothing keeps the effects awake while the delay rests.
    let mut p = wet().on(&["delay", "reverb"]).with("delay_time", 20.0).with("delay_feedback", 0.0).with("delay_mix", 1.0);
    p = p.with("delay_duck", 0.0).with("reverb_decay", 20.0).with("reverb_lowcut", 20.0).with("reverb_mix", 0.001);
    let mut e = engine(&p, SR);
    e.transport(BPM, None);
    e.note_on(48, 1.0);
    run(&mut e, 0.1);
    e.note_off(48);
    run(&mut e, 1.0);
    assert!(!e.is_idle());
    // The echo is now to come four beats later: of the next note, and not of the first.
    e.values[index_of("delay_time").unwrap()] = 3.0;
    e.note_on(60, 1.0);
    run(&mut e, 0.1);
    e.note_off(60);
    run(&mut e, 0.2);
    let mut l = vec![0.0; (1.3 * SR) as usize];
    let n = l.len();
    e.process(&mut l, &mut vec![0.0; n]);
    assert!(peak(&l) < 0.01, "{}", peak(&l));
    let mut l = vec![0.0; 9600];
    e.process(&mut l, &mut vec![0.0; 9600]);
    assert!(peak(&l) > 0.05, "its own echo comes");
}

#[test]
fn the_sub_takes_and_gives_back_the_lows_without_a_click() {
    let p = wet();
    none_click(&[("takes", p.clone(), "master_sub_only", 1.0), ("gives back", p.with("master_sub_only", 1.0), "master_sub_only", 0.0)], -45.0);
    let p = wet().on(&["dist1"]).with("master_split", 0.0);
    none_click(&[("low cut on", p.clone(), "dist1_lowcut", 200.0), ("low cut off", p.with("dist1_lowcut", 200.0), "dist1_lowcut", 20.0)], -45.0);
}
