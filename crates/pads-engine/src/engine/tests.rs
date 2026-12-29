use super::*;
use crate::kits::factory_pad_names;
use crate::kit::{Pad, Source, LAYER_PARAMS};
use drum_synth::{Model, Sound};
use std::f64::consts::TAU;

const SR: f64 = 48_000.0;
const MAX_BLOCK: usize = 512;
const BLOCK: usize = 64;
/// Frames of 1 ms.
const MS: usize = 48;

// ---- helpers ------------------------------------------------------------------------------

/// Controls with nothing on the main bus but the pads: no room, glue or clip.
fn dry() -> Controls {
    Controls { room: 0.0, ..Controls::default() }
}

fn engine(kit: Kit) -> Engine {
    let mut e = Engine::new(SR, MAX_BLOCK);
    e.controls = dry();
    drop(e.set_kit(Arc::new(kit)));
    e
}

/// Renders `frames` in blocks of `block`, returning every bus.
fn render_all(e: &mut Engine, frames: usize, block: usize) -> Vec<Vec<[f32; 2]>> {
    let mut out = vec![Vec::with_capacity(frames); OUTPUTS];
    let mut done = 0;
    while done < frames {
        let n = block.min(frames - done);
        e.process(n);
        for (b, bus) in out.iter_mut().enumerate() {
            let (l, r) = e.bus(b);
            assert_eq!(l.len(), n);
            for (i, (&l, &r)) in l.iter().zip(r).enumerate() {
                assert!(l.is_finite() && r.is_finite(), "bus {b}, frame {}", done + i);
                if !e.bus_active(b) {
                    assert_eq!((l, r), (0.0, 0.0), "inactive bus {b} is silent");
                }
                bus.push([l, r]);
            }
        }
        done += n;
    }
    out
}

/// The main bus.
fn render(e: &mut Engine, frames: usize) -> Vec<[f32; 2]> {
    render_all(e, frames, BLOCK).swap_remove(0)
}

/// Renders until no voice sounds (at most `max` frames); returns the main bus.
fn render_out(e: &mut Engine, max: usize) -> Vec<[f32; 2]> {
    let mut out = Vec::new();
    while out.len() < max {
        out.extend(render(e, BLOCK));
        if e.telemetry().voices == 0 {
            break;
        }
    }
    out
}

fn mono(data: Vec<f32>) -> Arc<SampleData> {
    Arc::new(SampleData::new(vec![data], SR))
}

fn sine(freq: f64, amplitude: f64, frames: usize, sr: f64) -> Vec<f32> {
    (0..frames).map(|i| (amplitude * (TAU * freq * i as f64 / sr).sin()) as f32).collect()
}

/// White noise in -0.5..0.5, the same for the same seed.
fn noise(frames: usize, seed: u64) -> Vec<f32> {
    let mut r = crate::tools::Rng::new(seed);
    (0..frames).map(|_| r.bipolar() * 0.5).collect()
}

fn sample_layer(data: &Arc<SampleData>) -> Layer {
    Layer::sample(Arc::clone(data))
}

/// A kit with `pad` at 0 and nothing else.
fn one_pad(pad: Pad) -> Kit {
    Kit::new().with_pad(0, pad)
}

fn left(x: &[[f32; 2]]) -> Vec<f32> {
    x.iter().map(|f| f[0]).collect()
}

fn right(x: &[[f32; 2]]) -> Vec<f32> {
    x.iter().map(|f| f[1]).collect()
}

fn peak(x: &[f32]) -> f32 {
    x.iter().fold(0.0, |p, v| p.max(v.abs()))
}

fn peak2(x: &[[f32; 2]]) -> f32 {
    x.iter().fold(0.0, |p, f| p.max(f[0].abs()).max(f[1].abs()))
}

fn rms(x: &[f32]) -> f64 {
    (x.iter().map(|&v| f64::from(v).powi(2)).sum::<f64>() / x.len().max(1) as f64).sqrt()
}

/// Amplitude of the component at `freq` (exact for whole numbers of cycles).
fn amplitude(x: &[f32], freq: f64) -> f64 {
    let coeff = 2.0 * (TAU * freq / SR).cos();
    let (mut s1, mut s2) = (0.0f64, 0.0f64);
    for &v in x {
        let s = f64::from(v) + coeff * s1 - s2;
        s2 = s1;
        s1 = s;
    }
    2.0 * (s1 * s1 + s2 * s2 - coeff * s1 * s2).max(0.0).sqrt() / x.len() as f64
}

/// Index of the first frame louder than `threshold`.
fn onset(x: &[f32], threshold: f32) -> Option<usize> {
    x.iter().position(|v| v.abs() > threshold)
}

// ---- basics -------------------------------------------------------------------------------

#[test]
fn a_factory_hit_sounds_on_the_main_bus_and_ends_then_the_engine_idles() {
    let names = factory_pad_names();
    let mut e = Engine::new(SR, MAX_BLOCK);
    e.controls.room = 0.3;
    for pad in 0..BANK_PADS {
        e.note_on(pad, 0.9);
        let mut out = Vec::new();
        let mut sounded = 0.0f32;
        while out.len() < (12.0 * SR) as usize {
            let block = render(&mut e, BLOCK);
            sounded = sounded.max(e.telemetry().pads[pad]);
            out.extend(block);
            if e.telemetry().voices == 0 && !e.bus_active(0) {
                break;
            }
        }
        let name = names[pad];
        assert!(peak2(&out) > 0.01, "{name} is silent");
        assert!(sounded > 0.01, "{name}: pad meter {sounded}");
        assert!(out.len() < (12.0 * SR) as usize, "{name} never ends");
        // Then nothing at all happens.
        let after = render(&mut e, 4 * BLOCK);
        assert!(after.iter().all(|f| *f == [0.0; 2]), "{name}");
        assert!(!e.bus_active(0) && e.telemetry().voices == 0 && e.telemetry().peak == [0.0; 2]);
        assert_eq!(e.telemetry().pads, [0.0; PADS]);
    }
    // Hits on other banks (empty in the factory kit) and nonsense do nothing.
    e.note_on(BANK_PADS, 1.0);
    e.note_on(PADS, 1.0);
    e.note_on(3, f32::NAN);
    e.note_on(3, 0.0);
    e.note_off(PADS);
    assert!(render(&mut e, 1000).iter().all(|f| *f == [0.0; 2]));
}

#[test]
fn processing_nothing_does_nothing_and_more_than_a_block_is_held_to_it() {
    let data = mono(noise(4000, 1));
    let mut e = engine(one_pad(Pad::new().with_layer(sample_layer(&data))));
    e.note_on(0, 1.0);
    e.process(0);
    assert_eq!(e.bus(0).0.len(), 0);
    assert!(!e.bus_active(0));
    e.process(MAX_BLOCK * 3);
    assert_eq!(e.bus(0).0.len(), MAX_BLOCK);
    assert_eq!(e.bus(0).0, &data.channels()[0][..MAX_BLOCK]);
    e.process(0);
    assert_eq!(e.bus(0).0.len(), MAX_BLOCK, "the last block stays readable");
    assert_eq!(e.bus(OUTPUTS), (&[][..], &[][..]));
    assert!(!e.bus_active(OUTPUTS));
    assert_eq!(Engine::new(f64::NAN, 0).max_block(), 1);
}

// ---- samples ------------------------------------------------------------------------------

#[test]
fn a_sample_at_unity_plays_the_file_exactly() {
    // Level 0 dB, pan centre, velocity 1 and a centred pad are all exactly unity, and the main
    // bus adds nothing without room, glue or clip: the output is the file, value for value
    // (mono files on both sides), in any block size.
    let mono_data = noise(10_000, 2);
    let stereo = Arc::new(SampleData::new(vec![noise(10_000, 3), noise(10_000, 4)], SR));
    for (data, sides) in [(mono(mono_data.clone()), [&mono_data, &mono_data]), (stereo.clone(), [&stereo.channels()[0], &stereo.channels()[1]])] {
        for block in [BLOCK, 37, MAX_BLOCK] {
            let mut e = engine(one_pad(Pad::new().with_layer(sample_layer(&data))));
            e.note_on(0, 1.0);
            let out = render_all(&mut e, 12_000, block).swap_remove(0);
            assert_eq!(left(&out[..10_000]), *sides[0]);
            assert_eq!(right(&out[..10_000]), *sides[1]);
            assert!(out[10_000..].iter().all(|f| *f == [0.0; 2]));
            assert_eq!(e.telemetry().voices, 0);
        }
    }
}

#[test]
fn reverse_plays_the_file_backwards() {
    let data = noise(5000, 5);
    let mut e = engine(one_pad(Pad::new().with_layer(sample_layer(&mono(data.clone())).with("reverse", 1.0))));
    e.note_on(0, 1.0);
    let out = left(&render(&mut e, 6000));
    let backwards: Vec<f32> = data.iter().rev().copied().collect();
    assert_eq!(out[..5000], backwards[..]);
    assert!(out[5000..].iter().all(|&v| v == 0.0));
}

