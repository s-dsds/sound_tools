//! Modulation: time, locking, the wobble lane and its keys, the matrix.

mod common;
use bass_engine::params::{self, index_of, RATE_1_4, RATE_1_8, RATE_BEATS};
use bass_engine::patch::{Curve, Slot, Steps, WobbleShape};
use bass_engine::render::engine;
use bass_engine::{Engine, Patch, Source, RATE_KEY};
use common::*;

/// Frames of a number of beats.
fn beats(b: f64) -> usize {
    (b * 60.0 / BPM * SR).round() as usize
}

/// How fast the loudness of `x` goes up and down: of the rates of the list, the strongest.
fn wobble_rate(x: &[f32]) -> usize {
    let n = 240;
    let e = envelope(x, n);
    let mean = e.iter().sum::<f32>() / e.len() as f32;
    let e: Vec<f32> = e.iter().map(|v| v - mean).collect();
    let strength = |i: &usize| tone(&e, BPM / 60.0 / RATE_BEATS[*i], SR / n as f64);
    (3..21).max_by(|a, b| strength(a).total_cmp(&strength(b))).unwrap()
}

/// The wobble opens and shuts a steady tone.
fn wobbling(rate: &str) -> Patch {
    bare().with("sub_level", 0.0).with("sub_octave", 1.0).lane(&[("1/1", rate, WobbleShape::Sine, 0.0, 1.0)]).route(Source::Wobble, "sub_level", 1.0)
}

#[test]
fn a_step_of_an_eighth_wobbles_in_eighths() {
    for (label, rate) in [("1/4", RATE_1_4), ("1/8", RATE_1_8), ("1/8T", 14), ("1/16", 15)] {
        let [l, _] = play(&wobbling(label), &[(0, Do::On(60, 1.0))], 60.0 / BPM * 8.0);
        assert_eq!(wobble_rate(&l), rate, "{label}");
        // Shut on the beat, open between.
        let cycle = beats(RATE_BEATS[rate]);
        let around = |at: usize| rms(&l[at - 200..at + 200]);
        assert!(around(4 * cycle) < 0.1 * around(4 * cycle + cycle / 2), "{label}");
    }
}

#[test]
fn each_step_has_its_own_speed_shape_and_range() {
    let patch = bare().lane(&[
        ("1/4", "1/4", WobbleShape::Down, 0.0, 1.0),
        ("1/2", "1/8T", WobbleShape::Sine, 0.2, 0.6),
        ("1/4", "1/16", WobbleShape::Closed, 0.1, 0.9),
        ("1/4", "1/16", WobbleShape::Open, 0.1, 0.9),
    ]).with("wobble_smooth", 0.0);
    let mut e = engine(&patch, SR);
    e.transport(BPM, Some(0.0));
    e.note_on(36, 1.0);
    let mut seen = Vec::new();
    for _ in 0..beats(5.0) / 32 {
        let t = run(&mut e, 32.0 / SR);
        seen.push((t.wobble_step, source(&t, Source::Wobble)));
    }
    let of = |step: u8| seen.iter().filter(|s| s.0 == step).map(|s| s.1).collect::<Vec<_>>();
    let span = |v: &[f32]| v.iter().fold((1.0f32, 0.0f32), |(lo, hi), x| (lo.min(*x), hi.max(*x)));
    assert!(of(0)[0] > 0.98 && *of(0).last().unwrap() < 0.02, "falls through the whole step");
    let (lo, hi) = span(&of(1));
    assert!((lo - 0.2).abs() < 0.01 && (hi - 0.6).abs() < 0.01, "{lo} {hi}");
    let peaks = of(1).windows(3).filter(|w| w[1] > 0.59 && w[1] >= w[0] && w[1] > w[2]).count();
    assert_eq!(peaks, 6, "a half holds six triplet eighths");
    assert!(of(2).iter().all(|v| (v - 0.1).abs() < 1e-3));
    assert!(of(3).iter().all(|v| (v - 0.9).abs() < 1e-3));
}

