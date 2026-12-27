//! Notes, chords, glides, envelopes and expressions through the whole engine.

mod common;
use common::*;
use raver_engine::render::engine;
use raver_engine::{Engine, Expression, Note, Patch, Who};

fn assert_near(got: f64, want: f64, by: f64, what: &str) {
    assert!((got - want).abs() <= by, "{what}: {got:.3}, not {want:.3}");
}

#[test]
fn keys_play_their_pitch_and_everything_that_tunes_adds_up() {
    for key in [24, 45, 69, 96] {
        assert_near(key_of(&hold(&bare(), &[key], 1.0)[2000..]), f64::from(key), 0.01, "key");
    }
    let mut e = engine(&bare().with("osc1_octave", 1.0).with("osc1_semi", -5.0).with("osc1_fine", 25.0).with("tune", 2.0), SR);
    e.note_on(note(60), 1.0);
    e.pitch_bend(-0.5);
    e.express(Who::key(60), Expression::Tuning(0.5));
    let [x, _] = run(&mut e, 48_000);
    assert_near(key_of(&x[4000..]), 60.0 + 12.0 - 5.0 + 0.25 + 2.0 - 1.0 + 0.5, 0.01, "all together");
}

#[test]
fn a_note_starts_at_its_frame() {
    let first = |x: &[f32]| x.iter().position(|v| v.abs() > 1e-6).unwrap();
    let at = |frame: usize| {
        let mut e = engine(&bare(), SR);
        run(&mut e, frame);
        e.note_on(note(60), 1.0);
        first(&run(&mut e, 4800)[0])
    };
    let start = at(0);
    // The oscillators and the way down from twice the rate are a few frames late.
    assert!(start < 24, "{start}");
    for frame in [1, 7, 16, 1003] {
        assert_eq!(at(frame), start, "asked for at frame {frame}");
    }
}

#[test]
fn one_key_plays_the_chord() {
    let chord = |name: &str, notes: &[i32], silent: &[i32]| {
        let x = hold(&bare().pick("chord", name), &[57], 1.0);
        let body = &x[8000..];
        for n in notes {
            assert!(partial(body, hz(57.0 + f64::from(*n))) > 0.1, "{name} has {n}");
        }
        for n in silent {
            assert!(partial(body, hz(57.0 + f64::from(*n))) < 0.002, "{name} has no {n}");
        }
    };
    chord("Off", &[0], &[3, 4, 7, 12]);
    chord("Minor", &[0, 3, 7, 12], &[4, 5, 10]);
    chord("Major", &[0, 4, 7, 12], &[3, 11]);
    chord("Fifths", &[0, 7, 14, 21], &[3, 12]);
    let yours = bare().pick("chord", "Yours").with("chord_a", -12.0).with("chord_c", 6.0);
    let x = hold(&yours, &[57], 1.0);
    for n in [0.0, -12.0, 6.0] {
        assert!(partial(&x[8000..], hz(57.0 + n)) > 0.1);
    }
}

#[test]
fn what_is_set_at_the_frame_of_a_note_counts_for_that_note() {
    use raver_engine::params::{index_of, CHORD_KIND, GLIDE};
    let mut e = engine(&bare(), SR);
    e.note_on(note(48), 1.0);
    // Something still sounds, as in a song, where a row changes a sound and plays it at once.
    run(&mut e, 4800);
    e.set_value(CHORD_KIND, 3.0);
    e.note_on(note(60), 1.0);
    assert_eq!(e.telemetry().voices, 5, "the old note and a chord of four");
    e.set_value(CHORD_KIND, 0.0);
    e.set_value(index_of("mode").unwrap(), 1.0);
    e.set_value(GLIDE, 200.0);
    e.note_on(note(72), 1.0);
    assert_eq!(e.telemetry().voices, 1, "one voice from now on");
    let x = run(&mut e, 9600);
    assert_near(key_of(&x[0][ms(90.0)..ms(110.0)]), 66.0, 0.5, "half way of the glide");
}

