//! Notes, pitch, loops, slices, stretching: what is read from the sample, and when.

mod common;

use common::*;
use layers_engine::*;

fn seconds(s: f64) -> usize {
    (s * SR) as usize
}

#[test]
fn each_key_is_a_semitone_and_tuning_adds_to_it() {
    let pitch = |layer: Layer, key: u8, tune: f32| {
        let mut rig = Rig::one(layer, sine(500.0, seconds(2.0))).set(params::TUNE, tune);
        let out = rig.left(seconds(0.4), &[(0, Do::On(key, 1.0))]);
        hz(&out[2000..18_000])
    };
    let semitones = |hz: f64| 12.0 * (hz / 500.0).log2();
    for (key, want) in [(60, 0.0), (61, 1.0), (72, 12.0), (48, -12.0)] {
        assert!((semitones(pitch(Layer::default(), key, 0.0)) - want).abs() < 0.01, "key {key}");
    }
    let tuned = Layer { root: 65, tune: 2.0, cents: 30.0, ..Layer::default() };
    assert!((semitones(pitch(tuned, 60, 1.5)) - (-5.0 + 2.3 + 1.5)).abs() < 0.01);
    let fixed = Layer { key_tracking: 0.0, ..Layer::default() };
    assert!(semitones(pitch(fixed, 90, 0.0)).abs() < 0.01, "a layer that does not follow the key");
}

#[test]
fn a_file_of_another_rate_plays_at_its_own_pitch() {
    let file = sample_kit::SampleData::new(sine(500.0, seconds(2.0)).channels().to_vec(), 24_000.0);
    let out = Rig::one(Layer::default(), file).left(seconds(0.4), &[(0, Do::On(60, 1.0))]);
    assert!((hz(&out[2000..18_000]) - 250.0).abs() < 0.1);
}

#[test]
fn on_its_root_key_a_file_comes_out_as_it_is() {
    for quality in [Quality::Stepped, Quality::Linear, Quality::Cubic, Quality::Sinc] {
        let file = sine(777.0, 5000);
        let want = file.channels()[0].clone();
        let out = Rig::one(Layer { quality, ..Layer::default() }, file).left(5000, &[(0, Do::On(60, 1.0))]);
        assert_eq!(out[..4900], want[..4900], "{quality:?}");
    }
}

#[test]
fn a_loop_sounds_on_without_a_seam() {
    // Ten cycles of 480 Hz are 1000 frames.
    let file = || sine(480.0, 1000);
    for (l, name) in [(Loop::forward(0, 1000), "forward"), (Loop::forward(300, 400), "one cycle"), (Loop::ping_pong(225, 976), "ping-pong")] {
        for key in [60, 67] {
            let layer = Layer { main_loop: l, ..Layer::default() };
            let out = Rig::one(layer, file()).left(30_000, &[(0, Do::On(key, 1.0))]);
            let slope = 0.5 * std::f32::consts::TAU * 480.0 / SR as f32 * f32::from(key - 60).mul_add(1.0 / 12.0, 0.0).exp2();
            assert!(max_step(&out[100..]) < 1.005 * slope, "{name}, key {key}: {} against {slope}", max_step(&out[100..]));
            assert!((rms(&out[20_000..]) - 0.3535).abs() < 0.01, "{name}, key {key}: it goes on: {}", rms(&out[20_000..]));
        }
    }
    let once = Rig::one(Layer::default(), file()).left(3000, &[(0, Do::On(60, 1.0))]);
    assert_eq!(peak(&once[1000..]), 0.0, "without a loop it ends");
}

#[test]
fn the_sustain_loop_holds_while_the_key_is_down_and_the_rest_plays_after() {
    // A low level up to the loop's end and a high one after it.
    let mut file = vec![0.25; 2000];
    file.resize(3000, 0.75);
    let layer = Layer { sustain_loop: Loop::forward(1000, 2000), adsr: Some(Adsr { release: 5.0, ..Adsr::default() }), ..Layer::default() };
    let out = Rig::one(layer, mono(file)).left(20_000, &[(0, Do::On(60, 1.0)), (10_500, Do::Off(60))]);
    assert!(out[..10_500].iter().all(|v| near(*v, 0.25, 1e-4)), "held in the loop");
    let after = out.iter().position(|v| *v > 0.5).unwrap();
    assert!((10_950..11_600).contains(&after), "the rest of the round, then on: {after}");
    assert_eq!(peak(&out[after + 1100..]), 0.0, "to the end of the file");
}