#[test]
fn rate_keys_play_the_speed_and_make_no_note() {
    let expected = [3, 6, 7, 9, 11, 10, 12, 14, 15, 17, 18, 20];
    for (i, rate) in expected.into_iter().enumerate() {
        // The two slowest and the fastest are too far from the lane's own bars to measure here.
        if !(3..=18).contains(&rate) {
            continue;
        }
        let key = RATE_KEY + i as u8;
        let mut e = engine(&wobbling("1/2"), SR);
        let [l, _] = play_in(&mut e, &[(0, Do::On(60, 1.0)), (1000, Do::On(key, 1.0))], beats(16.0), &[256], Some(0.0));
        assert_eq!(e.telemetry().wobble_key, Some(i as u8));
        assert_eq!(e.telemetry().voices, 1, "no note of its own");
        assert_eq!(wobble_rate(&l[beats(8.0)..]), rate, "key {key}");
        e.note_off(key);
        assert_eq!(e.telemetry().wobble_key, None);
        let [l, _] = play_in(&mut e, &[], beats(16.0), &[256], Some(16.0));
        assert_eq!(wobble_rate(&l[beats(8.0)..]), 6, "back to the lane");
    }
    // Switched off, they are keys like any other.
    let mut e = engine(&bare().with("wobble_keys", 0.0), SR);
    e.note_on(RATE_KEY, 1.0);
    assert_eq!(run(&mut e, 0.1).voices, 1);
}

#[test]
fn a_rate_key_is_heard_over_a_step_without_a_wobble() {
    let patch = bare().lane(&[("1/1", "1/4", WobbleShape::Open, 0.0, 1.0)]).with("sub_level", 0.0).route(Source::Wobble, "sub_level", 1.0);
    let [l, _] = play(&patch, &[(0, Do::On(60, 1.0)), (0, Do::On(RATE_KEY + 6, 1.0))], 60.0 / BPM * 8.0);
    assert_eq!(wobble_rate(&l), RATE_1_8);
}

/// Everything that can be locked to the song, at odd lengths.
fn song() -> Patch {
    bare()
        .with("lfo1_mode", 1.0).with("lfo1_rate", 2.0)
        .with("lfo2_mode", 1.0).with("lfo2_rate", 14.0).with("lfo2_phase", 0.3)
        .with("lfo3_mode", 1.0).with("lfo3_rate", 8.0).with("lfo3_smooth", 0.5)
        .with("lfo4_mode", 1.0).with("lfo4_sync", 0.0).with("lfo4_hz", 1.7)
        .with("wobble_mode", 1.0).with("seq_mode", 1.0).with("seq_smooth", 0.4)
        .lane(&[("1/4", "1/8T", WobbleShape::Mouth, 0.0, 1.0), ("1/2.", "1/16.", WobbleShape::Triangle, 0.3, 0.9), ("1/8", "1/4", WobbleShape::Up, 0.0, 1.0)])
}

const LOCKED: [Source; 6] = [Source::Lfo1, Source::Lfo2, Source::Lfo3, Source::Lfo4, Source::Wobble, Source::Steps];

/// The locked sources where the song reaches `end`, started at `start`.
fn locked(start: f64, end: f64) -> [f32; 6] {
    let mut e = engine(&song(), SR);
    // Starts late by a hair of a step so that the step ends exactly on `end`.
    let frames = (end - start) * 60.0 / BPM * SR;
    let steps = (frames / 32.0).ceil();
    let start = end - steps * 32.0 * BPM / 60.0 / SR;
    e.transport(BPM, Some(start));
    e.note_on(36, 1.0);
    let t = run(&mut e, steps * 32.0 / SR);
    LOCKED.map(|s| source(&t, s))
}

