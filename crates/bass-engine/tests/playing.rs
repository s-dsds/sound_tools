//! Notes: priority, glide, clicks, stealing, sameness.

mod common;
use bass_engine::params::{index_of, VOICE};
use bass_engine::render::engine;
use bass_engine::{factory_patches, Patch, Source};
use common::*;

fn rich() -> Vec<Patch> {
    let mut all = factory_patches().to_vec();
    all.push(
        Patch::named("Everything", "")
            .on(&["osc2", "osc3", "noise", "filter1", "filter2", "dist1", "dist2", "squash", "hyper", "phaser", "fxfilter", "shifter", "eq", "delay", "reverb"])
            .with("voice_mode", 2.0)
            .with("osc1_unison", 5.0)
            .with("osc1_phase_rand", 1.0)
            .with("voice_drift", 1.0)
            .with("master_pump", 0.5)
            .route(Source::Chaos, "osc1_pos", 0.5)
            .route(Source::Steps, "filter1_cutoff", 0.5)
            .route(Source::Lfo2, "lfo1_rate", 0.3)
            .route(Source::Lfo1, "delay_time", 0.1)
            .route(Source::Random, "osc2_pitch", 0.2),
    );
    all
}

fn tune() -> Vec<(usize, Do)> {
    use Do::*;
    vec![
        (0, On(29, 0.9)), (5000, On(36, 0.6)), (9001, Off(36)), (12_345, Bend(0.5)), (15_000, On(88, 1.0)), (17_003, Off(29)),
        (17_003, On(32, 1.0)), (20_000, Set(index_of("filter1_cutoff").unwrap(), 300.0)), (21_111, Off(88)), (22_222, On(41, 0.7)),
        (22_223, Wheel(0.7)), (25_000, Off(41)), (25_000, Off(32)), (30_000, On(24, 1.0)), (30_007, Off(24)),
    ]
}

#[test]
fn the_size_of_the_blocks_changes_nothing_at_all() {
    for patch in rich() {
        let sound = |blocks: &[usize]| play_in(&mut engine(&patch, SR), &tune(), 36_000, blocks, Some(3.3));
        let one = sound(&[512]);
        assert!(peak(&one[0]) > 0.01, "{} is heard", patch.name);
        for blocks in [&[1][..], &[7, 64, 13], &[32], &[2048], &[33]] {
            assert!(sound(blocks) == one, "{} in blocks of {blocks:?}", patch.name);
        }
    }
}

#[test]
fn the_same_notes_sound_the_same_every_time_from_a_reset() {
    for patch in rich() {
        let mut e = engine(&patch, SR);
        let one = play_in(&mut e, &tune(), 36_000, &[256], None);
        e.reset();
        e.values = patch.values;
        assert!(play_in(&mut e, &tune(), 36_000, &[256], None) == one, "{}", patch.name);
    }
}

#[test]
fn every_hit_is_the_same_without_phase_random() {
    // Both notes start on a control step, half a second apart, over nothing that moves by itself.
    let patch = Patch::init().on(&["osc2", "filter1", "dist1"]).with("osc1_unison", 3.0);
    let gap = 32 * 750;
    let [l, _] = play(&patch, &[(0, Do::On(29, 1.0)), (9600, Do::Off(29)), (gap, Do::On(29, 1.0)), (gap + 9600, Do::Off(29))], 1.0);
    assert!(l[..12_000] == l[gap..gap + 12_000]);
    let random = patch.with("osc1_phase_rand", 1.0);
    let [l, _] = play(&random, &[(0, Do::On(29, 1.0)), (9600, Do::Off(29)), (gap, Do::On(29, 1.0)), (gap + 9600, Do::Off(29))], 1.0);
    assert!(l[..12_000] != l[gap..gap + 12_000]);
}

