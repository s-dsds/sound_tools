//! Notes in, sound out.

mod common;
use common::*;
use string_engine::params::{exposed, index_of, table};
use string_engine::render::{engine, BEND, WHEEL};
use string_engine::{factory_patches, factory_take, render, Kind, Patch, RenderNote};
use string_model::analysis::{band_db, tone};

/// Something is always going on: keys, style keys, wheels, and knobs that move.
fn busy(patch: &Patch, seed: u64, sizes: &[usize]) -> [Vec<f32>; 2] {
    let kind = patch.kind;
    let mut rng = Rng(seed);
    let mut e = engine(patch, SR);
    let mut values = patch.values;
    e.transport(120.0, Some(0.0));
    let (mut l, mut r) = (vec![0.0; 48_000], vec![0.0; 48_000]);
    let (mut at, mut size) = (0, sizes.iter().cycle());
    for event in 0..60 {
        match rng.below(8) {
            0..=2 => e.note_on(keys(kind)[0] + rng.below(15) as u8, rng.unit()),
            3 | 4 => (0..15).filter(|_| rng.below(2) == 0).for_each(|k| e.note_off(keys(kind)[0] + k)),
            5 => e.note_on(kind.style_key() + rng.below(12) as u8, 0.8),
            6 => e.mod_wheel(rng.unit()),
            _ => {
                let i = exposed(kind)[rng.below(exposed(kind).len() as u64) as usize];
                let spec = &table(kind)[i].spec;
                values[i] = spec.sanitize(spec.min + (spec.max - spec.min) * rng.unit());
                e.set_values(&values);
            }
        }
        let end = (event + 1) * 800;
        while at < end {
            let n = (*size.next().unwrap()).min(end - at);
            e.process(&mut l[at..at + n], &mut r[at..at + n]);
            at += n;
        }
    }
    [l, r]
}

#[test]
fn the_size_of_the_blocks_changes_nothing_at_all() {
    std::thread::scope(|scope| {
        for kind in Kind::INSTRUMENTS {
            scope.spawn(move || {
                for (patch, seed) in factory_patches(kind).iter().zip([7u64, 99]) {
                    let whole = busy(patch, seed, &[800]);
                    assert!(peak(&whole[0]) > 0.01, "{kind:?} plays");
                    for sizes in [&[1usize, 31][..], &[32], &[64, 17, 333]] {
                        assert!(busy(patch, seed, sizes) == whole, "{kind:?} {} in blocks of {sizes:?}", patch.name);
                    }
                }
            });
        }
    });
}

#[test]
fn the_same_notes_sound_the_same_every_time() {
    for kind in Kind::INSTRUMENTS {
        let patch = &factory_patches(kind)[1];
        let play = |e: &mut string_engine::Engine| {
            e.transport(100.0, Some(0.0));
            e.note_on(keys(kind)[0], 0.8);
            run(e, 0.6)
        };
        let mut e = engine(patch, SR);
        let first = play(&mut e);
        assert!(play(&mut engine(patch, SR)) == first, "{kind:?}: to the last bit in a new engine");
        e.mod_wheel(0.7);
        run(&mut e, 0.1);
        e.reset();
        assert!(e.is_idle(), "{kind:?}");
        assert!(play(&mut e) == first, "{kind:?}: to the last bit after a reset");
    }
}

#[test]
fn after_the_last_key_it_falls_silent_and_asleep() {
    // The instruments as they are, to the point. That every preset ends is in `presets.rs`.
    for kind in Kind::INSTRUMENTS {
        let mut e = engine(&Patch::init(kind), SR);
        assert!(e.is_idle());
        e.transport(120.0, Some(0.0));
        keys(kind).iter().for_each(|k| e.note_on(*k, 0.9));
        run(&mut e, 1.0);
        assert!(!e.is_idle());
        keys(kind).iter().for_each(|k| e.note_off(*k));
        let mut heard = 0.0;
        let mut seconds = 0.0;
        while !e.is_idle() {
            assert!(seconds < 3.0, "{kind:?} never sleeps");
            seconds += 0.02;
            if run(&mut e, 0.02).iter().any(|x| peak(x) > 1e-6) {
                heard = seconds;
            }
        }
        // Not before the tail is over, and no more than a moment after it is 120 dB down.
        assert!(heard > 0.05 && seconds - heard < 0.6, "{kind:?} is heard for {heard:.2} s and awake for {seconds:.2}");
        assert!(run(&mut e, 0.5).iter().flatten().all(|x| *x == 0.0), "{kind:?}: silence is silence");
        // And it wakes again.
        e.note_on(keys(kind)[0], 0.9);
        assert!(peak(&run(&mut e, 0.3)[0]) > 0.02, "{kind:?} wakes");
    }
}