#[test]
fn a_slice_plays_only_its_frames_and_fades_where_it_cuts_the_file() {
    let data = noise(10_000, 6);
    let file = mono(data.clone());
    let layer = Layer::new(Source::slice(Some(file.clone()), 2000, 5000));
    let mut e = engine(one_pad(Pad::new().with_layer(layer)));
    e.note_on(0, 1.0);
    let out = left(&render(&mut e, 4000));
    // About 1 ms in and 2 ms out, exact in between.
    assert_eq!(out[MS..3000 - 2 * MS], data[2000 + MS..5000 - 2 * MS]);
    for k in 0..MS {
        assert!(out[k].abs() <= data[2000 + k].abs() && out[k].abs() < data[2000 + k].abs() + 1e-9);
    }
    assert!(out[0].abs() < 0.03 * data[2000].abs().max(0.01) + 1e-6, "{} {}", out[0], data[2000]);
    assert!(out[2999].abs() < 0.03, "{}", out[2999]);
    assert!(out[3000..].iter().all(|&v| v == 0.0));
    // Reversed, it fades where it starts (inside) and ends (inside) the same way.
    let layer = Layer::new(Source::slice(Some(file), 2000, 5000)).with("reverse", 1.0);
    let mut e = engine(one_pad(Pad::new().with_layer(layer)));
    e.note_on(0, 1.0);
    let out = left(&render(&mut e, 4000));
    for k in MS..3000 - 2 * MS {
        assert_eq!(out[k], data[4999 - k]);
    }
    assert!(out[3000..].iter().all(|&v| v == 0.0));
}

#[test]
fn a_sample_tuned_up_an_octave_plays_twice_as_fast() {
    let file = mono(sine(500.0, 0.5, 48_000, SR));
    let mut e = engine(one_pad(Pad::new().with_layer(sample_layer(&file).with("tune", 12.0))));
    e.note_on(0, 1.0);
    let out = left(&render_out(&mut e, 48_000));
    assert!((23_900..24_200).contains(&out.len()), "{}", out.len());
    let middle = &out[2400..21_600];
    assert!((amplitude(middle, 1000.0) - 0.5).abs() < 0.01, "{}", amplitude(middle, 1000.0));
    assert!(amplitude(middle, 500.0) < 0.01);
    // Fine tuning and the pad's tune add up: +11 st +100 ct, or the pad an octave up.
    for pad in [
        Pad::new().with_layer(sample_layer(&file).with("tune", 11.0).with("fine", 100.0)),
        Pad::new().with_layer(sample_layer(&file)).with("tune", 12.0),
    ] {
        let mut e = engine(one_pad(pad));
        e.note_on(0, 1.0);
        let out = left(&render(&mut e, 20_000));
        assert!((amplitude(&out[2400..19_200], 1000.0) - 0.5).abs() < 0.01);
    }
}

#[test]
fn a_sample_at_another_rate_plays_at_its_own_pitch_and_length() {
    let file = Arc::new(SampleData::new(vec![sine(500.0, 0.5, 24_000, 24_000.0)], 24_000.0));
    let mut e = engine(one_pad(Pad::new().with_layer(sample_layer(&file))));
    e.note_on(0, 1.0);
    let out = left(&render_out(&mut e, 96_000));
    assert!((47_900..48_200).contains(&out.len()), "{}", out.len());
    assert!((amplitude(&out[4800..43_200], 500.0) - 0.5).abs() < 0.01);
}

#[test]
fn the_pitch_envelope_starts_high_and_falls_back() {
    let file = mono(sine(500.0, 0.5, 48_000, SR));
    let layer = sample_layer(&file).with("pitch_env", 12.0).with("pitch_decay", 100.0);
    let mut e = engine(one_pad(Pad::new().with_layer(layer)));
    e.note_on(0, 1.0);
    let out = left(&render(&mut e, 19_200));
    // Zero crossings per 10 ms: about 20 at first (1 kHz), 10 once settled (500 Hz).
    let crossings = |x: &[f32]| x.windows(2).filter(|w| (w[0] < 0.0) != (w[1] < 0.0)).count();
    assert!(crossings(&out[0..480]) >= 15, "{}", crossings(&out[0..480]));
    assert!((9..=11).contains(&crossings(&out[14_400..14_880])), "{}", crossings(&out[14_400..14_880]));
}

#[test]
fn gate_releases_on_note_off_and_a_one_shot_ignores_it() {
    let file = mono(vec![0.5; 96_000]);
    let gated = sample_layer(&file).with("gate", 1.0).with("release", 50.0).with("curve", 0.0);
    let mut e = engine(one_pad(Pad::new().with_layer(gated)));
    e.note_on(0, 1.0);
    render(&mut e, 4800);
    e.note_off(0);
    let out = left(&render(&mut e, 4800));
    assert!((out[0] - 0.5).abs() < 0.01);
    assert!((out[25 * MS] - 0.25).abs() < 0.01, "{}", out[25 * MS]);
    assert!(out[50 * MS..].iter().all(|&v| v == 0.0));
    assert_eq!(e.telemetry().voices, 0);

    let mut e = engine(one_pad(Pad::new().with_layer(sample_layer(&file))));
    e.note_on(0, 1.0);
    render(&mut e, 4800);
    e.note_off(0);
    let out = left(&render(&mut e, 9600));
    assert!(out.iter().all(|&v| v == 0.5), "a one-shot plays through");
    assert_eq!(e.telemetry().voices, 1);
}

#[test]
fn a_tap_between_two_blocks_is_heard_and_does_not_stick() {
    let file = mono(vec![0.5; 96_000]);
    let gated = sample_layer(&file).with("gate", 1.0).with("release", 20.0);
    let mut e = engine(Kit::new().with_pad(0, Pad::new().with_layer(gated)).with_pad(1, factory_kit().pads[2].clone()));
    render(&mut e, 1000);
    e.note_on(0, 1.0);
    e.note_off(0);
    e.note_on(1, 1.0);
    e.note_off(1);
    let out = render(&mut e, 2 * BLOCK);
    assert!(peak2(&out) > 0.3, "heard: {}", peak2(&out));
    let rest = render_out(&mut e, (5.0 * SR) as usize);
    assert!(rest.len() < (5.0 * SR) as usize, "stuck");
    assert_eq!(e.telemetry().voices, 0);
}

#[test]
fn the_envelope_attacks_holds_and_decays() {
    let file = mono(vec![1.0; 48_000]);
    let layer = sample_layer(&file).with("attack", 10.0).with("hold", 20.0).with("decay", 100.0).with("curve", 0.0);
    let mut e = engine(one_pad(Pad::new().with_layer(layer)));
    e.note_on(0, 1.0);
    let out = left(&render(&mut e, 9600));
    for k in [0, 100, 240, 479] {
        assert!((out[k] - (k + 1) as f32 / 480.0).abs() < 1e-5, "attack {k}: {}", out[k]);
    }
    assert!(out[480..1440].iter().all(|&v| v == 1.0), "hold");
    for j in [0, 1200, 2400, 3600, 4700] {
        assert!((out[1440 + j] - (1.0 - j as f32 / 4800.0)).abs() < 1e-3, "decay {j}: {}", out[1440 + j]);
    }
    assert!(out[6240..].iter().all(|&v| v == 0.0));
    assert_eq!(e.telemetry().voices, 0);
    // An exponential curve falls faster at first: -20 dB at a third of the time.
    let layer = sample_layer(&file).with("decay", 300.0).with("curve", 1.0);
    let mut e = engine(one_pad(Pad::new().with_layer(layer)));
    e.note_on(0, 1.0);
    let out = left(&render(&mut e, 9600));
    let at = 5 + 100 * MS;
    assert!((out[at] - 0.1).abs() < 0.01, "{}", out[at]);
}

#[test]
fn pad_decay_scales_every_layer_and_shortens_layers_that_play_out() {
    let file = mono(vec![0.5; 24_000]);
    let lengths = |pad: Pad| {
        let mut e = engine(one_pad(pad));
        e.note_on(0, 1.0);
        render_out(&mut e, 96_000).len()
    };
    let fading = sample_layer(&file).with("decay", 200.0).with("hold", 0.1);
    assert!((9500..9800).contains(&lengths(Pad::new().with_layer(fading.clone()))));
    assert!((4700..5000).contains(&lengths(Pad::new().with_layer(fading.clone()).with("decay", 0.5))));
    assert!((18_000..20_000).contains(&lengths(Pad::new().with_layer(fading).with("decay", 2.0))));
    // Playing out: the whole file, or a fade over a quarter of it.
    assert!((24_000..24_100).contains(&lengths(Pad::new().with_layer(sample_layer(&file)))));
    assert!((5900..6100).contains(&lengths(Pad::new().with_layer(sample_layer(&file)).with("decay", 0.25))));
    // The trim scales it too.
    let mut e = engine(one_pad(Pad::new().with_layer(sample_layer(&file))));
    e.controls.trims[0].decay = 0.25;
    e.note_on(0, 1.0);
    assert!((5900..6100).contains(&render_out(&mut e, 96_000).len()));
}

#[test]
fn pad_decay_lengthens_or_shortens_a_drums_own_ring() {
    // Where the hit last comes within 40 dB of its peak.
    let ring = |pad_decay: f32, trim_decay: f32| {
        let pad = Pad::new().with_layer(Layer::synth(Sound::new(Model::Tom))).with("decay", pad_decay);
        let mut e = engine(one_pad(pad));
        e.controls.trims[0].decay = trim_decay;
        e.note_on(0, 1.0);
        let out = left(&render(&mut e, 4 * 48_000));
        let top = peak(&out);
        out.iter().rposition(|v| v.abs() > 0.01 * top).unwrap_or(0)
    };
    let normal = ring(1.0, 1.0);
    let longer = ring(2.0, 1.0);
    let shorter = ring(0.5, 1.0);
    assert!(longer as f64 > 1.6 * normal as f64, "{longer} for {normal}");
    assert!((shorter as f64) < 0.7 * normal as f64, "{shorter} for {normal}");
    // The bank's decay trim does the same, and the two multiply.
    assert_eq!(ring(1.0, 2.0), longer);
    assert_eq!(ring(4.0, 0.5), longer);
}

// ---- layers -------------------------------------------------------------------------------