#[test]
fn slices_play_from_consecutive_keys_each_up_to_the_next() {
    let file: Vec<f32> = (0..8000).map(|i| [0.1, 0.2, 0.3, 0.4][i / 2000]).collect();
    let mut layer = Layer::default();
    layer.set_slices(&sample_kit::slice::grid(8000, 4), 36);
    let play = |layer: &Layer, key: u8, events: &[(usize, Do)]| {
        let mut all = vec![(0, Do::On(key, 1.0))];
        all.extend(events);
        Rig::one(layer.clone(), mono(file.clone())).left(9000, &all)
    };
    for slice in 0..4u8 {
        let out = play(&layer, 36 + slice, &[]);
        let want = 0.1 * f32::from(slice + 1);
        assert!(out[100..1900].iter().all(|v| near(*v, want, 1e-3)), "slice {slice} at its own pitch: {}", out[1000]);
        assert_eq!(peak(&out[2000..]), 0.0, "slice {slice} ends at the next marker");
    }
    assert_eq!(peak(&play(&layer, 40, &[])) + peak(&play(&layer, 35, &[])), 0.0, "no slice on this key");
    let gated = play(&layer, 37, &[(500, Do::Off(37))]);
    assert!(near(gated[499], 0.2, 1e-3) && peak(&gated[1200..]) == 0.0, "gated: the key ends it");
    layer.trigger = Trigger::OneShot;
    assert_eq!(play(&layer, 37, &[(500, Do::Off(37))]), play(&layer, 37, &[]), "one-shot: it does not");
    layer.slices.through = true;
    let through = play(&layer, 38, &[]);
    assert!(near(through[3000], 0.4, 1e-3) && peak(&through[4000..]) == 0.0, "through the next marker to the end");
}

#[test]
fn the_offset_counts_for_the_notes_after_it_and_within_a_slice() {
    let file: Vec<f32> = (0..8000).map(|i| i as f32 / 8000.0).collect();
    let mut rig = Rig::one(Layer { adsr: None, ..Layer::default() }, mono(file.clone())).set(params::NEW_NOTE_SCOPE, 3.0);
    let out = rig.left(4000, &[
        (0, Do::On(60, 1.0)),
        (1000, Do::Set(params::OFFSET, 0.5)),
        (2000, Do::On(60, 1.0)),
        (3000, Do::Set(params::OFFSET, 0.0)),
        (3000, Do::On(60, 1.0)),
    ]);
    assert!(near(out[1500], 1500.0 / 8000.0, 1e-3), "the note that sounds is left alone: {}", out[1500]);
    assert!(near(out[2500], 0.5 + 500.0 / 8000.0, 1e-3), "{}", out[2500]);
    assert!(near(out[3500], 500.0 / 8000.0, 1e-3), "{}", out[3500]);
    let mut layer = Layer::default();
    layer.set_slices(&[0, 4000], 36);
    let out = Rig::one(layer, mono(file)).set(params::OFFSET, 0.25).left(3500, &[(0, Do::On(37, 1.0))]);
    assert!(near(out[500], 5500.0 / 8000.0, 1e-3), "a quarter into the slice: {}", out[500]);
    assert_eq!(peak(&out[3000..]), 0.0);
}

#[test]
fn reverse_turns_the_next_note_round_and_a_reversed_layer_forwards() {
    let file: Vec<f32> = (0..4000).map(|i| i as f32 / 4000.0).collect();
    for (layer, param, falling) in [(false, 0.0, false), (true, 0.0, true), (false, 1.0, true), (true, 1.0, false)] {
        let mut rig = Rig::one(Layer { reverse: layer, ..Layer::default() }, mono(file.clone())).set(params::REVERSE, param);
        let out = rig.left(4100, &[(0, Do::On(60, 1.0))]);
        let (early, late) = (out[1000], out[3000]);
        assert!(near(early, if falling { 0.75 } else { 0.25 }, 1e-3) && near(late, if falling { 0.25 } else { 0.75 }, 1e-3), "{layer} {param}");
    }
}