#[test]
fn whatever_is_done_to_it_it_neither_breaks_nor_hangs() {
    std::thread::scope(|scope| {
        for kind in Kind::INSTRUMENTS {
            scope.spawn(move || {
                let mut rng = Rng(kind as u64 * 31 + 11);
                let patch = &factory_patches(kind)[1];
                let mut values = patch.values;
                let mut e = engine(patch, SR);
                let odd = [f32::NAN, f32::INFINITY, -f32::INFINITY, -1.0, 1e30];
                for round in 0..1500 {
                    for _ in 0..rng.below(4) {
                        let any = if rng.below(12) == 0 { odd[rng.below(5) as usize] } else { rng.unit() };
                        match rng.below(12) {
                            0..=3 => e.note_on(rng.below(128) as u8, any),
                            4..=6 => e.note_off(rng.below(128) as u8),
                            7 => e.mod_wheel(any),
                            8 => e.pressure(any),
                            9 => e.pitch_bend(2.0 * any - 1.0),
                            10 => e.choke(rng.below(128) as u8),
                            _ => {
                                let i = rng.below(values.len() as u64) as usize;
                                let spec = &table(kind)[i].spec;
                                values[i] = if any.is_finite() { spec.min + (spec.max - spec.min) * any } else { any };
                                e.set_values(&values);
                            }
                        }
                    }
                    match rng.below(300) {
                        0 => e.all_off(),
                        1 => e.all_notes_off(),
                        2 => e.reset(),
                        3 => e.transport(f64::NAN, Some(f64::INFINITY)),
                        n if n < 60 => e.transport(40.0 + n as f64 * 6.0, (n % 3 > 0).then_some(f64::from(round) * 0.02)),
                        _ => {}
                    }
                    let out = run(&mut e, 0.004);
                    let top = out.iter().map(|x| peak(x)).fold(0.0, f64::max);
                    assert!(out.iter().flatten().all(|x| x.is_finite()) && top <= 1.0, "{kind:?} round {round}: {top}");
                }
                e.set_values(&Patch::init(kind).values);
                (0..128).for_each(|k| e.note_off(k));
                assert!(until_idle(&mut e, 25.0).is_some(), "{kind:?} hangs");
            });
        }
    });
}

#[test]
fn a_note_is_there_at_once() {
    for kind in Kind::INSTRUMENTS {
        let x = render(&dry(kind), SR, &notes(&keys(kind)[..1], 1.0, 1.0, 0.8), 120.0, 1.0);
        let m = mono(&x);
        assert_eq!(peak(part(&m, 0.0, 0.4999)), 0.0, "{kind:?} is silent before");
        let (first, all) = (peak(part(&m, 0.5, 0.508)), peak(part(&m, 0.5, 0.7)));
        assert!(first > 0.2 * all, "{kind:?}: {first} of {all} within 8 ms");
    }
}

#[test]
fn the_four_are_as_loud_as_each_other_and_leave_room() {
    let loud: Vec<f64> = every_take()
        .into_iter()
        .map(|(kind, take)| {
            let p = factory_take(kind, 0, take).clone().with("play_style", if kind.is_guitar() { 1.0 } else { 0.0 });
            let x = render(&p, SR, &notes(keys(kind), 1.0, 2.0, 1.0), 120.0, 1.6);
            let top = db(peak(&x[0]).max(peak(&x[1])));
            // As loud as the others, but valves and tape have rounded the peaks of Roots.
            let least = if kind == Kind::Roots { -14.0 } else { -12.0 };
            assert!((least..=-2.5).contains(&top), "{kind:?} {take} peaks at {top:.1} dB");
            loudness(&x)
        })
        .collect();
    let (low, high) = (loud.iter().cloned().fold(0.0, f64::min), loud.iter().cloned().fold(-99.0, f64::max));
    // At full force a strum of a clean guitar gets away from a bass whose valves are full.
    assert!(high - low < 4.0, "{loud:.1?} LUFS");
}