/// A constant sample per layer, `0.1 · (layer + 1)`, played at full level whatever the velocity.
fn marked_layers(count: usize) -> (Pad, Vec<Arc<SampleData>>) {
    let files: Vec<Arc<SampleData>> = (0..count).map(|k| mono(vec![0.1 * (k + 1) as f32; 2400])).collect();
    let pad = files.iter().fold(Pad::new(), |pad, f| pad.with_layer(sample_layer(f).with("vel_level", 0.0)));
    (pad, files)
}

/// Which layers sounded in the first frame after a hit, from their marks.
fn heard(e: &mut Engine, velocity: f32) -> f32 {
    e.note_on(0, velocity);
    let v = render(e, BLOCK)[0][0];
    render_out(e, 48_000);
    v
}

#[test]
fn velocity_ranges_choose_the_layers() {
    let (mut pad, _files) = marked_layers(3);
    let ranges = [(1.0, 40.0), (41.0, 90.0), (91.0, 127.0)];
    for (layer, (lo, hi)) in pad.layers.iter_mut().zip(ranges) {
        let l = layer.take().unwrap();
        *layer = Some(l.with("vel_lo", lo).with("vel_hi", hi));
    }
    let mut e = engine(one_pad(pad.clone()));
    for (velocity, want) in [(0.01, 0.1), (40.0 / 127.0, 0.1), (41.0 / 127.0, 0.2), (0.6, 0.2), (91.0 / 127.0, 0.3), (1.0, 0.3)] {
        assert!((heard(&mut e, velocity) - want).abs() < 1e-6, "{velocity}");
    }
    // Overlapping ranges stack; a range given upside down still counts; a muted layer never plays.
    let l0 = pad.layers[0].take().unwrap();
    pad.layers[0] = Some(l0.with("vel_lo", 60.0).with("vel_hi", 30.0));
    let l2 = pad.layers[2].take().unwrap();
    pad.layers[2] = Some(Layer { mute: true, ..l2 });
    let mut e = engine(one_pad(pad));
    assert!((heard(&mut e, 50.0 / 127.0) - 0.3).abs() < 1e-6);
    assert_eq!(heard(&mut e, 1.0), 0.0);
}

#[test]
fn all_layers_stack_and_sound_like_the_sum_of_each_alone() {
    let a = mono(noise(6000, 7));
    let b = mono(sine(300.0, 0.4, 9000, SR));
    let layers = [
        sample_layer(&a).with("pan", -0.4).with("filter", 1.0).with("cutoff", 2000.0),
        sample_layer(&b).with("tune", 5.0).with("delay", 3.0).with("level", -3.0),
        Layer::synth(Sound::new(Model::Snare)).with("drive", 0.3),
    ];
    let play = |which: &[usize]| {
        let pad = which.iter().fold(Pad::new().with("level", -2.0), |p, &i| p.with_layer(layers[i].clone()));
        let mut e = engine(one_pad(pad));
        e.note_on(0, 0.8);
        render(&mut e, 24_000)
    };
    let all = play(&[0, 1, 2]);
    let alone: Vec<Vec<[f32; 2]>> = (0..3).map(|i| play(&[i])).collect();
    assert!(peak2(&alone[2]) > 0.01, "the synth layer sounds");
    for (k, frame) in all.iter().enumerate() {
        for c in 0..2 {
            let sum: f32 = alone.iter().map(|x| x[k][c]).sum();
            assert!((frame[c] - sum).abs() < 1e-5, "frame {k} side {c}: {} vs {sum}", frame[c]);
        }
    }
}

#[test]
fn round_robin_cycles_through_the_matching_layers() {
    let (pad, _files) = marked_layers(3);
    let mut e = engine(one_pad(pad.with("mode", 1.0)));
    let order: Vec<f32> = (0..7).map(|_| (heard(&mut e, 1.0) * 10.0).round()).collect();
    assert_eq!(order, [1.0, 2.0, 3.0, 1.0, 2.0, 3.0, 1.0]);
}

#[test]
fn random_never_plays_the_same_layer_twice_in_a_row_when_it_can_avoid_it() {
    let (pad, _files) = marked_layers(3);
    let mut e = engine(one_pad(pad.clone().with("mode", 2.0)));
    let picks: Vec<u32> = (0..120).map(|_| (heard(&mut e, 1.0) * 10.0).round() as u32).collect();
    assert!(picks.windows(2).all(|w| w[0] != w[1]), "{picks:?}");
    for layer in 1..=3 {
        let count = picks.iter().filter(|&&p| p == layer).count();
        assert!(count > 25, "layer {layer}: {count} of 120");
    }
    // The same choices again after a reset; one layer matching plays every time.
    e.reset();
    let again: Vec<u32> = (0..120).map(|_| (heard(&mut e, 1.0) * 10.0).round() as u32).collect();
    assert_eq!(again, picks);
    let (single, _f) = marked_layers(1);
    let mut e = engine(one_pad(single.with("mode", 2.0)));
    assert!((0..5).all(|_| (heard(&mut e, 1.0) - 0.1).abs() < 1e-6));
}

#[test]
fn a_layer_delay_starts_it_late() {
    let mut click = vec![0.0f32; 1000];
    click[0] = 1.0;
    let file = mono(click);
    let pad = Pad::new().with_layer(sample_layer(&file)).with_layer(sample_layer(&file).with("delay", 10.0));
    let mut e = engine(one_pad(pad));
    e.note_on(0, 1.0);
    let out = left(&render(&mut e, 2000));
    let hits: Vec<usize> = out.iter().enumerate().filter(|(_, &v)| v != 0.0).map(|(i, _)| i).collect();
    assert_eq!(hits, [0, 10 * MS]);
}

#[test]
fn velocity_and_the_velocity_curve_set_the_loudness() {
    let file = mono(vec![1.0; 4800]);
    let level_at = |layer: Layer, pad: Pad, velocity: f32| {
        let mut e = engine(one_pad(pad.with_layer(layer)));
        e.note_on(0, velocity);
        render(&mut e, BLOCK)[10][0]
    };
    let layer = sample_layer(&file);
    // Velocity to level 0.8 (default): the gain is velocity^1.6; at 1, velocity squared; at 0, full.
    assert!((level_at(layer.clone(), Pad::new(), 0.5) - 0.5f32.powf(1.6)).abs() < 1e-5);
    assert!((level_at(layer.clone().with("vel_level", 1.0), Pad::new(), 0.5) - 0.25).abs() < 1e-5);
    assert_eq!(level_at(layer.clone().with("vel_level", 0.0), Pad::new(), 0.1), 1.0);
    // A hard curve makes the same velocity quieter, a soft one louder.
    let plain = level_at(layer.clone(), Pad::new(), 0.5);
    let hard = level_at(layer.clone(), Pad::new().with("vel_curve", 1.0), 0.5);
    let soft = level_at(layer.clone(), Pad::new().with("vel_curve", -1.0), 0.5);
    assert!(hard < 0.5 * plain && soft > 1.5 * plain, "{hard} {plain} {soft}");
    assert_eq!(level_at(layer, Pad::new().with("vel_curve", 1.0), 1.0), 1.0);
}

// ---- tone ---------------------------------------------------------------------------------

/// 200 Hz and 5 kHz, 0.3 each.
fn two_tones() -> Arc<SampleData> {
    let low = sine(200.0, 0.3, 48_000, SR);
    let high = sine(5000.0, 0.3, 48_000, SR);
    mono(low.iter().zip(&high).map(|(a, b)| a + b).collect())
}

/// Amplitudes at 200 Hz and 5 kHz of a pad playing `layer`, from 0.1 s to 0.5 s.
fn tones(layer: Layer, pad: Pad, velocity: f32) -> [f64; 2] {
    let mut e = engine(one_pad(pad.with_layer(layer)));
    e.note_on(0, velocity);
    let out = left(&render(&mut e, 24_000));
    let x = &out[4800..24_000];
    [amplitude(x, 200.0), amplitude(x, 5000.0)]
}

#[test]
fn the_filter_shapes_the_spectrum() {
    let file = two_tones();
    let layer = sample_layer(&file).with("vel_level", 0.0).with("cutoff", 1000.0);
    let [low, high] = tones(layer.clone(), Pad::new(), 1.0);
    assert!((low - 0.3).abs() < 0.005 && (high - 0.3).abs() < 0.005, "off: {low} {high}");
    let [low, high] = tones(layer.clone().with("filter", 1.0), Pad::new(), 1.0);
    assert!(low > 0.28 && high < 0.02, "low-pass: {low} {high}");
    let [low, high] = tones(layer.clone().with("filter", 2.0), Pad::new(), 1.0);
    assert!(low < 0.02 && high > 0.28, "high-pass: {low} {high}");
    let [low, high] = tones(layer.clone().with("filter", 3.0).with("resonance", 0.6), Pad::new(), 1.0);
    assert!(low < 0.05 && high < 0.05, "band-pass: {low} {high}");
    let [_, high] = tones(layer.clone().with("filter", 3.0).with("cutoff", 5000.0).with("resonance", 0.6), Pad::new(), 1.0);
    assert!((high - 0.3).abs() < 0.01, "band-pass at the tone: {high}");
    // Velocity to tone: a soft hit is darker, with the filter or without it.
    let soft_lp = tones(layer.clone().with("filter", 1.0).with("cutoff", 8000.0).with("vel_tone", 1.0), Pad::new(), 0.3);
    let hard_lp = tones(layer.clone().with("filter", 1.0).with("cutoff", 8000.0).with("vel_tone", 1.0), Pad::new(), 1.0);
    assert!(soft_lp[1] < 0.3 * hard_lp[1], "{soft_lp:?} {hard_lp:?}");
    let soft = tones(layer.clone().with("vel_tone", 1.0), Pad::new(), 0.3);
    let hard = tones(layer.clone().with("vel_tone", 1.0), Pad::new(), 1.0);
    assert!(soft[1] < 0.3 * hard[1] && soft[0] > 0.25, "{soft:?} {hard:?}");
    assert_eq!(hard, tones(layer.clone(), Pad::new(), 1.0), "a full hit is untouched");
}