#[test]
fn letting_go_of_the_key_lets_go_of_the_whole_chord() {
    let mut e = engine(&bare().pick("chord", "Minor 9").with("env1_release", 20.0), SR);
    e.note_on(note(50), 1.0);
    run(&mut e, 4800);
    assert_eq!(e.telemetry().voices, 5);
    off(&mut e, 50);
    run(&mut e, ms(25.0));
    assert_eq!(e.telemetry().voices, 0);
}

#[test]
fn a_glide_arrives_when_it_says() {
    let patch = bare().pick("mode", "Mono").with("glide", 200.0);
    let mut e = engine(&patch, SR);
    e.note_on(note(48), 1.0);
    run(&mut e, 9600);
    e.note_on(note(72), 1.0);
    let [x, _] = run(&mut e, 24_000);
    let pitch = |from: f64, to: f64| key_of(&x[ms(from)..ms(to)]);
    assert_near(pitch(90.0, 110.0), 60.0, 0.3, "half way");
    assert!(pitch(170.0, 195.0) < 71.5, "not there yet");
    assert_near(pitch(201.0, 300.0), 72.0, 0.02, "there");
}

#[test]
fn tied_glides_need_a_key_still_down() {
    let patch = bare().pick("mode", "Mono").with("glide", 300.0).with("glide_tied", 1.0);
    let second = |tied: bool| {
        let mut e = engine(&patch, SR);
        e.note_on(note(48), 1.0);
        run(&mut e, 4800);
        if !tied {
            off(&mut e, 48);
        }
        e.note_on(note(60), 1.0);
        key_of(&run(&mut e, 4800)[0][1000..])
    };
    assert_near(second(false), 60.0, 0.05, "apart");
    assert!(second(true) < 53.0, "tied");
}

#[test]
fn legato_goes_on_and_mono_starts_again_and_both_come_back_to_the_key_still_down() {
    for (mode, starts_again) in [("Legato", false), ("Mono", true)] {
        let mut e = engine(&bare().pick("mode", mode).with("env1_attack", 100.0), SR);
        e.note_on(note(60), 1.0);
        run(&mut e, 9600);
        e.note_on(note(67), 1.0);
        let [x, _] = run(&mut e, ms(30.0));
        assert_eq!(peak(&x[ms(10.0)..]) < 0.12, starts_again, "{mode}: {}", peak(&x[ms(10.0)..]));
        run(&mut e, 9600);
        assert_eq!(e.telemetry().voices, 1, "{mode} has one voice");
        off(&mut e, 67);
        run(&mut e, 200);
        assert_near(key_of(&run(&mut e, 4800)[0]), 60.0, 0.02, mode);
        off(&mut e, 60);
        run(&mut e, 9600);
        assert_eq!(e.telemetry().voices, 0);
    }
}

#[test]
fn a_note_is_gone_when_its_release_is_over() {
    for release in [20.0, 400.0] {
        let mut e = engine(&bare().with("env1_release", release), SR);
        e.note_on(note(69), 1.0);
        run(&mut e, 4800);
        off(&mut e, 69);
        let [x, _] = run(&mut e, ms(f64::from(release) + 60.0));
        let end = ms(f64::from(release));
        assert!(peak(&x[end * 3 / 4..end]) > 1e-4, "still there at three quarters");
        // Behind the DC filter a trace of the last turn is left.
        assert!(peak(&x[end + 60..]) < 1e-3, "gone {}", peak(&x[end + 60..]));
        assert_eq!(e.telemetry().voices, 0);
    }
}