#[test]
fn at_the_usual_touch_the_four_are_level_too() {
    let level = |(kind, take): (Kind, usize)| {
        let p = factory_take(kind, 0, take).clone().with("play_style", if kind.is_guitar() { 1.0 } else { 0.0 });
        loudness(&render(&p, SR, &notes(keys(kind), 1.0, 2.0, 0.78), 120.0, 1.6))
    };
    let loud: Vec<f64> = every_take().into_iter().map(level).collect();
    let (low, high) = (loud.iter().cloned().fold(0.0, f64::min), loud.iter().cloned().fold(-99.0, f64::max));
    assert!(high - low < 2.5, "{loud:.1?} LUFS");
}

#[test]
fn soft_is_far_softer_and_darker_than_hard() {
    for kind in Kind::INSTRUMENTS {
        let p = dry(kind).with("play_velocity", 1.0).with("play_touch", 0.0);
        let split = if kind.is_guitar() { 1500.0 } else { 400.0 };
        let of = |v: f32| {
            let m = mono(&render(&p, SR, &notes(keys(kind), 1.0, 2.0, v), 120.0, 1.2));
            let band = |a, b| band_db(&m, SR, 23_900, 4096, a, b);
            (db(peak(&m)), band(split, 12_000.0) - band(20.0, split))
        };
        let (soft, hard) = (of(0.1), of(1.0));
        assert!(hard.0 - soft.0 > 18.0, "{kind:?}: {soft:.1?} to {hard:.1?}");
        assert!(hard.1 - soft.1 > 4.0, "{kind:?} is hardly darker: {soft:.1?} to {hard:.1?}");
    }
}

#[test]
fn basses_have_a_bottom() {
    for kind in [Kind::Upright, Kind::Roots] {
        for key in [31u8, 33] {
            let m = mono(&render(&dry(kind), SR, &notes(&[key], 1.0, 3.0, 0.8), 120.0, 1.2));
            let partial = |n: usize| db(tone(&m, SR, hz(key.into()) * n as f64, 33_600, 19_200).0);
            let most = (1..=10).map(partial).fold(-200.0, f64::max);
            assert!(partial(1) > most - 6.0, "{kind:?} {key}: {:.1} under {most:.1}", partial(1));
        }
    }
}

#[test]
fn every_style_is_heard_and_none_jumps_out() {
    // With the tape, which is what rounds the peaks.
    let as_it_comes = |kind, take| factory_take(kind, 0, take).clone().with("play_human", 0.0);
    std::thread::scope(|scope| {
        for (kind, take) in every_take() {
            scope.spawn(move || {
                for (_, name, _) in style_keys(kind) {
                    let x = render(&as_it_comes(kind, take), SR, &styled(kind, name, keys(kind), 0.8), 120.0, 1.2);
                    let (loud, top) = (loudness(&x), db(peak(&x[0]).max(peak(&x[1]))));
                    // What lasts 20 ms is far quieter in a window of 400 than it is to the ear.
                    let least = if matches!(name, "ghost" | "scratch" | "knock") { -36.5 } else { -29.5 };
                    assert!((least..-14.0).contains(&loud) && top < -1.5, "{kind:?} {take} {name}: {loud:.1} LUFS, peak {top:.1} dB");
                }
            });
        }
    });
}

#[test]
fn a_chop_is_short_and_so_is_a_scratch() {
    for (kind, chop, long) in [(Kind::Offbeat, "chop", 0.085), (Kind::Wacka, "stab", 0.11)] {
        for (style, by) in [(chop, long + 0.045), ("scratch", 0.075)] {
            let m = mono(&render(&dry(kind), SR, &styled(kind, style, keys(kind), 0.8), 120.0, 1.5));
            let (note, rest) = (peak(part(&m, 0.5, 0.56)), peak(part(&m, 0.5 + by, 1.5)));
            assert!(db(rest / note) < -18.0, "{kind:?} {style}: {:.1} dB after {by} s", db(rest / note));
        }
    }
}

#[test]
fn harmonics_are_up_where_they_belong() {
    for (kind, key, n) in [(Kind::Upright, 33u8, 2.0), (Kind::Roots, 33, 2.0), (Kind::Offbeat, 57, 2.0), (Kind::Wacka, 57, 2.0)] {
        let p = if kind.is_guitar() { dry(kind).pick("chord_keys", "Single notes") } else { dry(kind) };
        let m = mono(&render(&p, SR, &styled(kind, "harmonic", &[key], 0.8), 120.0, 1.5));
        let partial = |n: f64| db(tone(&m, SR, hz(key.into()) * n, 33_600, 14_400).0);
        // The thick strings of a bass keep some of their open note under the finger, an octave down.
        let least = if kind.is_guitar() { 20.0 } else { 14.0 };
        assert!(partial(n) > partial(1.0) + least, "{kind:?}: {:.1} against {:.1} of the open note", partial(n), partial(1.0));
    }
}