#[test]
fn song_mode_is_in_the_same_place_wherever_playback_starts() {
    for end in [17.13, 40.77, 1003.31] {
        let one = locked(end - 0.6, end);
        for start in [0.0, end - 9.4, end - 2.013, end - 0.51] {
            for (s, (a, b)) in LOCKED.iter().zip(one.iter().zip(locked(start, end))) {
                assert!((a - b).abs() < 2e-3, "{s:?} at beat {end} from {start}: {a} or {b}");
            }
        }
    }
    // What it should be, for one that is easy to work out: two bars, a quarter through.
    let [lfo1, ..] = locked(0.0, 18.0);
    assert!((lfo1 - 0.5).abs() < 0.01, "{lfo1}");
}

#[test]
fn a_loop_takes_the_song_lfos_along() {
    let mut e = engine(&song(), SR);
    e.transport(BPM, Some(0.0));
    e.note_on(36, 1.0);
    run(&mut e, 0.5);
    e.transport(BPM, Some(16.0));
    let frames = 32 * 500;
    let t = run(&mut e, frames as f64 / SR);
    let end = 16.0 + frames as f64 * BPM / 60.0 / SR;
    for (s, want) in LOCKED.iter().zip(locked(16.0, end)) {
        assert!((source(&t, *s) - want).abs() < 0.02, "{s:?}: {} instead of {want}", source(&t, *s));
    }
}

#[test]
fn a_stopped_host_gets_a_clock_that_starts_with_the_phrase() {
    let mut e = engine(&song(), SR);
    e.transport(BPM, None);
    run(&mut e, 1.234);
    e.note_on(36, 1.0);
    let steps = 700.0;
    let t = run(&mut e, steps * 32.0 / SR);
    // The first step begins up to one step after the key.
    for (s, want) in LOCKED.iter().zip(locked(0.0, steps * 32.0 / SR * BPM / 60.0)) {
        assert!((source(&t, *s) - want).abs() < 0.03, "{s:?}: {} instead of {want}", source(&t, *s));
    }
}

#[test]
fn retrig_starts_with_the_note_and_one_shot_stays_at_its_end() {
    let patch = bare().lfo(0, Curve::saw_up()).lfo(1, Curve::saw_up()).with("lfo2_mode", 2.0);
    let mut e = engine(&patch, SR);
    e.transport(BPM, Some(7.7));
    run(&mut e, 0.1);
    e.note_on(36, 1.0);
    let t = run(&mut e, 60.0 / BPM * 0.5);
    assert!((source(&t, Source::Lfo1) - 0.5).abs() < 0.01 && (source(&t, Source::Lfo2) - 0.5).abs() < 0.01);
    let t = run(&mut e, 60.0 / BPM * 1.0);
    assert!((source(&t, Source::Lfo1) - 0.5).abs() < 0.01, "round again");
    assert_eq!(source(&t, Source::Lfo2), 1.0, "stays");
}

fn trace(e: &mut Engine, s: Source, steps: usize) -> Vec<f32> {
    (0..steps).map(|_| source(&run(e, 32.0 / SR), s)).collect()
}

#[test]
fn a_new_rate_never_jumps_and_locks_again() {
    let mode = |v: f32| bare().with("lfo1_mode", v).with("lfo1_rate", RATE_1_4 as f32);
    let rate = index_of("lfo1_rate").unwrap();
    for song in [0.0, 1.0] {
        let mut e = engine(&mode(song), SR);
        e.transport(BPM, Some(0.0));
        e.note_on(36, 1.0);
        let mut all = trace(&mut e, Source::Lfo1, 233);
        e.values[rate] = RATE_1_8 as f32 + 2.0;
        all.extend(trace(&mut e, Source::Lfo1, 1500));
        // A sine of 1/8T moves by at most this much in a step, the push included.
        let most = 1.6 * std::f32::consts::PI * 32.0 / beats(RATE_BEATS[14]) as f32;
        let jump = all.windows(2).fold(0.0f32, |m, w| m.max((w[1] - w[0]).abs()));
        assert!(jump <= most, "mode {song}: {jump} of {most}");
        if song == 1.0 {
            let beat = 1733.0 * 32.0 * BPM / 60.0 / SR;
            let want = 0.5 - 0.5 * (beat / RATE_BEATS[14] * std::f64::consts::TAU).cos() as f32;
            assert!((all.last().unwrap() - want).abs() < 0.01, "locked again");
        }
    }
}

