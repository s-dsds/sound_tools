//! What notes do to each other, and what the host does to notes that sound.

mod common;

use common::*;
use layers_engine::*;

/// A layer whose sound is its level, so that several notes add up to something to be read.
fn steady() -> Layer {
    Layer { main_loop: Loop::forward(0, 1000), key_tracking: 0.0, ..Layer::default() }
}

fn rig(layer: Layer) -> Rig {
    Rig::one(layer, level(0.125, 1000))
}

/// How many notes of [`rig`] at full velocity are heard at each of `at`.
fn count(out: &[f32], at: usize) -> f32 {
    out[at] / 0.125
}

fn with_fade(seconds: f32) -> Rig {
    let envelopes = Envelopes { fade_out: seconds, ..Envelopes::default() };
    Rig::new(Instrument { envelopes, ..Instrument::of(steady()) }, vec![level(0.125, 1000)])
}

#[test]
fn a_new_note_cuts_the_old_one_leaves_it_releases_it_or_fades_it() {
    let two = [(0, Do::On(60, 1.0)), (10_000, Do::On(60, 1.0)), (40_000, Do::Off(60))];
    let play = |action: f32| {
        let mut rig = with_fade(0.5).set(params::NEW_NOTE, action);
        rig.act(Do::Set(params::RELEASE, 100.0));
        rig.left(60_000, &two)
    };
    let cut = play(0.0);
    assert!(near(count(&cut, 10_200), 1.0, 0.01), "cut: {}", count(&cut, 10_200));
    let go_on = play(1.0);
    assert!(near(count(&go_on, 39_000), 2.0, 0.01), "continue: {}", count(&go_on, 39_000));
    assert!(near(count(&go_on, 59_000), 1.0, 0.01), "the note-off is for the new one: {}", count(&go_on, 59_000));
    let off = play(2.0);
    // A tenth of a second of release is over after 4800 frames; half way there is little left.
    assert!((1.0..1.2).contains(&count(&off, 12_400)) && near(count(&off, 15_000), 1.0, 0.001), "note off: {}", count(&off, 12_400));
    let fade = play(3.0);
    assert!(near(count(&fade, 22_000), 1.5, 0.02) && near(count(&fade, 34_500), 1.0, 0.001), "fade: {}", count(&fade, 22_000));
}

#[test]
fn the_scope_says_which_old_notes_a_new_one_is_for() {
    // Notes on other keys and channels: what is left of the first one when the second plays?
    let left = |scope: f32, key: u8, channel: i16| {
        let mut rig = rig(steady()).set(params::NEW_NOTE_SCOPE, scope);
        let out = rig.left(5000, &[(0, Do::Say(60, 1, 1, 1.0)), (2000, Do::Say(key, channel, 2, 1.0))]);
        count(&out, 4000).round() as i32
    };
    assert_eq!([left(0.0, 60, 2), left(0.0, 61, 1)], [1, 2], "the same key");
    assert_eq!([left(1.0, 61, 2)], [1], "the same layer");
    assert_eq!([left(2.0, 61, 1), left(2.0, 60, 2)], [1, 2], "the same channel");
    assert_eq!([left(3.0, 61, 2)], [1], "all");
    let two = Instrument { layers: vec![Layer { keys: [0, 60], ..steady() }, Layer { keys: [61, 127], ..steady() }], ..Instrument::default() };
    let mut rig = Rig::new(two, vec![level(0.125, 1000), level(0.125, 1000)]).set(params::NEW_NOTE_SCOPE, 1.0);
    let out = rig.left(5000, &[(0, Do::On(60, 1.0)), (2000, Do::On(61, 1.0))]);
    assert!(near(count(&out, 4000), 2.0, 0.01), "another layer is left alone");
}

#[test]
fn a_choke_group_silences_its_other_members_but_not_its_own_note() {
    let closed = Layer { keys: [42, 42], choke: 1, ..steady() };
    let open = Layer { keys: [46, 46], choke: 1, ..steady() };
    let both = Layer { keys: [46, 46], choke: 1, ..steady() };
    let other = Layer { keys: [50, 50], choke: 2, ..steady() };
    let i = Instrument { layers: vec![closed, open, both, other], ..Instrument::default() };
    let mut rig = Rig::new(i, vec![level(0.125, 1000), level(0.125, 1000), level(0.125, 1000), level(0.125, 1000)]);
    let out = rig.left(5000, &[(0, Do::On(50, 1.0)), (1000, Do::On(46, 1.0)), (3000, Do::On(42, 1.0))]);
    assert!(near(count(&out, 2900), 3.0, 0.01), "two layers of one note sound together: {}", count(&out, 2900));
    assert!(near(count(&out, 3300), 2.0, 0.01), "the closed one stops both; the other group stays: {}", count(&out, 3300));
}