#[test]
fn a_ghost_is_over_when_it_is_over() {
    // Strings used to fall asleep under the hand with a thump, half a second later. And fingers on a
    // thick string cut a piece of it off that rang on: higher up the neck more than on the open one.
    for (kind, key) in [Kind::Upright, Kind::Roots].into_iter().flat_map(|k| [33u8, 36, 41, 48, 55].map(|key| (k, key))) {
        let m = mono(&render(&dry(kind), SR, &styled(kind, "ghost", &[key], 0.8), 120.0, 1.6));
        let after = db(rms(part(&m, 0.62, 0.72)) / rms(part(&m, 0.5, 0.54)));
        assert!(after < -14.0, "{kind:?} {key} rings on: {after:.1} dB");
        let late = (0..16).map(|i| 0.75 + 0.05 * f64::from(i));
        let thump = |t: f64| peak(part(&m, t + 0.05, t + 0.1)) - peak(part(&m, t, t + 0.05));
        let worst = late.map(thump).fold(0.0, f64::max);
        assert!(worst < 0.01 * peak(&m), "{kind:?} {key}: {:.1} dB comes back", db(worst / peak(&m)));
    }
}

#[test]
fn a_note_is_as_loud_right_after_another_as_alone() {
    for kind in [Kind::Offbeat, Kind::Wacka, Kind::Roots] {
        let mut p = dry(kind).with("play_style", if kind.is_guitar() { 1.0 } else { 0.0 });
        p = if kind.is_guitar() { p.pick("chord_keys", "Single notes") } else { p.with("comp_on", 0.0) };
        let low = keys(kind)[0];
        for before in [low, low + 2] {
            let two = [RenderNote::new(1.0, 0.45, before, 0.8), RenderNote::new(1.5, 1.0, low, 0.8)];
            let of = |notes: &[RenderNote]| db(rms(part(&mono(&render(&p, SR, notes, 120.0, 1.2)), 0.77, 0.9)));
            let (after, alone) = (of(&two), of(&two[1..]));
            assert!((after - alone).abs() < 2.0, "{kind:?} after {before}: {after:.1} dB, alone {alone:.1}");
        }
    }
}

#[test]
fn a_hammered_note_and_a_slide_sound_like_the_string_they_are_on() {
    // Highs against lows of the note it goes to, and of the same note plucked.
    for (kind, low) in [(Kind::Upright, 35u8), (Kind::Roots, 35)] {
        let alone = [RenderNote::new(2.0, 1.0, low + 2, 0.78)];
        let two = [RenderNote::new(1.0, 1.3, low, 0.78), alone[0].clone()];
        for (what, legato) in [("hammered", 1.0), ("slid to", 2.0)] {
            let of = |notes: &[RenderNote]| {
                let m = mono(&render(&dry(kind).with("play_legato", legato).with("play_slide", 60.0), SR, notes, 120.0, 1.6));
                let band = |a, b| band_db(&m, SR, 47_900, 4096, a, b);
                (db(rms(part(&m, 1.0, 1.12))), band(400.0, 12_000.0) - band(20.0, 400.0))
            };
            let (joined, plucked) = (of(&two), of(&alone));
            assert!((-5.0..2.0).contains(&(joined.0 - plucked.0)), "{kind:?} {what}: {joined:.1?}, plucked {plucked:.1?} dB");
            assert!(joined.1 - plucked.1 < 4.0, "{kind:?} {what} clacks: {joined:.1?}, plucked {plucked:.1?} dB");
        }
    }
}

#[test]
fn a_legato_line_has_no_holes() {
    for kind in Kind::INSTRUMENTS {
        let mut p = dry(kind).pick("play_legato", "Hammer").with("play_style", if kind.is_guitar() { 1.0 } else { 0.0 });
        if kind.is_guitar() {
            p = p.pick("chord_keys", "Single notes");
        }
        let low = keys(kind)[0];
        let line: Vec<RenderNote> =
            [0u8, 2, 0, 2, 3, 2, 0].iter().enumerate().map(|(i, k)| RenderNote::new(1.0 + 0.5 * i as f64, 0.55, low + k, 0.8)).collect();
        let m = mono(&render(&p, SR, &line, 120.0, 2.4));
        let level = |i: usize| db(rms(part(&m, 0.52 + 0.25 * i as f64, 0.7 + 0.25 * i as f64)));
        let levels: Vec<f64> = (0..line.len()).map(level).collect();
        assert!(levels.iter().all(|l| *l > levels[0] - 10.0 && *l < levels[0] + 5.0), "{kind:?}: {levels:.1?}");
    }
}