#[test]
fn stretching_changes_the_length_and_keeps_the_pitch() {
    // How long the sound lasts, and its pitch.
    let measure = |stretch: Stretch, param: f32, key: u8| {
        let layer = Layer { stretch, ..Layer::default() };
        let mut rig = Rig::one(layer, sine(440.0, 24_000)).set(params::STRETCH, param);
        let out = rig.left(200_000, &[(0, Do::On(key, 1.0))]);
        let end = out.iter().rposition(|v| v.abs() > 0.01).unwrap();
        // The pitch by the strongest of the frequencies around it: the seams of the cycles leave the
        // crossings of zero in no order.
        let part = &out[2000..end.min(12_000)];
        let strength = |hz: f64| {
            let (mut a, mut b) = (0.0, 0.0);
            for (i, v) in part.iter().enumerate() {
                let w = 0.5 - 0.5 * (std::f64::consts::TAU * i as f64 / part.len() as f64).cos();
                let p = std::f64::consts::TAU * hz * i as f64 / SR;
                a += w * f64::from(*v) * p.cos();
                b += w * f64::from(*v) * p.sin();
            }
            a.hypot(b)
        };
        let best = (300..1000).step_by(5).map(f64::from).max_by(|a, b| strength(*a).total_cmp(&strength(*b))).unwrap();
        (end as f64 / 24_000.0, best)
    };
    let on = |speed: f32| Stretch { on: true, speed, cycle: 40.0, ..Stretch::default() };
    for (speed, lasts) in [(0.25, 4.0), (0.5, 2.0), (2.0, 0.5), (4.0, 0.25)] {
        for (length, pitch) in [measure(on(speed), 1.0, 60), measure(Stretch::default(), speed, 60)] {
            // The last cycle of a slow sound reads ahead of it and so is done a little earlier.
            assert!((-0.08..0.01).contains(&(length - lasts)), "{speed}: {length}");
            assert!((pitch - 440.0).abs() <= 25.0, "{speed}: {pitch} Hz");
        }
    }
    let (length, _) = measure(on(0.5), 2.0, 60);
    assert!((length - 1.0).abs() < 0.01, "the parameter multiplies the layer's speed: {length}");
    let (length, pitch) = measure(on(0.5), 1.0, 72);
    assert!((length - 1.0).abs() < 0.05 && (pitch - 880.0).abs() <= 25.0, "an octave up is half as long: {length} {pitch}");
    let (length, pitch) = measure(Stretch { keep_time: true, ..on(0.5) }, 1.0, 72);
    assert!((length - 2.0).abs() < 0.07 && (pitch - 880.0).abs() <= 25.0, "unless the time is kept: {length} {pitch}");
}

#[test]
fn stretching_can_begin_and_change_while_a_note_sounds() {
    let mut rig = Rig::one(Layer::default(), sine(440.0, 48_000));
    let out = rig.left(100_000, &[(0, Do::On(60, 1.0)), (24_000, Do::Set(params::STRETCH, 0.5))]);
    let end = out.iter().rposition(|v| v.abs() > 0.01).unwrap();
    assert!((70_700..72_010).contains(&end), "but for the end of the last cycle, half as it was, half twice as long: {end}");
    assert!(max_step(&out[..24_000]) * 1.6 > max_step(&out), "no click where the cycles fade into each other: {}", max_step(&out));
}

#[test]
fn key_and_velocity_ranges_choose_the_layers_and_picking_takes_turns() {
    let file = |v: f32| level(v, 48_000);
    let low = Layer { keys: [0, 59], ..Layer::default() };
    let soft = Layer { keys: [60, 127], velocities: [1, 63], ..Layer::default() };
    let hard = Layer { keys: [60, 127], velocities: [64, 127], ..Layer::default() };
    let layers = Instrument { layers: vec![low, soft, hard], ..Instrument::default() };
    let heard = |i: &Instrument, key: u8, velocity: f32| {
        let mut rig = Rig::new(i.clone(), vec![file(0.1), file(0.2), file(0.4)]).set(params::VELOCITY, 0.0);
        rig.left(2000, &[(0, Do::On(key, velocity))])[1000]
    };
    assert!(near(heard(&layers, 40, 1.0), 0.1, 1e-3) && near(heard(&layers, 60, 0.3), 0.2, 1e-3) && near(heard(&layers, 60, 0.9), 0.4, 1e-3));
    let mut stack = Instrument { layers: vec![Layer::default(); 3], ..Instrument::default() };
    assert!(near(heard(&stack, 60, 1.0), 0.7, 1e-3), "all of them");
    stack.layers[1].mute = true;
    assert!(near(heard(&stack, 60, 1.0), 0.5, 1e-3), "but for the muted");
    stack.layers[1].mute = false;
    let run = |pick: Pick| {
        let mut rig = Rig::new(Instrument { pick, ..stack.clone() }, vec![file(0.1), file(0.2), file(0.4)]);
        let events: Vec<_> = (0..24).map(|i| (i * 1000, Do::On(60, 1.0))).collect();
        let out = rig.left(24_000, &events);
        (0..24).map(|i| (out[i * 1000 + 900] * 10.0).round() as i32).collect::<Vec<_>>()
    };
    assert_eq!(run(Pick::Turn), [1, 2, 4].repeat(8));
    let random = run(Pick::Random);
    assert!(random.windows(2).all(|w| w[0] != w[1]) && [1, 2, 4].iter().all(|v| random.contains(v)), "{random:?}");
    assert_ne!(random, [1, 2, 4].repeat(8));
}