#[test]
fn the_filter_envelope_opens_the_filter_at_the_hit() {
    let file = two_tones();
    let layer = sample_layer(&file).with("filter", 1.0).with("cutoff", 300.0).with("filter_env", 5.0).with("filter_decay", 100.0);
    let mut e = engine(one_pad(Pad::new().with_layer(layer)));
    e.note_on(0, 1.0);
    let out = left(&render(&mut e, 24_000));
    let early = amplitude(&out[0..960], 5000.0);
    let late = amplitude(&out[9600..19_200], 5000.0);
    assert!(early > 0.05 && late < 0.01, "{early} {late}");
}

#[test]
fn drive_adds_harmonics_and_rounds_peaks() {
    let file = mono(sine(200.0, 0.5, 48_000, SR));
    let third = |layer: Layer, pad: Pad| {
        let mut e = engine(one_pad(pad.with_layer(layer)));
        e.note_on(0, 1.0);
        let out = left(&render(&mut e, 24_000));
        (amplitude(&out[4800..24_000], 600.0), peak(&out[4800..24_000]))
    };
    let (clean, _) = third(sample_layer(&file), Pad::new());
    let (driven, top) = third(sample_layer(&file).with("drive", 0.5), Pad::new());
    let (pad_driven, _) = third(sample_layer(&file), Pad::new().with("drive", 0.5));
    assert!(clean < 1e-4, "{clean}");
    assert!(driven > 0.02 && pad_driven > 0.02, "{driven} {pad_driven}");
    assert!(top <= 1.0);
}

// ---- pads ---------------------------------------------------------------------------------

#[test]
fn pad_level_pan_tune_and_tone_work_and_the_trims_add_to_them() {
    let file = mono(vec![0.5; 9600]);
    let first = |pad: Pad, trim: PadTrim| {
        let mut e = engine(one_pad(pad.with_layer(sample_layer(&file))));
        e.controls.trims[0] = trim;
        e.note_on(0, 1.0);
        render(&mut e, BLOCK)[10]
    };
    let none = PadTrim::default();
    let half = 0.5 * 10f32.powf(-6.0 / 20.0);
    assert!((first(Pad::new().with("level", -6.0), none)[0] - half).abs() < 1e-6);
    let [l, r] = first(Pad::new().with("pan", -1.0), none);
    assert!((l - 0.5 * std::f32::consts::SQRT_2).abs() < 1e-6 && r.abs() < 1e-6, "{l} {r}");
    assert!((first(Pad::new(), PadTrim { level: 0.5, ..none })[0] - 0.25).abs() < 1e-6);
    assert_eq!(first(Pad::new().with("pan", -1.0), PadTrim { pan: 1.0, ..none }), [0.5, 0.5]);
    let [l, r] = first(Pad::new(), PadTrim { pan: 1.0, ..none });
    assert!(l.abs() < 1e-6 && r > 0.7, "{l} {r}");

    let tone_file = mono(sine(500.0, 0.5, 48_000, SR));
    let pitch = |pad: Pad, trim: PadTrim| {
        let mut e = engine(one_pad(pad.with_layer(sample_layer(&tone_file))));
        e.controls.trims[0] = trim;
        e.note_on(0, 1.0);
        let out = left(&render(&mut e, 19_200));
        [amplitude(&out[2400..19_200], 500.0), amplitude(&out[2400..19_200], 1000.0)]
    };
    assert!(pitch(Pad::new().with("tune", 12.0), none)[1] > 0.49);
    assert!(pitch(Pad::new(), PadTrim { tune: 12.0, ..none })[1] > 0.49);
    assert!(pitch(Pad::new().with("tune", 12.0), PadTrim { tune: -12.0, ..none })[0] > 0.49);

    let file = two_tones();
    let flat = tones(sample_layer(&file), Pad::new(), 1.0);
    let bright = tones(sample_layer(&file), Pad::new().with("tone", 1.0), 1.0);
    let dark = tones(sample_layer(&file), Pad::new().with("tone", -1.0), 1.0);
    // About 8 dB between 200 Hz and 5 kHz each way.
    assert!(bright[1] / bright[0] > 2.4 * flat[1] / flat[0], "{bright:?}");
    assert!(dark[1] / dark[0] < flat[1] / flat[0] / 2.4, "{dark:?}");
}

#[test]
fn tilting_a_pad_while_it_plays_glides_in_without_a_step() {
    // Low enough to pass whole through the tilt's low side, which would start from nothing if
    // its filter started cold.
    let file = mono(sine(30.0, 0.5, 96_000, SR));
    let pad = Pad::new().with_layer(sample_layer(&file));
    // Near a peak of the sine.
    let edit = 5184;
    let play = |edited: Option<Pad>| {
        let mut e = engine(one_pad(pad.clone()));
        e.note_on(0, 1.0);
        let mut out = left(&render(&mut e, edit));
        if let Some(edited) = edited {
            drop(e.set_kit(Arc::new(one_pad(edited))));
        }
        out.extend(left(&render(&mut e, 4800)));
        out
    };
    let plain = play(None);
    let change = |edited: Pad| -> Vec<f32> { play(Some(edited)).iter().zip(&plain).map(|(a, b)| a - b).collect() };
    // At 30 Hz a tilt is a level change of 6 dB: it should glide in no rougher than one.
    for (tone, level) in [(1.0, -6.0), (-1.0, 6.0)] {
        let turned = change(pad.clone().with("level", level));
        let tilted = change(pad.clone().with("tone", tone));
        assert!(tilted[..edit + 3 * MS].iter().all(|&d| d == 0.0), "flat while the filter warms up");
        assert!(tilted[edit + 50 * MS..].iter().any(|d| d.abs() > 0.2), "then it tilts");
        // From before the edit, to take in the corner where each glide starts.
        let reference = roughness(&turned, edit - 1, turned.len());
        let rough = roughness(&tilted, edit - 1, tilted.len());
        assert!(rough < 1.1 * reference, "tone {tone}: roughness {rough}, of a level change {reference}");
    }
}

#[test]
fn a_mono_pad_cuts_its_ringing_hit_and_a_poly_pad_lets_hits_overlap() {
    let file = mono(vec![0.25; 48_000]);
    for (voices, want) in [(1.0, 0.5), (0.0, 0.25)] {
        let mut e = engine(one_pad(Pad::new().with_layer(sample_layer(&file)).with("voices", voices)));
        e.note_on(0, 1.0);
        render(&mut e, 4800);
        e.note_on(0, 1.0);
        let out = left(&render(&mut e, 4800));
        assert!((out[20 * MS] - want).abs() < 1e-6, "voices {voices}: {}", out[20 * MS]);
        assert_eq!(e.telemetry().voices, if voices == 1.0 { 2 } else { 1 });
        // The cut is a quick fade, not a click.
        let steps = out.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0f32, f32::max);
        assert!(steps < 0.01, "{steps}");
    }
}

#[test]
fn choke_groups_silence_the_pads_cut_by_the_hitting_pad() {
    let file = mono(vec![0.25; 48_000]);
    let pad = || Pad::new().with_layer(sample_layer(&file));
    let kit = Kit::new()
        .with_pad(0, pad().with("cut_by", 1.0)) // an open hat
        .with_pad(1, pad().with("cut", 1.0)) // a closed hat
        .with_pad(2, pad().with("cut_by", 2.0)) // another group
        .with_pad(3, pad().with("cut", 2.0).with("output", 2.0));
    let mut e = engine(kit);
    e.note_on(0, 1.0);
    e.note_on(2, 1.0);
    render(&mut e, 4800);
    e.note_on(1, 1.0);
    let out = render(&mut e, 4800);
    let t = e.telemetry();
    assert!(t.pads[0] == 0.0 && t.pads[1] > 0.2 && t.pads[2] > 0.2, "{:?}", &t.pads[..3]);
    assert!((out[10 * MS][0] - 0.5).abs() < 1e-6, "pads 1 and 2 remain: {}", out[10 * MS][0]);
    let steps = left(&out).windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0f32, f32::max);
    assert!(steps < 0.01, "a fade, not a click: {steps}");
    // Pad 1 cutting group 1 does not cut itself (it is not cut by group 1).
    e.note_on(1, 1.0);
    render(&mut e, 4800);
    assert_eq!(e.telemetry().voices, 3);
    // A pad on another output cuts too.
    e.note_on(3, 1.0);
    render(&mut e, 4800);
    assert_eq!(e.telemetry().pads[2], 0.0);
}

#[test]
fn the_factory_closed_and_pedal_hats_cut_the_open_hat() {
    use crate::kits::factory_pads::{CLOSED_HAT, OPEN_HAT, PEDAL_HAT};
    for closer in [CLOSED_HAT, PEDAL_HAT] {
        let mut e = engine(factory_kit());
        e.note_on(OPEN_HAT, 1.0);
        render(&mut e, 4800);
        assert!(e.telemetry().pads[OPEN_HAT] > 0.0);
        e.note_on(closer, 1.0);
        render(&mut e, 10 * MS);
        assert_eq!(e.telemetry().pads[OPEN_HAT], 0.0, "{closer}");
        assert!(e.voices.iter().all(|v| !v.active || v.pad != OPEN_HAT));
    }
}