#[test]
fn bend_and_tune_move_the_pitch() {
    for kind in Kind::INSTRUMENTS {
        let mut p = dry(kind).with("play_style", if kind.is_guitar() { 1.0 } else { 0.0 });
        if kind.is_guitar() {
            p = p.pick("chord_keys", "Single notes");
        }
        let key = keys(kind)[0];
        let level = |p: &Patch, more: &[RenderNote], at: f64| {
            let all = [&notes(&[key], 1.0, 3.0, 0.8)[..], more].concat();
            tone(&mono(&render(p, SR, &all, 120.0, 1.2)), SR, hz(at), 33_600, 24_000).0
        };
        let key = f64::from(key);
        assert!(level(&p, &[], key) > 4.0 * level(&p, &[], key + 2.0), "{kind:?}");
        let up = [RenderNote::new(0.0, 8.0, BEND, 1.0)];
        assert!(level(&p, &up, key + 2.0) > 4.0 * level(&p, &up, key), "{kind:?} bends two semitones");
        let high = p.clone().with("play_tune", 466.0);
        assert!(level(&high, &[], key + 1.0) > 3.0 * level(&high, &[], key), "{kind:?} is tuned up");
    }
}

#[test]
fn it_sounds_the_same_at_every_sample_rate() {
    for kind in Kind::INSTRUMENTS {
        let of = |sr: f64| {
            let m = mono(&render(&dry(kind), sr, &notes(keys(kind), 1.0, 2.0, 0.8), 120.0, 1.0));
            let part = &m[(0.5 * sr) as usize..];
            let f = hz(keys(kind)[0].into());
            let partial = |n: f64| db(tone(part, sr, f * n, (0.02 * sr) as usize, (0.3 * sr) as usize).0);
            [db(rms(part)), partial(1.0), partial(2.0)]
        };
        let at = [44_100.0, 48_000.0, 96_000.0, 192_000.0].map(of);
        for other in &at {
            let off = other.iter().zip(&at[1]).map(|(a, b)| (a - b).abs()).fold(0.0, f64::max);
            assert!(off < 2.0, "{kind:?}: {at:.1?}");
        }
    }
}

#[test]
fn all_off_is_silence_and_the_next_note_plays() {
    for kind in Kind::INSTRUMENTS {
        let mut e = engine(&factory_patches(kind)[1].clone().on(&["echo"]).with("echo_send", 1.0), SR);
        e.note_on(keys(kind)[0], 1.0);
        run(&mut e, 0.4);
        e.all_off();
        run(&mut e, 0.01);
        assert_eq!(peak(&run(&mut e, 0.4)[0]), 0.0, "{kind:?}");
        e.note_on(keys(kind)[0], 1.0);
        // Long enough for the first chop of a pattern to come.
        assert!(peak(&run(&mut e, 0.8)[0]) > 0.02, "{kind:?} plays on");
    }
}

#[test]
fn the_display_shows_what_happens() {
    for kind in Kind::INSTRUMENTS {
        let mut e = engine(&dry(kind).with("play_style", if kind.is_guitar() { 1.0 } else { 0.0 }), SR);
        let rest = e.telemetry();
        assert!(rest.strings.iter().all(|s| s.level == 0.0) && rest.peak == [0.0; 2], "{kind:?}");
        e.note_on(keys(kind)[0], 1.0);
        run(&mut e, 0.05);
        let level = |e: &string_engine::Engine| e.telemetry().strings.iter().map(|s| s.level).fold(0.0, f32::max);
        let hard = level(&e);
        assert!(hard > 0.55 && e.telemetry().peak[0] > 0.05, "{kind:?}: {hard} right after a hard stroke");
        run(&mut e, 1.0);
        let later = level(&e);
        assert!(later < 0.8 * hard && later > 0.0, "{kind:?} falls: {later}");
        e.note_off(keys(kind)[0]);
        until_idle(&mut e, 12.0);
        assert!(level(&e) == 0.0 && e.telemetry().peak == [0.0; 2], "{kind:?}");
    }
}