#[test]
fn the_filter_envelope_opens_and_closes() {
    let patch = Patch::init().with("cutoff", 200.0).with("filter_env", 6.0).with("env2_decay", 200.0).with("filter_key", 0.0);
    let mut e = engine(&patch, SR);
    e.note_on(note(45), 1.0);
    run(&mut e, 96);
    let open = e.telemetry().cutoff;
    run(&mut e, 14_400);
    assert!(open > 8000.0, "{open}");
    assert_near(f64::from(e.telemetry().cutoff), 200.0, 1.0, "closed");
}

#[test]
fn expressions_touch_only_their_own_note() {
    let mut e = engine(&bare(), SR);
    let named = |key, id| Note { key, channel: 0, id: Some(id) };
    e.note_on(named(57, 1), 1.0);
    e.note_on(named(64, 2), 1.0);
    e.express(Who { id: Some(2), ..Who::default() }, Expression::Volume(0.25));
    e.express(Who { id: Some(1), ..Who::default() }, Expression::Pan(1.0));
    e.express(Who { id: Some(2), ..Who::default() }, Expression::Tuning(1.0));
    let [l, r] = run(&mut e, 48_000);
    let (l, r) = (&l[4800..], &r[4800..]);
    let (low, high) = (partial(r, hz(57.0)), partial(r, hz(65.0)));
    assert!(partial(l, hz(57.0)) < 0.01 * low, "the first is all on the right");
    assert_near(partial(l, hz(65.0)) / high, 1.0, 0.01, "the second in the middle");
    assert_near(low / high, 4.0 * 2f64.sqrt(), 0.1, "and a quarter as loud");
    assert!(partial(r, hz(64.0)) < 0.02 * high, "and a semitone up");
}

#[test]
fn an_off_with_an_id_ends_that_note_only() {
    let mut e = engine(&bare().with("env1_release", 5.0), SR);
    for id in [1, 2] {
        e.note_on(Note { key: 60, channel: id as u8, id: Some(id) }, 1.0);
    }
    e.note_off(Who { key: Some(60), channel: None, id: Some(1) });
    run(&mut e, 960);
    assert_eq!(e.telemetry().voices, 1);
    e.note_off(Who::key(60));
    run(&mut e, 960);
    assert_eq!(e.telemetry().voices, 0);
}

#[test]
fn the_pedal_holds_notes_until_it_comes_up() {
    let mut e = engine(&bare().with("env1_release", 5.0), SR);
    e.pedal(true);
    e.note_on(note(60), 1.0);
    off(&mut e, 60);
    run(&mut e, 4800);
    assert_eq!(e.telemetry().voices, 1);
    e.pedal(false);
    run(&mut e, 960);
    assert_eq!(e.telemetry().voices, 0);
}

#[test]
fn more_notes_than_voices_cut_the_oldest_without_a_click() {
    let mut e = engine(&bare().with("volume", -12.0), SR);
    let mut out = Vec::new();
    for key in 40..80 {
        e.note_on(note(key), 1.0);
        out.extend(run(&mut e, 1200)[0].iter().copied());
        assert!(e.telemetry().voices <= 16);
    }
    assert!(e.telemetry().key_sounds(79) && !e.telemetry().key_sounds(50));
    // A click has a jump; sines of up to 800 Hz have none.
    let worst = out.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f32::max);
    assert!(worst < 0.09, "{worst}");
}

#[test]
fn velocity_counts_as_much_as_it_is_told() {
    let level = |amount: f32, velocity: f32| {
        let mut e = engine(&bare().with("amp_vel", amount), SR);
        e.note_on(note(60), velocity);
        rms(&run(&mut e, 9600)[0][2000..])
    };
    assert!((level(0.0, 0.2) - level(0.0, 1.0)).abs() < 1e-5);
    assert!(level(1.0, 0.2) < 0.15 * level(1.0, 1.0) && level(0.5, 0.2) > 0.4 * level(0.5, 1.0));
    assert_eq!(level(1.0, 0.0), 0.0);
}