#[test]
fn a_link_hits_the_linked_pad_too_and_a_link_loop_does_not_hang() {
    let file = mono(vec![0.25; 4800]);
    let pad = || Pad::new().with_layer(sample_layer(&file));
    let kit = Kit::new()
        .with_pad(0, pad().with("link", 6.0)) // pad 5
        .with_pad(5, pad().with("link", 1.0)) // back to pad 0: one level only
        .with_pad(7, pad().with("link", 8.0)) // itself
        .with_pad(9, pad());
    let mut e = engine(kit);
    e.note_on(0, 1.0);
    render(&mut e, BLOCK);
    let t = e.telemetry();
    assert!(t.pads[0] > 0.0 && t.pads[5] > 0.0 && t.voices == 2, "{}", t.voices);
    render_out(&mut e, 9600);
    e.note_on(5, 1.0);
    render(&mut e, BLOCK);
    assert_eq!(e.telemetry().voices, 2);
    render_out(&mut e, 9600);
    e.note_on(7, 1.0);
    render(&mut e, BLOCK);
    assert_eq!(e.telemetry().voices, 1);
    render_out(&mut e, 9600);
    e.note_on(9, 1.0);
    render(&mut e, BLOCK);
    assert_eq!(e.telemetry().voices, 1);
}

#[test]
fn a_pad_on_output_3_plays_raw_on_bus_2_only() {
    let data = noise(4800, 8);
    let file = mono(data.clone());
    let mut e = engine(one_pad(Pad::new().with_layer(sample_layer(&file)).with("output", 3.0).with("send", 1.0)));
    e.controls = Controls { room: 1.0, glue: 1.0, clip: 1.0, volume: 0.5, ..Controls::default() };
    e.note_on(0, 1.0);
    let buses = render_all(&mut e, 9600, BLOCK);
    assert_eq!(left(&buses[2][..4800]), data);
    assert_eq!(right(&buses[2][..4800]), data);
    for (b, bus) in buses.iter().enumerate() {
        if b != 2 {
            assert!(bus.iter().all(|f| *f == [0.0; 2]), "bus {b}");
        }
    }
    assert!(e.room.idle(), "pads on other outputs do not feed the room");
}

// ---- main bus -----------------------------------------------------------------------------

#[test]
fn the_room_is_heard_on_the_main_bus_and_rings_for_about_its_decay() {
    let burst: Vec<f32> = noise(2400, 9);
    let file = mono(burst);
    let pad = Pad::new().with_layer(sample_layer(&file)).with("send", 1.0);
    for decay in [0.5f32, 1.5] {
        let mut e = engine(one_pad(pad.clone()));
        e.controls.room = 1.0;
        e.controls.room_decay = decay;
        e.note_on(0, 1.0);
        let mut out = Vec::new();
        while out.len() < (10.0 * SR) as usize {
            out.extend(left(&render(&mut e, BLOCK)));
            if !e.bus_active(0) {
                break;
            }
        }
        let tail = &out[2400..];
        let top = rms(&tail[..2400]);
        // Where the tail's 10 ms level falls 60 dB below its start.
        let gone = (0..tail.len() / 480).position(|k| rms(&tail[k * 480..(k + 1) * 480]) < top * 1e-3).unwrap() * 480;
        let seconds = gone as f64 / SR;
        assert!((seconds / f64::from(decay) - 1.0).abs() < 0.35, "decay {decay}: {seconds}");
        assert!((out.len() as f64 / SR) < 2.5 * f64::from(decay) + 0.5, "decay {decay} ends after {}", out.len());
        assert!(e.room.idle());
        assert!(render(&mut e, 1000).iter().all(|f| *f == [0.0; 2]));
    }
    // Without the room, the burst and nothing else.
    let mut e = engine(one_pad(pad));
    e.note_on(0, 1.0);
    let out = render(&mut e, 4800);
    assert!(out[2400..].iter().all(|f| *f == [0.0; 2]));
}

#[test]
fn glue_turns_a_loud_hit_down_and_reports_it_while_no_glue_or_clip_is_transparent() {
    let data = sine(150.0, 0.9, 24_000, SR);
    let file = mono(data.clone());
    let mut e = engine(one_pad(Pad::new().with_layer(sample_layer(&file))));
    e.controls.glue = 1.0;
    e.note_on(0, 1.0);
    let mut most = 0.0f32;
    let mut out = Vec::new();
    for _ in 0..(12_000 / BLOCK) {
        out.extend(left(&render(&mut e, BLOCK)));
        most = most.max(e.telemetry().glue_reduction);
    }
    assert!(most > 6.0, "{most}");
    assert!(peak(&out[4800..]) < 0.6, "{}", peak(&out[4800..]));
    // Nothing but the file without them.
    let mut e = engine(one_pad(Pad::new().with_layer(sample_layer(&file))));
    e.controls.glue = 0.0;
    e.controls.clip = 0.0;
    e.note_on(0, 1.0);
    assert_eq!(left(&render(&mut e, 24_000)), data);
    assert_eq!(e.telemetry().glue_reduction, 0.0);
}

#[test]
fn clip_holds_the_main_output_to_full_scale_and_leaves_quiet_parts_alone() {
    let file = mono(sine(150.0, 2.0, 24_000, SR));
    let mut e = engine(one_pad(Pad::new().with_layer(sample_layer(&file))));
    e.controls.clip = 1.0;
    e.note_on(0, 1.0);
    let out = render(&mut e, 24_000);
    assert!(peak2(&out) <= 1.0 && peak2(&out) > 0.95, "{}", peak2(&out));
    let quiet = sine(150.0, 0.1, 4800, SR);
    let mut e = engine(one_pad(Pad::new().with_layer(sample_layer(&mono(quiet.clone())))));
    e.controls.clip = 0.3;
    e.note_on(0, 1.0);
    let gain = 10f32.powf(0.3 * 15.0 / 20.0);
    let out = left(&render(&mut e, 4800));
    for (o, q) in out.iter().zip(&quiet) {
        assert!((o - q * gain).abs() < 1e-6);
    }
}

#[test]
fn volume_scales_the_main_output_without_steps() {
    let file = mono(vec![0.5; 48_000]);
    // It glides from the last volume (5 ms time constant), whatever the block size, then holds.
    let glide = 3600;
    for block in [BLOCK, 7, 500] {
        let mut e = engine(one_pad(Pad::new().with_layer(sample_layer(&file))));
        e.controls.volume = 0.5;
        e.note_on(0, 1.0);
        let out = left(&render_all(&mut e, 4800, block).swap_remove(0));
        let bad = out[..glide].windows(2).position(|w| w[1] > w[0]);
        assert!(bad.is_none(), "block {block}: {bad:?} {:?}", bad.map(|k| &out[k.saturating_sub(2)..k + 3]));
        assert!(out[..48].iter().all(|&v| v > 0.3), "block {block}: not a jump");
        assert!(out[glide..].iter().all(|&v| v == 0.25), "block {block}");
        e.controls.volume = 2.0;
        let out = left(&render_all(&mut e, 4800, block).swap_remove(0));
        assert!(out.windows(2).all(|w| w[1] >= w[0]) && out[..48].iter().all(|&v| v < 0.5) && out[glide..].iter().all(|&v| v == 1.0));
    }
}

// ---- humanize -----------------------------------------------------------------------------

/// A short pattern with room and glue: the main bus. The factory kit and a sample pad, or (with
/// `synth` false) sample pads only.
fn performance(humanize: f32, block: usize, synth: bool) -> Vec<[f32; 2]> {
    let c = Controls::default();
    performance_with(humanize, block, synth, Controls { glue: 0.3, ..c })
}

/// [`performance`] with other controls.
fn performance_with(humanize: f32, block: usize, synth: bool, controls: Controls) -> Vec<[f32; 2]> {
    let mut kit = if synth { factory_kit() } else { Kit::new() };
    if !synth {
        let hit = |seed: u64, frames: usize| mono(noise(frames, seed));
        for (p, file) in [(0, hit(20, 9000)), (2, hit(21, 6000)), (6, hit(22, 1500)), (8, hit(23, 1200)), (10, hit(24, 12_000)), (13, hit(25, 40_000))] {
            let layer = sample_layer(&file).with("filter", 1.0).with("cutoff", 3000.0).with("filter_env", 2.0).with("decay", 300.0);
            kit.pads[p] = Pad::new().with_layer(layer).with_layer(sample_layer(&file).with("tune", -5.0).with("drive", 0.4));
        }
        kit.pads[10] = kit.pads[10].clone().with("cut_by", 1.0);
        kit.pads[6] = kit.pads[6].clone().with("cut", 1.0).with("tone", 0.5);
    }
    kit.pads[16] = Pad::new().with_layer(sample_layer(&mono(noise(3000, 10))).with("tune", 3.0));
    let mut e = Engine::new(SR, MAX_BLOCK);
    drop(e.set_kit(Arc::new(kit)));
    e.controls = Controls { humanize, ..controls };
    let mut out = Vec::new();
    for (step, pads) in [&[0usize, 6][..], &[6], &[2, 6, 16], &[6], &[0, 10], &[16], &[2, 8], &[13]].iter().enumerate() {
        for &p in *pads {
            e.note_on(p, 0.4 + 0.07 * step as f32);
        }
        out.extend(render_all(&mut e, 8000, block).swap_remove(0));
    }
    out.extend(render_all(&mut e, 48_000, block).swap_remove(0));
    out
}