#[test]
fn a_cut_does_not_click() {
    let mut rig = rig(steady());
    let out = rig.left(6000, &[(0, Do::On(60, 1.0)), (2000, Do::Choke(60))]);
    assert_eq!(peak(&out[2000 + (CUT_TIME * SR) as usize + 2..]), 0.0);
    assert!(max_step(&out[1..]) < 0.0011, "{}", max_step(&out[1..]));
}

#[test]
fn expressions_act_at_their_frame_on_their_note_only() {
    let mut rig = rig(steady());
    let out = rig.play(8000, &[
        (0, Do::Say(60, 0, 1, 1.0)),
        (0, Do::Say(64, 0, 2, 1.0)),
        (3001, Do::ExpressId(1, Expression::Volume(0.5))),
        (5003, Do::ExpressId(2, Expression::Pan(-1.0))),
    ]);
    assert!(near(count(&out[0], 3000), 2.0, 1e-3) && count(&out[0], 3001) < 2.0, "from that frame on");
    assert!(near(count(&out[0], 3400), 1.5, 2e-3), "one of two at half: {}", count(&out[0], 3400));
    assert!(near(count(&out[1], 5002), 1.5, 2e-3) && count(&out[1], 5003) < 1.499);
    assert!(near(count(&out[0], 5500), 1.5, 2e-3) && near(count(&out[1], 5500), 0.5, 2e-3), "the other to the left");
    // By key, only the newest note of the key is meant.
    let mut rig = common::Rig::one(steady(), level(0.125, 1000)).set(params::NEW_NOTE, 1.0);
    let out = rig.left(8000, &[(0, Do::On(60, 1.0)), (1000, Do::On(60, 1.0)), (2000, Do::Express(60, Expression::Volume(0.0)))]);
    assert!(near(count(&out, 4000), 1.0, 2e-3), "{}", count(&out, 4000));
}

#[test]
fn an_expression_sent_with_the_note_is_there_from_its_first_frame() {
    let out = rig(steady()).left(2000, &[(500, Do::On(60, 1.0)), (500, Do::Express(60, Expression::Volume(0.25)))]);
    assert!(near(count(&out, 500), 0.25, 1e-3), "{}", count(&out, 500));
}

#[test]
fn tuning_and_the_pitch_wheel_change_the_pitch_at_their_frame() {
    let play = |events: &[(usize, Do)]| Rig::one(Layer::default(), sine(400.0, 200_000)).left(40_000, events);
    let out = play(&[(0, Do::On(60, 1.0)), (15_000, Do::Express(60, Expression::Tuning(12.0))), (30_000, Do::Express(60, Expression::Tuning(0.0)))]);
    assert!((hz(&out[1000..15_000]) - 400.0).abs() < 0.2);
    assert!((hz(&out[15_050..30_000]) - 800.0).abs() < 0.4);
    assert!((hz(&out[30_050..]) - 400.0).abs() < 0.2);
    let plain = play(&[(0, Do::On(60, 1.0))]);
    let first = (0..40_000).find(|&i| (out[i] - plain[i]).abs() > 1e-6).unwrap();
    assert_eq!(first, 15_001, "the frame after is the first that is read further on");
    let bent = play(&[(0, Do::On(60, 1.0)), (15_000, Do::Bend(2.0))]);
    assert!((hz(&bent[16_000..]) - 400.0 * (2.0f64 / 12.0).exp2()).abs() < 0.3);
}

#[test]
fn a_mono_note_slides_to_the_next_and_back_to_a_key_still_held() {
    let play = |mono: f32, glide: f32| {
        let mut rig = Rig::one(Layer::default(), sine(400.0, 400_000)).set(params::MONO, mono).set(params::GLIDE, glide);
        rig.left(48_000, &[(0, Do::On(60, 1.0)), (12_000, Do::On(72, 1.0)), (30_000, Do::Off(72)), (46_000, Do::Off(60))])
    };
    for mono in [1.0, 2.0] {
        let out = play(mono, 100.0);
        assert!((hz(&out[1000..12_000]) - 400.0).abs() < 0.3);
        let half = hz(&out[14_200..14_600]);
        assert!((half / 400.0).log2() > 0.4 && (half / 400.0).log2() < 0.6, "half way there half the time later: {half}");
        assert!((hz(&out[17_200..30_000]) - 800.0).abs() < 0.6, "there: {}", hz(&out[17_200..30_000]));
        assert!((hz(&out[35_200..46_000]) - 400.0).abs() < 0.3, "and back");
        assert!(peak(&out[47_500..]) < 1e-3, "one note at a time, and it ends");
        assert!(peak(&out[13_000..30_000]) < 0.501 && peak(&out[30_200..46_000]) < 0.501, "never two");
    }
    let steps = |out: &[f32]| max_step(&out[11_990..12_200]);
    assert!((hz(&play(2.0, 0.0)[12_100..30_000]) - 800.0).abs() < 0.6, "no glide: at once");
    assert!(steps(&play(2.0, 100.0)) < 0.03, "legato goes on where it was");
}