#[test]
fn an_lfo_can_move_the_rate_of_another() {
    let count = |amount: f32| {
        let mut patch = bare();
        if amount != 0.0 {
            patch = patch.route(Source::Macro1, "lfo2_rate", 0.0001).route(Source::Lfo2, "lfo1_rate", amount);
        }
        patch = patch.with("lfo2_rate", 0.0).with("lfo2_phase", 0.5);
        let mut e = engine(&patch, SR);
        e.note_on(36, 1.0);
        trace(&mut e, Source::Lfo1, 3000).windows(3).filter(|w| w[1] > w[0] && w[1] >= w[2]).count()
    };
    let (still, faster) = (count(0.0), count(0.25));
    assert!(faster > still + 3, "{still} cycles, {faster} when pushed");
}

#[test]
fn a_connection_moves_its_target_by_its_amount() {
    let cutoff = index_of("filter1_cutoff").unwrap();
    let base = bare().with("filter1_cutoff", 200.0).with("macro1", 1.0).with("macro2", 0.5).with("macro3", 0.5);
    let slot = |source, amount| Slot { source, target: "filter1_cutoff".into(), amount, centered: false, bend: 0.0, via: None, off: false };
    let position = |slots: Vec<Slot>| {
        let mut patch = base.clone();
        patch.slots = slots;
        let mut e = engine(&patch, SR);
        e.mod_wheel(0.25);
        e.pitch_bend(-0.5);
        let idle = e.telemetry().modulated[cutoff];
        e.note_on(36, 1.0);
        let playing = run(&mut e, 0.1).modulated[cutoff];
        assert!((idle - playing).abs() < 1e-3, "the rings show the same before a note: {idle} {playing}");
        playing
    };
    let p = params::table()[cutoff].spec.to_normalized(200.0);
    let near = |a: f32, b: f32, what: &str| assert!((a - b).abs() < 2e-3, "{what}: {a} instead of {b}");
    near(position(vec![]), p, "nothing");
    near(position(vec![slot(Source::Macro1, 0.3)]), p + 0.3, "full");
    near(position(vec![slot(Source::Macro2, -0.4)]), p - 0.2, "half, down");
    near(position(vec![slot(Source::Macro2, 0.4), slot(Source::Macro1, 0.1)]), p + 0.3, "two add up");
    near(position(vec![slot(Source::Macro1, 1.0)]), 1.0, "held to the range");
    near(position(vec![slot(Source::PitchBend, 0.4)]), p - 0.2, "bipolar");
    near(position(vec![Slot { via: Some(Source::Macro2), ..slot(Source::Macro1, 0.4) }]), p + 0.2, "via");
    near(position(vec![Slot { via: Some(Source::PitchBend), ..slot(Source::Macro1, 0.4) }]), p + 0.2, "via takes the size only");
    near(position(vec![Slot { centered: true, ..slot(Source::Macro1, 0.4) }]), p + 0.2, "centred, at the top");
    near(position(vec![Slot { centered: true, ..slot(Source::Macro3, 0.4) }]), p, "centred, in the middle");
    near(position(vec![Slot { centered: true, ..slot(Source::PitchBend, 0.4) }]), p - 0.2, "centring a bipolar source changes nothing");
    near(position(vec![Slot { off: true, ..slot(Source::Macro1, 0.4) }]), p, "off");
    assert!(position(vec![Slot { bend: 0.5, ..slot(Source::Macro2, 0.4) }]) > p + 0.25, "bent up");
    assert!(position(vec![Slot { bend: -0.5, ..slot(Source::Macro2, 0.4) }]) < p + 0.15, "bent down");
}