#[test]
fn humanize_zero_repeats_bit_for_bit_and_hits_repeat_exactly() {
    let a = performance(0.0, BLOCK, true);
    assert_eq!(a, performance(0.0, BLOCK, true));
    // Hit after hit, the same sound.
    let file = mono(noise(4000, 11));
    let mut e = engine(Kit::new().with_pad(0, factory_kit().pads[2].clone()).with_pad(1, Pad::new().with_layer(sample_layer(&file))));
    let hit = |e: &mut Engine| {
        e.note_on(0, 0.7);
        e.note_on(1, 0.7);
        render_out(e, 96_000)
    };
    let first = hit(&mut e);
    assert_eq!(first, hit(&mut e));
}

#[test]
fn the_output_does_not_depend_on_the_block_size() {
    // Everything here is stepped per frame or on a grid counted from each voice's (or the
    // room's) start; synthesized drums are rendered in chunks on that grid too. So the output
    // is the same in any block size, with the room on or off (when off, the main bus goes
    // unwritten between hits and the glue, clipper and volume glide rest through the silence).
    let worst = |x: &[[f32; 2]], y: &[[f32; 2]]| {
        assert_eq!(x.len(), y.len());
        x.iter().zip(y).map(|(p, q)| (p[0] - q[0]).abs().max((p[1] - q[1]).abs())).fold(0.0f32, f32::max)
    };
    let c = Controls::default();
    let mixes = [
        Controls { glue: 0.3, ..c },
        Controls { room: 0.0, glue: 1.0, ..c },
        Controls { room: 0.0, glue: 1.0, clip: 0.4, volume: 0.6, ..c },
        Controls { room: 0.6, room_size: 0.9, room_decay: 3.0, glue: 1.0, clip: 0.6, ..c },
    ];
    for (m, mix) in mixes.iter().enumerate() {
        for synth in [false, true] {
            let a = performance_with(0.0, BLOCK, synth, *mix);
            assert!(peak2(&a) > 0.1);
            for block in [MAX_BLOCK, 500, 37, 1] {
                let w = worst(&a, &performance_with(0.0, block, synth, *mix));
                assert_eq!(w, 0.0, "mix {m}, synth {synth}, block {block}");
            }
        }
    }
}

#[test]
fn humanize_varies_each_hit_within_its_bounds() {
    let file = mono(vec![0.5; 4800]);
    let mut e = engine(one_pad(Pad::new().with_layer(sample_layer(&file))));
    e.controls.humanize = 1.0;
    let mut onsets = Vec::new();
    let mut levels = Vec::new();
    for _ in 0..60 {
        e.note_on(0, 1.0);
        let out = left(&render_out(&mut e, 9600));
        let at = onset(&out, 0.0).unwrap();
        onsets.push(at);
        levels.push(out[at + 1000]);
    }
    let lo = 0.5 * 10f32.powf(-1.5 / 20.0) - 0.002;
    let hi = 0.5 * 10f32.powf(1.5 / 20.0) + 0.002;
    assert!(levels.iter().all(|l| (lo..=hi).contains(l)), "{levels:?}");
    assert!(onsets.iter().all(|&o| o <= 3 * MS + 1), "{onsets:?}");
    let distinct = |x: &[f32]| {
        let mut v = x.to_vec();
        v.sort_by(f32::total_cmp);
        v.dedup();
        v.len()
    };
    assert!(distinct(&levels) > 40);
    assert!(onsets.iter().filter(|&&o| o > 0).count() > 15, "some hits are late");
    // The whole performance differs, but not by much.
    let a = performance(0.0, BLOCK, true);
    let b = performance(0.5, BLOCK, true);
    assert_ne!(a, b);
    assert!(peak2(&b) < 1.5 * peak2(&a));
}

// ---- live edits ---------------------------------------------------------------------------

#[test]
fn a_kit_swap_while_a_voice_sounds_does_not_click_and_an_edit_reaches_it() {
    let file = mono(sine(200.0, 0.5, 96_000, SR));
    let layer = sample_layer(&file);
    let kit = one_pad(Pad::new().with_layer(layer.clone()));
    let mut e = engine(kit.clone());
    e.note_on(0, 1.0);
    let mut out = left(&render(&mut e, 4800));
    // Turn the layer down 12 dB while it plays.
    let quieter = Arc::new(one_pad(Pad::new().with_layer(layer.clone().with("level", -12.0))));
    let old = e.set_kit(quieter);
    assert!(old.is_some());
    out.extend(left(&render(&mut e, 9600)));
    let slope = 0.5 * TAU * 200.0 / SR;
    let steps = out.windows(2).map(|w| (w[1] - w[0]).abs() as f64).fold(0.0, f64::max);
    assert!(steps < slope * 1.05, "{steps} vs {slope}");
    assert!((peak(&out[9600..14_400]) - 0.5 * 10f32.powf(-0.6)).abs() < 0.005, "{}", peak(&out[9600..14_400]));
    // A pad edit reaches it too.
    drop(e.set_kit(Arc::new(one_pad(Pad::new().with_layer(layer.clone().with("level", -12.0)).with("pan", 1.0)))));
    let after = render(&mut e, 4800);
    assert!(peak(&left(&after[2400..])) < 1e-4);

    // Another file in the slot: the voice plays out what it had, as it was.
    let mut e = engine(kit.clone());
    e.note_on(0, 1.0);
    render(&mut e, 4800);
    let other = mono(vec![0.0; 10]);
    drop(e.set_kit(Arc::new(one_pad(Pad::new().with_layer(sample_layer(&other).with("level", -40.0))))));
    let out = left(&render(&mut e, 4800));
    assert!((peak(&out) - 0.5).abs() < 0.01);
    // A muted slot fades out.
    let mut e = engine(kit);
    e.note_on(0, 1.0);
    render(&mut e, 4800);
    let mut muted = layer;
    muted.mute = true;
    drop(e.set_kit(Arc::new(one_pad(Pad::new().with_layer(muted)))));
    let out = left(&render(&mut e, 10 * MS));
    assert_eq!(e.telemetry().voices, 0);
    assert!(out.windows(2).all(|w| (w[1] - w[0]).abs() < 0.02));
    e.note_on(0, 1.0);
    drop(e.set_kit(Arc::new(Kit::new())));
    render(&mut e, 4800);
    assert_eq!(e.telemetry().voices, 0, "a muted layer never started");
}

#[test]
fn a_synth_voice_takes_layer_edits_while_it_rings() {
    let kit = |level: f32| Arc::new(Kit::new().with_pad(0, Pad::new().with_layer(Layer::synth(Sound::new(Model::Cymbal)).with("level", level))));
    let mut e = engine(Kit::new());
    drop(e.set_kit(kit(0.0)));
    e.note_on(0, 1.0);
    render(&mut e, 4800);
    let before = rms(&left(&render(&mut e, 4800)));
    drop(e.set_kit(kit(-60.0)));
    render(&mut e, 4800);
    let after = rms(&left(&render(&mut e, 4800)));
    assert!(before > 1e-3 && after < before * 0.01, "{before} {after}");
}

// ---- voices -------------------------------------------------------------------------------

#[test]
fn two_hundred_hits_at_once_steal_voices_without_going_over() {
    let file = mono(vec![0.01; 48_000]);
    let quiet = mono(vec![0.001; 48_000]);
    let mut kit = Kit::new();
    for p in 0..PADS {
        let f = if p == 63 { &quiet } else { &file };
        kit.pads[p] = Pad::new().with_layer(sample_layer(f)).with_layer(sample_layer(f).with("delay", 1.0));
    }
    let mut e = engine(kit);
    e.note_on(63, 1.0);
    render(&mut e, BLOCK);
    for k in 0..200 {
        e.note_on(k % 63, 1.0);
    }
    let out = render(&mut e, BLOCK);
    assert!(e.telemetry().voices <= POOL);
    let out2 = render(&mut e, 10 * MS);
    assert!(e.telemetry().voices <= VOICES, "{}", e.telemetry().voices);
    assert!(e.voices.iter().all(|v| !v.active || v.pad != 63), "the quietest was stolen first");
    assert!(peak2(&out).max(peak2(&out2)) <= 0.01 * (VOICES + SPARE) as f32);
    // Every pad mask names only its own sounding voices.
    for (p, state) in e.pads.iter().enumerate() {
        for k in 0..POOL {
            if state.voices & 1 << k != 0 {
                assert!(e.voices[k].pad == p, "slot {k} in pad {p}'s mask");
            }
        }
    }
    render_out(&mut e, 96_000);
    assert_eq!(e.telemetry().voices, 0);
}

#[test]
fn all_off_fades_everything_quickly_and_reset_silences_at_once() {
    let file = mono(vec![0.25; 96_000]);
    let kit = one_pad(Pad::new().with_layer(sample_layer(&file))).with_pad(1, factory_kit().pads[13].clone());
    let mut e = engine(kit.clone());
    e.note_on(0, 1.0);
    render(&mut e, 4800);
    e.all_off();
    let out = left(&render(&mut e, 20 * MS));
    assert_eq!(e.telemetry().voices, 0);
    assert!(out.windows(2).all(|w| (w[1] - w[0]).abs() < 0.003), "a fade, not a click");
    assert!(out[10 * MS..].iter().all(|&v| v == 0.0));
    let mut e = engine(kit);
    e.controls.room = 0.5;
    e.note_on(0, 1.0);
    e.note_on(1, 1.0);
    render(&mut e, 4800);
    e.all_off();
    render(&mut e, 20 * MS);
    assert_eq!(e.telemetry().voices, 0);
    assert!(e.bus_active(0), "the room rings on");
    e.note_on(0, 1.0);
    render(&mut e, BLOCK);
    e.reset();
    assert_eq!(e.telemetry(), Telemetry::default());
    assert!(render(&mut e, BLOCK).iter().all(|f| *f == [0.0; 2]));
    assert!(!e.bus_active(0) && e.room.idle());
}

