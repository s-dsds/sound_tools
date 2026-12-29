//! The outputs: what each microphone hears, and that the main mix is their sum.

mod common;
use common::*;
use drum_synth::analysis::peak;
use drummer_engine::keys::Act;
use drummer_engine::params as p;

#[test]
fn without_bleed_the_snare_microphone_hears_nothing_of_the_hats() {
    let hits = [(0.0, Do::Hit(Act::Hat, 1.0)), (0.3, Do::Hit(Act::HatOpen, 1.0))];
    let run = |bleed: f32| peak(&play(&kit("Tight Ska").with("bleed", bleed), 1.0, &hits).mono(2));
    let (none, table) = (run(0.0), run(1.0));
    println!("none {none}, all {table:.4}");
    assert_eq!(none, 0.0);
    assert!(table > 1e-3);
}

#[test]
fn the_main_mix_is_the_sum_of_the_microphones() {
    for patch in drummer_engine::factory_patches() {
        let h = play(&patch, 2.0, &groove());
        let gain = |i: usize| p::gain(patch.values[i]);
        let faders = [p::MIC_CLOSE, p::MIC_CLOSE, p::MIC_CLOSE, p::MIC_CLOSE, p::MIC_OVER, p::MIC_ROOM].map(gain);
        for side in 0..2 {
            let main = &h.0[0][side];
            let apart = (0..main.len()).fold(0.0f32, |m, i| {
                let sum: f32 = faders.iter().zip(&h.0[1..]).map(|(g, mic)| g * mic[side][i]).sum();
                m.max((main[i] - sum * gain(p::VOLUME)).abs())
            });
            assert!(apart < 3e-5 * peak(main), "{}: {apart}", patch.name);
        }
    }
}

#[test]
fn the_outputs_are_silent_until_direct_outs_is_on() {
    let run = |on: f32| {
        let hits = [(0.0, Do::Set(p::DIRECT, on)), (0.0, Do::Hit(Act::Snare, 1.0))];
        play(&kit("Dry Funk"), 0.3, &hits)
    };
    let (off, on) = (run(0.0), run(1.0));
    assert!(off.0[1..].iter().flatten().flatten().all(|x| *x == 0.0));
    assert!(on.0[1..].iter().filter(|mic| peak(&mic[0]) > 1e-4).count() >= 5);
    assert!(off.0[0] == on.0[0]);
}

#[test]
fn a_fader_that_moves_does_not_click() {
    let ride = [(0.0, Do::Hit(Act::Kick, 0.0)), (0.3, Do::Set(p::MIC_OVER, p::SHUT)), (0.3, Do::Set(p::VOLUME, -20.0))];
    assert!(peak(&play(&kit("Open Room"), 0.5, &ride).mono(0)) == 0.0);
    let hits = [(0.0, Do::Hit(Act::Tom(3), 0.9)), (0.3, Do::Set(p::MIC_CLOSE, p::SHUT)), (0.3, Do::Set(p::MIC_OVER, p::SHUT))];
    let x = play(&kit("Open Room"), 0.5, &hits).mono(0);
    let high = |t: f64| energy(span(&x, t, t + 0.02), 3000.0, 20_000.0);
    assert!(high(0.3) < 4.0 * high(0.27) + 1e-6, "{} {}", high(0.3), high(0.27));
}

#[test]
fn hats_are_left_and_the_floor_tom_is_right() {
    let side = |act: Act| {
        let h = play(&kit("Open Room"), 0.5, &[(0.0, Do::Hit(act, 0.9))]);
        db(energy(&h.0[0][1], 100.0, 20_000.0) / energy(&h.0[0][0], 100.0, 20_000.0))
    };
    let (hats, snare, floor) = (side(Act::HatOpen), side(Act::Snare), side(Act::Tom(3)));
    println!("right over left: hats {hats:.1} dB, snare {snare:.1}, floor tom {floor:.1}");
    assert!(hats < -1.5 && snare.abs() < 1.5 && floor > 1.5);
}