#[test]
fn voices_have_their_own_modulation() {
    // The key opens the level: the low note stays silent beside the high one.
    let patch = bare().with("voice_mode", 2.0).with("sub_level", 0.0).slot(Slot {
        source: Source::Key, target: "sub_level".into(), amount: 1.0, centered: false, bend: 0.0, via: None, off: false,
    });
    let [l, _] = play(&patch, &[(0, Do::On(36, 1.0)), (0, Do::On(72, 1.0))], 1.0);
    assert!(tone(&l, 65.406, SR) < 1e-3);
    assert!(tone(&l, 523.25, SR) > 0.02);
}

#[test]
fn alternate_and_random_change_from_note_to_note() {
    let mut e = engine(&bare(), SR);
    let mut seen = Vec::new();
    for _ in 0..6 {
        e.note_on(36, 1.0);
        let t = run(&mut e, 0.05);
        seen.push((source(&t, Source::Alternate), source(&t, Source::Random)));
        e.note_off(36);
        run(&mut e, 0.05);
    }
    assert_eq!(seen.iter().map(|s| s.0).collect::<Vec<_>>(), [0.0, 1.0, 0.0, 1.0, 0.0, 1.0]);
    assert!(seen.windows(2).all(|w| w[0].1 != w[1].1) && seen.iter().all(|s| s.1.abs() <= 1.0));
}

#[test]
fn the_pump_ducks_on_the_beat() {
    let [l, _] = play(&bare().with("master_pump", 1.0), &[(0, Do::On(60, 1.0))], 3.0);
    for beat in 1..5 {
        let at = beats(f64::from(beat));
        assert!(peak(&l[at - 20..at + 20]) < 0.02 * peak(&l), "shut on beat {beat}");
        assert!(peak(&l[at + 9600..at + 11_000]) > 0.8 * peak(&l), "open after it");
    }
    assert!(db(click(&l[200..]) / peak(&l)) < -30.0);
}

#[test]
fn the_picture_of_a_steady_note_stands_still() {
    let mut e = engine(&bare(), SR);
    e.note_on(29, 1.0);
    let one = run(&mut e, 0.5).scope;
    let two = run(&mut e, 0.31).scope;
    assert!(peak(&one) > 0.05);
    let off = one.iter().zip(&two).fold(0.0f32, |m, (a, b)| m.max((a - b).abs()));
    assert!(off < 0.05 * peak(&one), "{off}");
}

/// The lane's value over `steps` control steps.
fn lane(e: &mut Engine, steps: usize) -> Vec<f32> {
    trace(e, Source::Wobble, steps)
}

#[test]
fn a_tapped_rate_key_never_leaves_the_lane_out_of_step() {
    for (length, rate) in [("1/8", "1/4"), ("1/16", "1/4"), ("1/4", "1/2"), ("1/2", "1/8T")] {
        for shape in [WobbleShape::Sine, WobbleShape::Up] {
            // As four steps, and as one that starts over.
            for steps in [4, 1] {
                let p = bare().lane(&vec![(length, rate, shape, 0.0, 1.0); steps]);
                for tap in [100, 137, 180, 211, 233] {
                    let mut pair = [engine(&p, SR), engine(&p, SR)];
                    for e in &mut pair {
                        e.transport(BPM, Some(0.0));
                        e.note_on(36, 1.0);
                        run(e, 0.3);
                    }
                    pair[1].note_on(RATE_KEY + 8, 1.0);
                    for e in &mut pair {
                        run(e, f64::from(tap) * 32.0 / SR);
                    }
                    pair[1].note_off(RATE_KEY + 8);
                    // Two of the longest steps later at most.
                    for e in &mut pair {
                        run(e, 1.0);
                    }
                    let [a, b] = &mut pair;
                    let off = lane(a, 600).iter().zip(lane(b, 600)).fold(0.0f32, |m, (a, b)| m.max((a - b).abs()));
                    assert!(off < 0.01, "{steps} x {length} at {rate}, {shape:?}, tapped for {tap}: {off}");
                }
            }
        }
    }
}