#[test]
fn choking_a_pad_stops_it_and_its_link_quickly_and_leaves_the_others() {
    let file = mono(vec![0.25; 96_000]);
    let kit = one_pad(Pad::new().with_layer(sample_layer(&file)).with("link", 3.0))
        .with_pad(2, Pad::new().with_layer(sample_layer(&file)))
        .with_pad(1, Pad::new().with_layer(sample_layer(&file)));
    let mut e = engine(kit);
    e.controls.room = 0.0;
    e.note_on(0, 1.0);
    e.note_on(1, 1.0);
    render(&mut e, 4800);
    assert_eq!(e.telemetry().voices, 3);
    e.choke_pad(0);
    let out = left(&render(&mut e, 20 * MS));
    assert_eq!(e.telemetry().voices, 1, "pad 2 plays on; pad 1 and its link stop");
    assert!(out.windows(2).all(|w| (w[1] - w[0]).abs() < 0.01), "a fade, not a click");
    let tail = out[15 * MS];
    assert!(tail > 0.1, "the other pad is still heard: {tail}");
    e.choke_pad(PADS);
    e.choke_pad(usize::MAX);
}

#[test]
fn audition_plays_a_file_and_stops_without_a_click() {
    let data = noise(9600, 12);
    let file = mono(data.clone());
    let mut e = engine(Kit::new());
    assert!(e.audition(Some(file.clone())).is_none());
    let out = render(&mut e, 4800);
    assert_eq!(left(&out), data[..4800]);
    assert_eq!(right(&out), data[..4800]);
    let back = e.audition(None).expect("the file comes back");
    assert!(Arc::ptr_eq(&back, &file));
    let out = left(&render(&mut e, 4800));
    for (k, v) in out.iter().enumerate().take(5 * MS) {
        assert!(v.abs() <= data[4800 + k].abs());
    }
    assert!(out[5 * MS..].iter().all(|&v| v == 0.0));
    render(&mut e, BLOCK);
    assert!(!e.bus_active(0));
    // To its end, at its own pitch, and then the engine lets go of it.
    let slow = Arc::new(SampleData::new(vec![vec![0.5; 2400]], 24_000.0));
    drop(e.audition(Some(slow.clone())));
    let out = left(&render(&mut e, 9600));
    assert!(out[100..4700].iter().all(|v| (v - 0.5).abs() < 0.01));
    assert!(out[4900..].iter().all(|&v| v == 0.0));
    assert!(e.audition(None).is_none());
    assert_eq!(Arc::strong_count(&slow), 1);
    drop(back);
    assert_eq!(Arc::strong_count(&file), 1);
}

#[test]
fn voices_hold_their_sample_and_let_go_of_it_when_they_end() {
    let file = mono(vec![0.25; 4800]);
    let mut e = engine(one_pad(Pad::new().with_layer(sample_layer(&file))));
    e.note_on(0, 1.0);
    render(&mut e, BLOCK);
    let held = Arc::strong_count(&file);
    drop(e.set_kit(Arc::new(Kit::new())));
    // The kit is gone; the voice still plays from its own reference.
    let out = left(&render(&mut e, BLOCK));
    assert!(out.iter().all(|&v| v == 0.25));
    assert_eq!(Arc::strong_count(&file), held - 1);
    render_out(&mut e, 9600);
    assert_eq!(Arc::strong_count(&file), 1);
    // A layer whose file is still loading is silent.
    let mut e = engine(one_pad(Pad::new().with_layer(Layer::default())));
    e.note_on(0, 1.0);
    assert!(render(&mut e, BLOCK).iter().all(|f| *f == [0.0; 2]));
    assert_eq!(e.telemetry().voices, 0);
}

#[test]
fn hits_last_as_long_at_other_sample_rates() {
    for sr in [44_100.0, 96_000.0] {
        let mut e = Engine::new(sr, MAX_BLOCK);
        e.controls = dry();
        let file = Arc::new(SampleData::new(vec![vec![0.5; 48_000]], SR));
        drop(e.set_kit(Arc::new(one_pad(Pad::new().with_layer(sample_layer(&file).with("decay", 200.0))))));
        e.note_on(0, 1.0);
        let mut frames = 0;
        while e.telemetry().voices > 0 || frames == 0 {
            e.process(BLOCK);
            frames += BLOCK;
        }
        let seconds = frames as f64 / sr;
        assert!((seconds - 0.2).abs() < 0.005, "{sr}: {seconds}");
    }
}

// ---- robustness ---------------------------------------------------------------------------

#[test]
fn random_kits_notes_controls_and_block_sizes_stay_finite_and_bounded() {
    let mut r = crate::tools::Rng::new(99);
    let files: Vec<Arc<SampleData>> = vec![
        mono(noise(3000, 13)),
        Arc::new(SampleData::new(vec![noise(5000, 14), noise(5000, 15)], 44_100.0)),
        Arc::new(SampleData::new(vec![sine(80.0, 1.0, 20_000, 22_050.0)], 22_050.0)),
        mono(vec![]),
        mono(vec![1.0; 7]),
    ];
    let wild = |r: &mut crate::tools::Rng, min: f32, max: f32| match r.below(12) {
        0 => f32::NAN,
        1 => f32::INFINITY,
        2 => -1e9,
        3 => min,
        4 => max,
        _ => min + (max - min) * (0.5 + 0.5 * r.bipolar()),
    };
    let random_kit = |r: &mut crate::tools::Rng| {
        let mut kit = Kit::new();
        for p in 0..PADS {
            if r.below(3) == 0 {
                continue;
            }
            let mut pad = Pad::new();
            for (i, spec) in PAD_SPECS.iter().enumerate() {
                pad.values[i] = wild(r, spec.min, spec.max);
            }
            for slot in 0..LAYERS {
                if r.below(2) == 0 {
                    continue;
                }
                let source = if r.below(3) == 0 {
                    let model = Model::ALL[r.below(Model::ALL.len())];
                    let mut sound = Sound::new(model);
                    for (i, spec) in model.specs().iter().enumerate() {
                        sound.values[i] = wild(r, spec.min, spec.max);
                    }
                    Source::Synth(sound)
                } else {
                    let file = files[r.below(files.len())].clone();
                    let end = if r.below(2) == 0 { u32::MAX } else { r.next_u32() % 8000 };
                    Source::slice(Some(file), r.next_u32() % 6000, end)
                };
                let mut layer = Layer::new(source);
                for (i, spec) in LAYER_SPECS.iter().enumerate() {
                    layer.values[i] = wild(r, spec.min, spec.max);
                }
                layer.mute = r.below(8) == 0;
                pad.layers[slot] = Some(layer);
            }
            kit.pads[p] = pad;
        }
        Arc::new(kit)
    };
    assert_eq!(LAYER_SPECS.len(), LAYER_PARAMS);
    crate::tools::NON_FINITE.with(|n| n.set(0));
    for round in 0..3 {
        let mut e = Engine::new([44_100.0, 48_000.0, 96_000.0][round], 300);
        drop(e.set_kit(random_kit(&mut r)));
        for _ in 0..400 {
            match r.below(10) {
                0..=3 => e.note_on(r.below(PADS + 2), wild(&mut r, 0.0, 1.0)),
                4 => e.note_off(r.below(PADS + 2)),
                5 => {
                    let c = &mut e.controls;
                    c.volume = wild(&mut r, 0.0, 4.0);
                    c.room = wild(&mut r, 0.0, 1.0);
                    c.room_size = wild(&mut r, 0.0, 1.0);
                    c.room_decay = wild(&mut r, 0.1, 4.0);
                    c.room_damp = wild(&mut r, 0.0, 1.0);
                    c.glue = wild(&mut r, 0.0, 1.0);
                    c.clip = wild(&mut r, 0.0, 1.0);
                    c.humanize = wild(&mut r, 0.0, 1.0);
                    let t = &mut c.trims[r.below(BANK_PADS)];
                    *t = PadTrim { level: wild(&mut r, 0.0, 4.0), pan: wild(&mut r, -1.0, 1.0), tune: wild(&mut r, -24.0, 24.0), decay: wild(&mut r, 0.1, 4.0), output: r.below(20) as u8 };
                    c.macros[r.below(MACROS)] = wild(&mut r, -1.0, 1.0);
                }
                6 => {
                    if r.below(4) == 0 {
                        drop(e.set_kit(random_kit(&mut r)));
                    }
                }
                7 => {
                    if r.below(4) == 0 {
                        drop(e.audition(Some(files[r.below(files.len())].clone())));
                    } else if r.below(8) == 0 {
                        e.all_off();
                    } else if r.below(20) == 0 {
                        e.reset();
                    }
                }
                _ => {}
            }
            let frames = r.below(320);
            e.process(frames);
            for b in 0..OUTPUTS {
                let (l, rr) = e.bus(b);
                assert!(l.iter().chain(rr).all(|v| v.is_finite() && v.abs() <= 16.0), "round {round} bus {b}");
            }
            let t = e.telemetry();
            assert!(t.pads.iter().all(|p| (0.0..=1.0).contains(p)) && t.voices <= POOL && t.glue_reduction.is_finite());
        }
    }
    // The guards on the way to the output never had to replace a non-finite value.
    assert_eq!(crate::tools::NON_FINITE.with(|n| n.get()), 0);
}

// ---- review fixes ---------------------------------------------------------------------------

/// Largest second difference of `x[from..to]`: a smooth signal's is small, a gap or step's large.
fn roughness(x: &[f32], from: usize, to: usize) -> f32 {
    (from.max(1)..to.min(x.len() - 1)).map(|k| (x[k + 1] - 2.0 * x[k] + x[k - 1]).abs()).fold(0.0, f32::max)
}