#[test]
fn the_wheel_and_the_matrix_make_a_vibrato() {
    let amount = raver_engine::matrix::pitch_amount(1.0);
    let patch = bare().pick("mod1_source", "LFO 1").pick("mod1_target", "Pitch").with("mod1_amount", amount).pick("mod1_via", "Wheel");
    let patch = patch.with("lfo1_hz", 2.0).pick("lfo1_shape", "Square");
    let swing = |wheel: f32| {
        let mut e = engine(&patch, SR);
        e.mod_wheel(wheel);
        e.note_on(note(69), 1.0);
        let [x, _] = run(&mut e, 24_000);
        key_of(&x[1000..11_000]) - key_of(&x[13_000..23_000])
    };
    assert_near(swing(0.0), 0.0, 0.01, "wheel down");
    assert_near(swing(1.0), 2.0, 0.02, "wheel up");
}

#[test]
fn a_synced_lfo_follows_tempo_and_song() {
    let patch = bare()
        .pick("mod1_source", "LFO 1")
        .pick("mod1_target", "Volume")
        .with("mod1_amount", 1.0)
        .pick("lfo1_shape", "Square")
        .with("lfo1_sync", 1.0)
        .pick("lfo1_rate", "1/4")
        .pick("lfo1_mode", "Song");
    let mut e = engine(&patch, SR);
    // Half a beat into the song the wave is in its silent half.
    e.transport(120.0, Some(4.5));
    e.note_on(note(69), 1.0);
    let [x, _] = run(&mut e, 24_000);
    assert!(peak(&x[600..11_800]) < 0.01 && peak(&x[13_000..23_000]) > 0.2);
}

#[test]
fn the_clean_sub_goes_past_filter_and_distortion() {
    let patch = Patch::init().with("osc1_level", 0.0).with("sub_level", 0.5).pick("filter", "Low 12").with("cutoff", 5000.0);
    let patch = patch.pick("dist", "Hard clip").with("dist_drive", 40.0).with("drift", 0.0);
    let level = |direct: f32| {
        let x = hold(&patch.clone().with("sub_direct", direct), &[60], 0.5);
        (partial(&x[4800..], hz(48.0)), partial(&x[4800..], 3.0 * hz(48.0)))
    };
    let (clean, dirt) = level(1.0);
    assert!(clean > 0.1 && dirt < 1e-3 * clean, "{clean} {dirt}");
    assert!(level(0.0).1 > 1e-2, "through the distortion it has partials");
}

#[test]
fn distortion_of_each_note_and_of_all_together_differ_on_a_chord_only() {
    let patch = |place: &str| bare().pick("dist", "Tube").with("dist_drive", 18.0).pick("dist_place", place);
    // Two notes bent together make the difference of their pitches heard.
    let between = |place: &str| partial(&hold(&patch(place), &[60, 67], 1.0)[8000..], hz(67.0) - hz(60.0));
    assert!(between("Together") > 20.0 * between("Each note"), "{} {}", between("Together"), between("Each note"));
}

#[test]
fn nonsense_does_no_harm() {
    let mut e = Engine::new(f64::NAN);
    e.set_value(9999, 1.0);
    for i in 0..raver_engine::params::COUNT {
        e.set_value(i, f32::NAN);
    }
    e.transport(f64::NAN, Some(f64::INFINITY));
    e.pitch_bend(f32::NAN);
    e.note_on(note(200), 1.0);
    assert!(e.is_idle());
    e.note_on(note(127), f32::INFINITY);
    e.note_on(note(0), 1.0);
    e.express(Who::default(), Expression::Tuning(f32::NAN));
    e.express(Who::default(), Expression::Tuning(1e9));
    let [l, r] = run(&mut e, 9600);
    assert!(l.iter().chain(&r).all(|x| x.is_finite()));
    let (mut l, mut r) = (vec![0.0; 7], vec![0.0; 3]);
    e.process(&mut l, &mut r);
    e.process(&mut [], &mut []);
}