#[test]
fn a_rate_key_let_go_or_pressed_in_silence_leaves_nothing_behind() {
    let p = bare().lane(&[("1/1", "1/2", WobbleShape::Up, 0.0, 1.0)]);
    let bar = 32.0 * (4.0 * 60.0 / BPM * SR / 32.0).round() / SR;
    for (tapped, held) in [(true, false), (false, true), (true, true)] {
        let mut e = engine(&p, SR);
        e.transport(BPM, None);
        e.note_on(36, 1.0);
        run(&mut e, 0.2);
        if tapped {
            e.note_on(RATE_KEY + 8, 1.0);
        }
        run(&mut e, 0.11);
        e.note_off(36);
        e.note_off(RATE_KEY + 8);
        run(&mut e, bar);
        assert!(e.is_idle());
        if held {
            e.note_on(RATE_KEY + 8, 1.0);
        }
        // The clock starts with the note, so the wobble does, too.
        e.note_on(36, 1.0);
        for i in 1..200 {
            let t = run(&mut e, 32.0 / SR);
            let rate = if held { 4.0 } else { 0.5 };
            let want = (f64::from(i) * 32.0 / SR * BPM / 60.0 * rate).fract();
            assert!((f64::from(t.wobble_phase) - want).abs() < 1e-3, "tapped {tapped}, held {held}, step {i}: {} not {want}", t.wobble_phase);
        }
    }
}

#[test]
fn a_new_rate_of_the_steps_waits_for_the_next_edge_and_is_right_from_there() {
    let rate = index_of("seq_rate").unwrap();
    for (from, to) in [(15usize, 12usize), (12, 15), (15, 17)] {
        for smooth in [0.0, 0.5] {
            for extra in [0.0, 0.031, 0.077, 0.103] {
                let mut p = bare().with("seq_rate", from as f32).with("seq_smooth", smooth);
                p.steps = Steps((0..32).map(|i| (i * 7 % 32) as f32 / 31.0).collect());
                let mut e = engine(&p, SR);
                e.transport(BPM, Some(0.0));
                e.note_on(36, 1.0);
                let start = ((3.0 + extra) * SR / 32.0).round();
                let held = run(&mut e, start * 32.0 / SR);
                e.values[rate] = to as f32;
                let at = |i: f64| (start + i) * 32.0 / SR * BPM / 60.0 / RATE_BEATS[to];
                let mut last = source(&held, Source::Steps);
                for i in 1..2000 {
                    let t = run(&mut e, 32.0 / SR);
                    let want = if at(f64::from(i)) as usize == at(0.0) as usize { held.seq_step } else { (at(f64::from(i)) as usize % 32) as u8 };
                    // On an edge rounding may decide.
                    if at(f64::from(i)).fract() > 1e-6 {
                        assert_eq!(t.seq_step, want, "from {from} to {to}, {i} steps after");
                    }
                    let now = source(&t, Source::Steps);
                    assert!(smooth == 0.0 || (now - last).abs() < 0.05, "glides on: {last} to {now}");
                    last = now;
                }
            }
        }
    }
}