#[test]
fn a_note_starts_within_a_millisecond() {
    for at in [1000, 1001, 1017, 1023, 1024] {
        let mut e = engine(&bare(), SR);
        let [l, _] = play_in(&mut e, &[(at, Do::On(48, 1.0))], 4000, &[100], None);
        let first = l.iter().position(|x| x.abs() > 1e-4).unwrap();
        assert!(first > at && first <= at + 48, "asked at {at}, heard at {first}");
        // And it is up at once: a quarter cycle of 131 Hz after that.
        assert!(peak(&l[at..at + 48 + 92]) > 0.8 * peak(&l), "asked at {at}");
    }
}

#[test]
fn the_last_key_wins_and_letting_go_returns_to_the_one_still_held() {
    use Do::*;
    for mode in [0.0, 1.0] {
        let patch = bare().with("voice_mode", mode);
        let s = SR as usize / 4;
        let events = [(0, On(36, 1.0)), (s, On(43, 1.0)), (2 * s, On(48, 1.0)), (3 * s, Off(43)), (4 * s, Off(48)), (5 * s, Off(36))];
        let [l, _] = play(&patch, &events, 1.6);
        for (quarter, key) in [(0, 36.0), (1, 43.0), (2, 48.0), (3, 48.0), (4, 36.0)] {
            let heard = key_at(&l, 0.25 * f64::from(quarter) + 0.12);
            assert!((heard - key).abs() < 0.05, "mode {mode}, quarter {quarter}: {heard} instead of {key}");
        }
        assert!(peak(&l[6 * s..]) < 1e-3, "over after the last key");
    }
}

#[test]
fn mono_restarts_the_envelope_and_legato_does_not() {
    use Do::*;
    let events = [(0, On(36, 1.0)), (24_000, On(38, 1.0))];
    let env = |mode: f32| {
        let mut e = engine(&bare().with("voice_mode", mode).with("env2_decay", 200.0).with("env2_sustain", 0.0), SR);
        play_in(&mut e, &events, 24_000 + 2400, &[256], None);
        source(&e.telemetry(), Source::Env2)
    };
    assert!(env(0.0) > 0.2);
    assert!(env(1.0) < 1e-3);
}

#[test]
fn a_glide_takes_its_time_whatever_the_distance() {
    use Do::*;
    for (from, to) in [(36u8, 38u8), (36, 60), (55, 31)] {
        let patch = bare().with("voice_mode", 1.0).with("voice_glide", 300.0);
        let [l, _] = play(&patch, &[(0, On(from, 1.0)), (24_000, On(to, 1.0))], 1.2);
        let at = |share: f64| f64::from(from) + (f64::from(to) - f64::from(from)) * share;
        // Halfway through; a cycle is averaged over its own length, hence the slack.
        let half = key_at(&l, 0.5 + 0.15 + 0.004);
        let slack = 0.05 + 0.05 * (f64::from(to) - f64::from(from)).abs();
        assert!((half - at(0.5)).abs() < slack, "{from} to {to}: {half} halfway");
        assert!((key_at(&l, 0.5 + 0.34) - at(1.0)).abs() < 0.03, "{from} to {to}: arrived");
        assert!((key_at(&l, 0.48) - at(0.0)).abs() < 0.03, "{from} to {to}: not before the second key");
    }
}

#[test]
fn glide_on_overlap_leaves_separate_notes_alone() {
    use Do::*;
    let events = [(0, On(36, 1.0)), (20_000, Off(36)), (24_000, On(60, 1.0))];
    let key = |always: f32| {
        let [l, _] = play(&bare().with("voice_glide", 400.0).with("voice_glide_mode", always), &events, 1.0);
        key_at(&l, 0.6)
    };
    assert!((key(0.0) - 60.0).abs() < 0.05);
    assert!(key(1.0) < 50.0);
}