#[test]
fn a_resonant_filter_rings_on_without_a_gap_where_the_envelope_ends() {
    let tone = mono(sine(1000.0, 0.5, 48_000, SR));
    let layer = sample_layer(&tone)
        .with("filter", 1.0)
        .with("cutoff", 1000.0)
        .with("resonance", 1.0)
        .with("decay", 20.0)
        .with("curve", 0.0);
    let mut e = engine(one_pad(Pad::new().with_layer(layer)));
    e.note_on(0, 1.0);
    let out = left(&render(&mut e, 2560));
    // Hold (0.1 ms, 5 frames) and decay (20 ms) end here; the filter rings on from that frame.
    let end = 5 + 960;
    let before = roughness(&out, end - 200, end - 5);
    let around = roughness(&out, end - 3, end + 4);
    assert!(around < 2.0 * before + 1e-3, "before {before}, around the end {around}");
    assert!(out[end..end + 20].iter().any(|v| v.abs() > 1e-3), "it rings on");
}

#[test]
fn a_decay_change_while_a_voice_fades_never_brings_it_back_up() {
    let file = mono(vec![0.5; 96_000]);
    // A layer that plays out, shortened by the trim, which then goes back past 1; and a decaying
    // layer edited to play out.
    for kit_edit in [false, true] {
        let layer = sample_layer(&file).with("decay", if kit_edit { 400.0 } else { 10_000.0 });
        let mut e = engine(one_pad(Pad::new().with_layer(layer.clone())));
        if !kit_edit {
            e.controls.trims[0].decay = 0.25;
        }
        e.note_on(0, 1.0);
        let mut out = left(&render(&mut e, 4800));
        assert!(out[4799] < 0.5, "it decays");
        if kit_edit {
            drop(e.set_kit(Arc::new(one_pad(Pad::new().with_layer(layer.with("decay", 10_000.0))))));
        } else {
            e.controls.trims[0].decay = 1.5;
        }
        out.extend(left(&render(&mut e, 4800)));
        let rise = out.windows(2).map(|w| w[1] - w[0]).fold(0.0f32, f32::max);
        assert!(rise <= 1e-6, "kit edit {kit_edit}: rises by {rise}");
        assert!(out[9599] < out[4799], "kit edit {kit_edit}: it decays on");
    }
}

#[test]
fn glue_turned_off_in_silence_leaves_no_make_up_behind() {
    let file = mono(sine(120.0, 0.5, 2400, SR));
    let pad = || one_pad(Pad::new().with_layer(sample_layer(&file)));
    let mut e = engine(pad());
    e.controls.glue = 1.0;
    e.note_on(0, 1.0);
    render(&mut e, 4800);
    // Silence (nothing written to the main bus: the room is off), then the glue goes off and
    // its reduction lets go.
    render(&mut e, 2400);
    e.controls.glue = 0.0;
    render(&mut e, 4 * 48_000);
    e.note_on(0, 1.0);
    let glued = render(&mut e, 4800);
    let mut d = engine(pad());
    d.note_on(0, 1.0);
    assert_eq!(glued, render(&mut d, 4800));
}

#[test]
fn a_pad_linked_to_a_pad_of_its_own_choke_group_sounds_with_it() {
    let file = mono(vec![0.25; 48_000]);
    let hat = || Pad::new().with_layer(sample_layer(&file)).with("cut", 1.0).with("cut_by", 1.0);
    let kit = Kit::new().with_pad(0, hat().with("link", 17.0)).with_pad(16, hat());
    let mut e = engine(kit);
    e.note_on(0, 1.0);
    let out = render(&mut e, 4800);
    assert_eq!(e.telemetry().voices, 2);
    assert!((left(&out)[4799] - 0.5).abs() < 1e-6, "{}", left(&out)[4799]);
    // A later hit still cuts both.
    e.note_on(16, 1.0);
    render(&mut e, 4800);
    assert_eq!(e.telemetry().voices, 1);
}

#[test]
fn humanize_delays_every_hit_by_zero_to_three_ms_and_never_brings_one_early() {
    // Short DC blips, so the first non-zero frame is the onset.
    let blip = mono(vec![0.5; 100]);
    let kit = Kit::new()
        .with_pad(0, Pad::new().with_layer(sample_layer(&blip)))
        .with_pad(1, Pad::new().with_layer(sample_layer(&blip).with("delay", 10.0)));
    let mut e = engine(kit);
    e.controls.humanize = 1.0;
    for (pad, delay) in [(0, 0), (1, 10 * MS)] {
        let mut onsets = Vec::new();
        for _ in 0..60 {
            e.note_on(pad, 1.0);
            let out = left(&render(&mut e, 1600));
            onsets.push(out.iter().position(|&v| v != 0.0).expect("it plays") - delay);
        }
        assert!(onsets.iter().all(|&o| o <= 3 * MS), "pad {pad}: {onsets:?}");
        let on_time = onsets.iter().filter(|&&o| o == 0).count();
        assert!(on_time <= 3, "pad {pad}: {on_time} of 60 exactly on time");
        let mean = onsets.iter().sum::<usize>() as f64 / onsets.len() as f64;
        assert!((mean / (1.5 * MS as f64) - 1.0).abs() < 0.3, "pad {pad}: mean {mean}");
    }
}

#[test]
fn a_layer_whose_sample_is_not_loaded_steals_no_voice() {
    let dc = mono(vec![0.01; 48_000]);
    let mut kit = Kit::new();
    for p in 0..63 {
        kit.pads[p] = Pad::new().with_layer(sample_layer(&dc));
    }
    kit.pads[63] = Pad::new().with_layer(Layer::new(Source::file(None)));
    let mut e = engine(kit);
    for p in 0..63 {
        e.note_on(p, 1.0);
    }
    e.note_on(0, 1.0);
    render(&mut e, 64);
    e.note_on(63, 1.0);
    let out = left(&render(&mut e, 1000));
    assert_eq!(e.telemetry().voices, VOICES);
    assert!((out[999] - 0.64).abs() < 1e-4, "{}", out[999]);
}

#[test]
fn a_played_drum_keeps_six_hits_ringing_and_a_synthesized_one_all_of_them() {
    let ring = |sound: Sound| {
        let mut e = engine(one_pad(Pad::new().with_layer(Layer::synth(sound))));
        for _ in 0..12 {
            e.note_on(0, 0.8);
            render(&mut e, 2400);
        }
        // What fades is gone after a quarter of a second.
        render(&mut e, 14_400);
        e.telemetry().voices
    };
    let long = |m: Model| Sound::new(m).with("decay", 60.0);
    assert_eq!(ring(long(Model::PlayedCymbal)), 6);
    assert_eq!(ring(long(Model::Cymbal)), 12);
}

#[test]
fn grit_does_nothing_at_zero_and_what_the_tape_holds_back_is_heard() {
    let play = |grit: f32, block: usize| {
        let mut e = Engine::new(SR, MAX_BLOCK);
        e.controls = Controls { grit, ..dry() };
        e.note_on(0, 1.0);
        e.note_on(6, 0.6);
        render_all(&mut e, 48_000, block).swap_remove(0)
    };
    let (none, some) = (play(0.0, 256), play(0.6, 256));
    assert!(none != some);
    for (grit, all) in [(0.0, &none), (0.6, &some)] {
        let cut = play(grit, 31);
        let off = cut.iter().zip(all).position(|(a, b)| a != b);
        assert_eq!(off, None, "with {grit} the blocks matter");
    }
    let peak = |x: &[[f32; 2]]| x.iter().flatten().fold(0.0f32, |m, v| m.max(v.abs()));
    assert!(peak(&some) < 1.3 * peak(&none));
}

// ---- outputs and macros of the host -------------------------------------------------------

#[test]
fn a_trim_sends_a_pad_to_an_output_whatever_the_kit_says_and_zero_leaves_it() {
    let file = mono(vec![0.5; 9600]);
    let heard = |kit_says: f32, output: u8| {
        let mut e = engine(one_pad(Pad::new().with_layer(sample_layer(&file)).with("output", kit_says)));
        e.controls.trims[0].output = output;
        e.note_on(0, 1.0);
        e.process(BLOCK);
        (0..OUTPUTS).filter(|b| e.bus(*b).0.iter().any(|x| *x != 0.0)).collect::<Vec<_>>()
    };
    assert_eq!((heard(1.0, 0), heard(1.0, 2), heard(3.0, 0), heard(3.0, 1), heard(1.0, 16)), (vec![0], vec![1], vec![2], vec![0], vec![15]));
}

#[test]
fn a_macro_turns_the_drums_it_is_named_for_from_the_next_hit_on() {
    let play = |pad: usize, which: usize, amount: f32| {
        let mut e = Engine::new(SR, BLOCK);
        drop(e.set_kit(Arc::new(crate::kit_named("Modern Bass").unwrap().kit)));
        e.controls.macros[which] = amount;
        e.note_on(pad, 1.0);
        left(&render(&mut e, 9600))
    };
    let name = |n: &str| crate::MACRO_NAMES.iter().position(|m| *m == n).unwrap();
    for (pad, own, other) in [(0, "Kick Click", "Snare Crack"), (2, "Snare Hold", "Kick Punch"), (6, "Hat Tone", "Cymbal Tone"), (0, "Drum Drive", "Hat Tone")] {
        let still = play(pad, name(own), 0.0);
        assert!(play(pad, name(own), 0.8) != still && play(pad, name(own), -0.8) != still, "{own}");
        assert!(play(pad, name(other), 0.8) == still, "{other} on pad {pad}");
    }
}