#[test]
fn a_centred_source_starts_and_rests_on_the_knob() {
    let pitch = index_of("voice_tune").unwrap();
    let link = |source| Slot { source, target: "voice_tune".into(), amount: 0.1, centered: true, bend: 0.0, via: None, off: false };
    let middle = params::table()[pitch].spec.to_normalized(0.0);
    // A delayed vibrato: nothing at first, then as far down as up.
    let p = bare().with("lfo1_rise", 1000.0).with("lfo1_rate", 15.0).slot(link(Source::Lfo1));
    let mut e = engine(&p, SR);
    e.note_on(36, 1.0);
    let moved: Vec<f32> = (0..3000).map(|_| run(&mut e, 32.0 / SR).modulated[pitch] - middle).collect();
    assert!(moved[..15].iter().all(|m| m.abs() < 0.001), "{:?}", &moved[..15]);
    let span = |v: &[f32]| v.iter().fold((0.0f32, 0.0f32), |(lo, hi), x| (lo.min(*x), hi.max(*x)));
    let (lo, hi) = span(&moved[600..900]);
    assert!((lo + hi).abs() < 0.01 && hi > 0.015 && hi < 0.035, "half way: {lo} {hi}");
    let (lo, hi) = span(&moved[2000..]);
    assert!((lo + 0.05).abs() < 0.001 && (hi - 0.05).abs() < 0.001, "all the way: {lo} {hi}");
    // Wobble Depth the same way.
    for (depth, bend) in [(0.0, 0.0), (0.5, 0.0), (0.5, 0.7)] {
        let p = bare().with("wobble_depth", depth).with("wobble_smooth", 0.0);
        let p = p.lane(&[("1/4", "1/4", WobbleShape::Square, 0.0, 1.0)]).slot(Slot { bend, ..link(Source::Wobble) });
        let mut e = engine(&p, SR);
        e.note_on(36, 1.0);
        let moved: Vec<f32> = (0..3000).map(|_| run(&mut e, 32.0 / SR).modulated[pitch] - middle).collect();
        let (lo, hi) = span(&moved);
        assert!((lo + 0.05 * depth).abs() < 0.001 && (hi - 0.05 * depth).abs() < 0.001, "depth {depth}, bend {bend}: {lo} {hi}");
    }
}

#[test]
fn rate_shift_moves_every_wobble_through_the_list_of_speeds() {
    let lane = [("1/2", "1/4", WobbleShape::Up, 0.0, 1.0), ("1/2", "1/8", WobbleShape::Up, 0.0, 1.0)];
    let faster = bass_engine::params::RATE_LABELS.iter().position(|l| *l == "1/8").unwrap() - bass_engine::params::RATE_1_4;
    let at = |shift: f32, key: bool| {
        let mut e = engine(&bare().lane(&lane).with("wobble_shift", shift), SR);
        e.transport(BPM, Some(0.0));
        if key {
            e.note_on(RATE_KEY + 8, 1.0);
        }
        e.note_on(36, 1.0);
        self::lane(&mut e, 2400)
    };
    let twice = [("1/2", "1/8", WobbleShape::Up, 0.0, 1.0), ("1/2", "1/16", WobbleShape::Up, 0.0, 1.0)];
    let mut e = engine(&bare().lane(&twice), SR);
    e.transport(BPM, Some(0.0));
    e.note_on(36, 1.0);
    assert_eq!(at(faster as f32, false), self::lane(&mut e, 2400), "a quarter becomes an eighth");
    assert_eq!(at(faster as f32 + 0.4, false), at(faster as f32, false), "whole entries only");
    assert_eq!(at(5.0, true), at(0.0, true), "a rate key plays its own speed");
}

#[test]
fn a_rate_shift_that_moves_keeps_the_phase_and_locks_again() {
    let shift = index_of("wobble_shift").unwrap();
    let p = bare().lane(&[("4 bars", "1/4", WobbleShape::Up, 0.0, 1.0)]);
    let mut e = engine(&p, SR);
    e.transport(BPM, Some(0.0));
    e.note_on(36, 1.0);
    let mut last = f64::from(run(&mut e, 0.3).wobble_phase);
    for i in 0..1500 {
        // Up and down and up: at most 1/64 at half as fast again.
        e.values[shift] = if i > 1000 { 0.0 } else { (i / 150 % 9) as f32 - 4.0 };
        let now = f64::from(run(&mut e, 32.0 / SR).wobble_phase);
        let by = (now - last).rem_euclid(1.0);
        assert!(by < 1.5 * 16.0 * 32.0 / SR * BPM / 60.0, "step {i} jumps by {by}");
        last = now;
    }
    let t = run(&mut e, 1.0);
    let steps = ((0.3 * SR / 32.0).round() + 1500.0 + (SR / 32.0).round()) * 32.0;
    let want = (steps / SR * BPM / 60.0).fract();
    let off = (f64::from(t.wobble_phase) - want + 0.5).rem_euclid(1.0) - 0.5;
    assert!(off.abs() < 1e-3, "{off} out of step");
}