#[test]
fn retriggers_steals_releases_and_cuts_never_click() {
    use Do::*;
    // Odd times, so that waves are cut anywhere.
    let mono = [(0, On(36, 1.0)), (9_123, On(36, 1.0)), (15_377, On(41, 1.0)), (20_011, Off(41)), (25_555, Off(36))];
    let mut chord: Vec<(usize, Do)> = (0..24).map(|i| (i * 1_237, On(30 + (i * 5 % 24) as u8, 1.0))).collect();
    chord.push((33_000, Choke(30)));
    chord.push((36_000, AllOff));
    for (name, patch, events) in [
        ("mono", bare(), &mono[..]),
        ("legato", bare().with("voice_mode", 1.0), &mono),
        ("poly", bare().with("voice_mode", 2.0).with("sub_level", 0.4), &chord),
    ] {
        let [l, _] = play(&patch, events, 1.0);
        let loud = peak(&l);
        // Any single hard cut would be around -20 dB on this scale.
        let click = db(click(&l[200..]) / loud);
        assert!(click < -45.0, "{name}: {click} dB");
    }
    // The measure does find a hard cut.
    let mut cut = play(&bare(), &mono, 0.4)[0].clone();
    let at = (10_000..).find(|&i| cut[i].abs() > 0.9 * peak(&cut)).unwrap();
    cut[at..].fill(0.0);
    assert!(db(click(&cut) / peak(&cut)) > -25.0);
}

#[test]
fn a_jump_of_a_source_lands_within_a_millisecond_and_does_not_click() {
    // A square LFO opening and shutting the sub.
    let patch = bare()
        .with("sub_level", 0.0)
        .lfo(0, bass_engine::patch::Curve::square())
        .with("lfo1_rate", bass_engine::params::RATE_1_8 as f32)
        .route(Source::Lfo1, "sub_level", 0.8);
    let [l, _] = play(&patch, &[(0, Do::On(60, 1.0))], 1.0);
    let half = (60.0 / BPM / 4.0 * SR) as usize;
    assert!(peak(&l[half - 200..half - 40]) > 0.5 * peak(&l));
    assert!(peak(&l[half + 48..2 * half - 40]) < 1e-3, "shut within a millisecond");
    assert!(db(click(&l[200..]) / peak(&l)) < -26.0, "{}", db(click(&l[200..]) / peak(&l)));
}

#[test]
fn poly_plays_eight_notes_and_gives_up_the_oldest() {
    let mut e = engine(&bare().with("voice_mode", 2.0), SR);
    for k in 0..8 {
        e.note_on(36 + k, 1.0);
        run(&mut e, 0.01);
    }
    assert_eq!(run(&mut e, 0.1).voices, 8);
    e.note_on(60, 1.0);
    assert_eq!(run(&mut e, 0.1).voices, 8);
    let mut e2 = engine(&bare().with("voice_mode", 2.0), SR);
    play_in(&mut e2, &(0..9).map(|k| (k * 480, Do::On(36 + k as u8 * 2, 1.0))).collect::<Vec<_>>(), 9600, &[256], None);
    let [l, _] = play_in(&mut e2, &[], 48_000, &[256], None);
    let strength = |key: f64| tone(&l, 440.0 * 2f64.powf((key - 69.0) / 12.0), SR);
    assert!(strength(36.0) < 0.05 * strength(38.0), "the first is gone, the second is not");
    assert!(strength(52.0) > 0.5 * strength(38.0), "the ninth plays");
}

#[test]
fn no_key_ever_hangs() {
    use Do::*;
    // The mode changes under held keys, keys repeat, offs come twice and for keys never pressed.
    let mode = VOICE.at(0, 0);
    let events = [
        (0, On(36, 1.0)), (100, On(40, 1.0)), (2000, Set(mode, 2.0)), (2100, On(43, 1.0)), (2100, On(43, 1.0)), (3000, Set(mode, 1.0)),
        (3100, On(47, 1.0)), (3500, Off(99)), (4000, Off(40)), (4000, Off(43)), (4100, Set(mode, 0.0)), (4200, Off(47)), (4300, Off(36)), (4300, Off(36)),
    ];
    let mut e = engine(&bare(), SR);
    play_in(&mut e, &events, 5000, &[256], None);
    assert_eq!(run(&mut e, 0.3).voices, 0);
    assert!(e.is_idle());
}