#[test]
fn a_string_that_is_pointed_at_is_the_one_that_is_seen_to_swing_and_to_bend() {
    for kind in Kind::INSTRUMENTS {
        let single = if kind.is_guitar() { ("chord_keys", 3.0) } else { ("play_legato", 0.0) };
        let mut e = engine(&dry(kind).with("play_style", if kind.is_guitar() { 1.0 } else { 0.0 }).with(single.0, single.1), SR);
        // The same key on every string that has it, one after the other.
        let key = kind.tuning()[2] + 3;
        let struck = |e: &string_engine::Engine| e.telemetry().strings.map(|s| s.hits);
        for string in 0..3u8 {
            let before = struck(&e);
            e.note_on_string(key, 0.8, string);
            run(&mut e, 0.1);
            let (after, t) = (struck(&e), e.telemetry());
            let hit: Vec<usize> = (0..after.len()).filter(|s| after[*s] != before[*s]).collect();
            assert_eq!(hit, [usize::from(string)], "{kind:?}");
            let s = &t.strings[usize::from(string)];
            assert!(s.held && s.level > 0.05 && s.bend == 0.0, "{kind:?} {s:?}");
            assert_eq!(f32::from(kind.tuning()[usize::from(string)]) + s.fret, f32::from(key));
            e.pitch_bend(1.0);
            run(&mut e, 0.1);
            assert_eq!(e.telemetry().strings[usize::from(string)].bend, 2.0, "{kind:?}");
            e.note_off(key);
            assert!(until_idle(&mut e, 12.0).is_some(), "{kind:?}: a key that comes up ends it");
            // The wheel is still up, but there is nothing for it to pull; nor is there when it goes back.
            assert!(e.telemetry().strings.iter().all(|s| s.bend == 0.0), "{kind:?} at rest");
            e.pitch_bend(0.0);
            run(&mut e, 0.1);
        }
        // What is no string and no key does no harm, and no number is a usual touch.
        for (key, velocity, string) in [(key, f32::NAN, 200), (255, 0.8, 255), (0, f32::INFINITY, 0), (128, -1.0, 6)] {
            e.note_on_string(key, velocity, string);
            run(&mut e, 0.05);
            assert_eq!(e.is_idle(), key != kind.tuning()[2] + 3, "{kind:?} {key} on {string}");
            e.note_off(key);
            assert!(until_idle(&mut e, 12.0).is_some());
        }
    }
}

#[test]
fn the_pedal_is_seen_and_heard() {
    let p = dry(Kind::Wacka).pick("wah_motion", "Pedal").with("wah_pedal", 0.0).with("play_style", 1.0);
    let of = |wheel: f32| {
        let all = [&notes(keys(Kind::Wacka), 1.0, 2.0, 0.8)[..], &[RenderNote::new(0.0, 8.0, WHEEL, wheel)]].concat();
        let m = mono(&render(&p, SR, &all, 120.0, 1.2));
        band_db(&m, SR, 24_000, 8192, 1500.0, 5000.0) - band_db(&m, SR, 24_000, 8192, 200.0, 900.0)
    };
    assert!(of(1.0) > of(0.0) + 12.0, "the wheel opens it: {:.1} to {:.1}", of(0.0), of(1.0));
    let mut e = engine(&p, SR);
    e.mod_wheel(1.0);
    e.note_on(57, 0.8);
    run(&mut e, 0.3);
    assert!(e.telemetry().wah > 0.95);
}

#[test]
fn values_that_are_not_numbers_are_the_defaults() {
    let mut e = engine(&Patch::init(Kind::Roots), SR);
    let mut values = Patch::init(Kind::Roots).values;
    values[index_of("play_vibrato").unwrap()] = f32::NAN;
    // The drive of the amp, wherever it stands.
    values[string_engine::params::box_at(1, 1)] = f32::NAN;
    e.set_values(&values);
    e.note_on(33, 0.8);
    assert!(run(&mut e, 0.3).iter().flatten().all(|x| x.is_finite()));
}

#[test]
fn a_foot_on_a_pedal_that_is_no_number_does_not_hold_everything_up() {
    let mut patch = Patch::init(Kind::Wacka).pick("wah_motion", "Pedal").with("wah_on", 1.0);
    let wah = patch.board().rig.find(|m| m.key == "wah").unwrap();
    patch.values[string_engine::params::box_at(wah, 2)] = f32::NAN;
    let mut e = engine(&patch, SR);
    e.note_on(57, 0.8);
    assert!(run(&mut e, 0.1).iter().flatten().all(|x| x.is_finite()));
}