#[test]
fn legato_between_slices_starts_the_next_slice() {
    let mut layer = Layer::default();
    layer.set_slices(&[0, 20_000], 36);
    let file: Vec<f32> = (0..40_000).map(|i| if i < 20_000 { 0.2 } else { 0.4 }).collect();
    let out = Rig::one(layer, mono(file)).set(params::MONO, 2.0).left(6000, &[(0, Do::On(36, 1.0)), (3000, Do::On(37, 1.0))]);
    assert!(near(out[2000], 0.2, 1e-3) && near(out[4000], 0.4, 1e-3), "{} {}", out[2000], out[4000]);
}

#[test]
fn too_many_voices_cost_the_quietest_that_was_let_go_of() {
    let mut rig = rig(steady()).set(params::VOICES, 4.0).set(params::RELEASE, 20_000.0);
    let mut events: Vec<_> = (0..4).map(|i| (i * 100, Do::On(60 + i as u8, 1.0))).collect();
    events.extend([(1000, Do::Off(62)), (4000, Do::On(70, 1.0)), (6000, Do::Off(62))]);
    let out = rig.left(8000, &events);
    assert!(near(count(&out, 5000), 4.0, 0.01), "the three held and the new one: {}", count(&out, 5000));
    assert_eq!(rig.engine.telemetry().voices, 4);
    // Far more at once than there are voices.
    let mut rig = common::Rig::one(steady(), level(0.01, 1000)).set(params::NEW_NOTE, 1.0);
    let many: Vec<_> = (0..300).map(|i| (i * 3, Do::Say((i % 100) as u8, 0, i as i32, 1.0))).collect();
    let out = rig.left(4000, &many);
    assert!(near(out[3900], 0.64, 0.01), "{}", out[3900]);
}

#[test]
fn every_note_on_is_ended_by_a_note_off_with_or_without_an_id() {
    for action in [0.0, 1.0, 2.0, 3.0] {
        let mut rig = rig(steady()).set(params::NEW_NOTE, action);
        let out = rig.left(30_000, &[(0, Do::On(60, 1.0)), (1000, Do::On(60, 1.0)), (2000, Do::Off(60)), (3000, Do::Off(60))]);
        assert_eq!(peak(&out[20_000..]), 0.0, "new note action {action}");
    }
    let mut rig = rig(steady()).set(params::NEW_NOTE, 1.0);
    let ids = [(0, Do::Say(60, 0, 7, 1.0)), (1000, Do::Say(60, 0, 8, 1.0)), (5000, Do::OffId(7)), (9000, Do::OffId(8))];
    let out = rig.left(12_000, &ids);
    assert!(near(count(&out, 8000), 1.0, 0.01) && peak(&out[11_000..]) == 0.0, "an id finds its note even behind a newer one");
}

#[test]
fn the_pedal_holds_what_is_let_go_of() {
    let mut rig = rig(steady());
    let out = rig.left(9000, &[(0, Do::Pedal(true)), (0, Do::On(60, 1.0)), (1000, Do::Off(60)), (5000, Do::Pedal(false))]);
    assert!(near(count(&out, 4900), 1.0, 0.01) && peak(&out[7000..]) == 0.0);
}

#[test]
fn an_edit_is_heard_on_the_notes_that_sound() {
    let mut rig = rig(steady());
    rig.left(1000, &[(0, Do::On(60, 1.0))]);
    let old = rig.engine.program().clone();
    let mut instrument = old.instrument.clone();
    instrument.layers[0].level = -20.0;
    let edited = std::sync::Arc::new(Program::new(instrument, old.samples.clone()));
    let kept = rig.engine.set_program(edited.clone());
    let out = rig.left(1000, &[]);
    assert!(near(out[900], 0.0125, 1e-4) && out[0] > 0.1, "and it glides there: {}", out[0]);
    // Another sound in its place: the note plays out as it was.
    let other = Program::new(edited.instrument.clone(), vec![Some(std::sync::Arc::new(level(1.0, 1000)))]);
    let _older = rig.engine.set_program(std::sync::Arc::new(other));
    assert!(near(rig.left(1000, &[])[900], 0.0125, 1e-4));
    drop(kept);
}