#[test]
fn a_note_shorter_than_a_step_is_still_heard() {
    let [l, _] = play(&bare(), &[(1000, Do::On(60, 1.0)), (1001, Do::Off(60))], 0.3);
    assert!(peak(&l) > 0.05, "{}", peak(&l));
    assert!(peak(&l[12_000..]) < 1e-4);
}

#[test]
fn choke_is_short_where_release_is_long() {
    use Do::*;
    let patch = bare().with("env1_release", 2000.0);
    let after = |what: Do| peak(&play(&patch, &[(0, On(36, 1.0)), (9600, what)], 0.5)[0][9600 + 480..]);
    assert!(after(Off(36)) > 0.1);
    assert!(after(Choke(36)) < 1e-4);
    assert!(after(AllOff) < 1e-4);
}

#[test]
fn all_off_silences_the_tails_and_the_next_note_plays() {
    use Do::*;
    let patch = Patch::init().on(&["reverb", "delay"]).with("reverb_mix", 1.0).with("reverb_decay", 10.0).with("delay_mix", 1.0);
    let [l, _] = play(&patch, &[(0, On(48, 1.0)), (24_000, AllOff), (36_000, On(48, 1.0))], 1.0);
    assert!(peak(&l[24_400..36_000]) < 1e-4);
    assert!(peak(&l[36_000..]) > 0.05);
}

#[test]
fn bend_wheel_and_tune_move_the_pitch() {
    let patch = bare().with("voice_bend", 12.0).with("voice_tune", -3.0);
    let [l, _] = play(&patch, &[(0, Do::On(48, 1.0)), (12_000, Do::Bend(0.5)), (24_000, Do::Bend(-1.0))], 0.8);
    assert!((key_at(&l, 0.2) - 45.0).abs() < 0.03);
    assert!((key_at(&l, 0.4) - 51.0).abs() < 0.03);
    assert!((key_at(&l, 0.7) - 33.0).abs() < 0.03);
}

#[test]
fn velocity_counts_as_much_as_the_knob_says() {
    let loud = |knob: f32, velocity: f32| peak(&play(&bare().with("voice_velocity", knob), &[(0, Do::On(48, velocity))], 0.2)[0]);
    assert!((loud(0.0, 0.3) - loud(0.0, 1.0)).abs() < 1e-3);
    assert!(loud(1.0, 0.5) < 0.3 * loud(1.0, 1.0));
    assert!(loud(0.3, 0.5) < 0.9 * loud(0.3, 1.0));
}

#[test]
fn it_sounds_the_same_at_every_sample_rate() {
    for patch in factory_patches() {
        let sound = |sr: f64| {
            let mut e = engine(patch, sr);
            let at = |s: f64| (s * sr) as usize;
            let [l, r] = play_in(&mut e, &[(0, Do::On(29, 0.9)), (at(1.2), Do::Off(29))], at(1.5), &[256], Some(0.0));
            // Loudness ten times a second.
            l.chunks(at(0.1)).zip(r.chunks(at(0.1))).map(|(l, r)| (rms(l) * rms(l) + rms(r) * rms(r)).sqrt()).collect::<Vec<_>>()
        };
        let one = sound(48_000.0);
        // How the last of a note dies away does not count.
        let floor = 0.03 * one.iter().fold(0.0f32, |m, x| m.max(*x)) + 1e-3;
        for sr in [44_100.0, 96_000.0] {
            for (i, (a, b)) in one.iter().zip(sound(sr)).enumerate() {
                let off = db(a.max(floor) / b.max(floor));
                assert!(off.abs() < 1.5, "{} at {sr}: {off:.2} dB at {}00 ms", patch.name, i);
            }
        }
    }
}
