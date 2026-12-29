use super::super::tilt::tests::noise;
use super::*;
use crate::pool::stage::{sine, RATE};
use std::f64::consts::{PI, TAU};

fn map(sound: &Sound, change: impl Fn(f32) -> f32) -> Sound {
    Sound::new(sound.channels.iter().map(|side| side.iter().map(|v| change(*v)).collect()).collect(), RATE)
}

#[test]
fn another_gain_a_delay_and_an_equaliser_add_nothing_and_a_bent_wave_does() {
    let plain = Sound::new(noise(-4.0, 5.0), RATE);
    assert!(Added::of(&plain, &plain).unwrap().all < -90.0);
    assert!(Added::of(&map(&plain, |v| -0.3 * v), &plain).unwrap().all < -90.0);
    let mut late = plain.clone();
    late.channels.iter_mut().for_each(|side| side.splice(0..0, [0.0; 137]).for_each(drop));
    let added = Added::of(&late, &plain).unwrap();
    assert!(added.all < -60.0, "{added:?}");
    // Half a sample later, and a little duller: the mean of two neighbours.
    let mut mean = plain.clone();
    mean.channels.iter_mut().zip(&plain.channels).for_each(|(out, x)| (1..x.len()).for_each(|i| out[i] = 0.5 * (x[i] + x[i - 1])));
    let added = Added::of(&mean, &plain).unwrap();
    assert!(added.all < -45.0 && added.bands[..5].iter().all(|band| band.unwrap() < -28.0), "{added:?}");
    let bent = Added::of(&map(&plain, |v| (8.0 * v).tanh()), &plain).unwrap();
    assert!(bent.all > -20.0 && bent.most().unwrap().1 > -15.0, "{bent:?}");
}

#[test]
fn the_third_harmonic_of_a_tone_is_read_as_what_it_is() {
    let tone = sine(1000.0, -6.0, 4.0);
    for (third, shown) in [(0.1, "in all -20"), (0.01, "in all -40")] {
        // cos 3x is 4 cos^3 x - 3 cos x, and the same for the sine but for a sign.
        let bent = map(&tone, |v| { let x = f64::from(v) * 10f64.powf(0.3); (0.5 * (x + third * (3.0 * x - 4.0 * x.powi(3)))) as f32 });
        let added = Added::of(&bent, &tone).unwrap();
        assert!(added.words().ends_with(shown), "{}", added.words());
        assert_eq!(added.most().map(|band| band.0), Some("2-5k"));
        assert_eq!(added.bands[0], None, "nothing is in the bass");
    }
}

#[test]
fn too_little_sound_and_nonsense_do_no_harm() {
    for channels in [vec![], vec![vec![]], vec![vec![0.5]; 2], vec![vec![f32::NAN; 40_000]; 2], vec![vec![0.0; 40_000]; 2]] {
        let sound = Sound::new(channels, RATE);
        assert_eq!(Added::of(&sound, &sound), None);
    }
}

/// Four seconds of something like music: notes on their beats, a held chord, blows of noise. The sides differ.
fn music() -> Sound {
    let mut seed = 5u64;
    let mut chance = || {
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (seed >> 32) as f64 / 2_147_483_648.0 - 1.0
    };
    let notes = [(55.0, 0.3, 0.5), (82.7, 0.2, 0.75), (131.3, 0.15, 1.0), (207.9, 0.12, 0.25), (349.7, 0.1, 9.0), (523.9, 0.08, 9.0),
        (1_319.0, 0.05, 0.5), (2_489.0, 0.04, 9.0), (3_951.0, 0.03, 0.25), (7_040.0, 0.015, 9.0)];
    let wave = (0..(4.0 * RATE) as usize).map(|i| {
        let t = i as f64 / RATE;
        let mut sides = [0.0; 2];
        for (nr, (hz, height, every)) in notes.iter().enumerate() {
            let since = t % every;
            let v = height * (TAU * hz * t).sin() * (1.0 - (-since * 300.0).exp()) * (-3.0 * since / every).exp();
            sides[0] += v;
            sides[1] += v * (1.0 - 0.15 * (nr % 4) as f64);
        }
        let blow = 0.25 * (-(t % 0.375) * 25.0).exp() + 0.002;
        let (middle, side) = (chance(), chance());
        [sides[0] + blow * (middle + 0.3 * side), sides[1] + blow * (middle - 0.3 * side)]
    });
    stereo(wave.collect())
}

fn stereo(wave: Vec<[f64; 2]>) -> Sound {
    Sound::new([0, 1].map(|side| wave.iter().map(|v| v[side] as f32).collect()).into(), RATE)
}

/// Each side through a filter of its own that `make` gives.
fn through<F: FnMut(f64) -> f64>(sound: &Sound, make: impl Fn() -> F) -> Sound {
    Sound::new(sound.channels.iter().map(|side| { let mut f = make(); side.iter().map(|v| f(f64::from(*v)) as f32).collect() }).collect(), RATE)
}

/// The well-known filters of second order from an analogue one: b and a, a0 being 1.
fn biquad([b0, b1, b2, a1, a2]: [f64; 5]) -> impl FnMut(f64) -> f64 {
    let (mut s1, mut s2) = (0.0, 0.0);
    move |x| {
        let y = b0 * x + s1;
        s1 = b1 * x - a1 * y + s2;
        s2 = b2 * x - a2 * y;
        y
    }
}

/// Low-pass, high-pass, all-pass at `hz`, and a bell of `gain`.
enum Shape { Low, High, All, Bell(f64) }

fn filter(shape: Shape, hz: f64, q: f64) -> impl FnMut(f64) -> f64 {
    let (sin, cos) = (TAU * hz / RATE).sin_cos();
    let a = sin / (2.0 * q);
    let of = |b: [f64; 3], a0: f64, a2: f64| biquad([b[0] / a0, b[1] / a0, b[2] / a0, -2.0 * cos / a0, a2 / a0]);
    match shape {
        Shape::Low => of([(1.0 - cos) / 2.0, 1.0 - cos, (1.0 - cos) / 2.0], 1.0 + a, 1.0 - a),
        Shape::High => of([(1.0 + cos) / 2.0, -1.0 - cos, (1.0 + cos) / 2.0], 1.0 + a, 1.0 - a),
        Shape::All => of([1.0 - a, -2.0 * cos, 1.0 + a], 1.0 + a, 1.0 - a),
        Shape::Bell(gain) => of([1.0 + a * gain, -2.0 * cos, 1.0 - a * gain], 1.0 + a / gain, 1.0 - a / gain),
    }
}

/// What is under `hz` and what is over it, by 24 dB per octave. Their sum is an all-pass.
fn split(hz: f64) -> impl FnMut(f64) -> [f64; 2] {
    let q = 0.5f64.sqrt();
    let [mut l1, mut l2] = [filter(Shape::Low, hz, q), filter(Shape::Low, hz, q)];
    let [mut h1, mut h2] = [filter(Shape::High, hz, q), filter(Shape::High, hz, q)];
    move |x| [l2(l1(x)), h2(h1(x))]
}

fn three_bands(low: f64, high: f64) -> impl FnMut(f64) -> [f64; 3] {
    let (mut first, mut second, mut turn) = (split(low), split(high), filter(Shape::All, high, 0.5f64.sqrt()));
    move |x| {
        let [low, rest] = first(x);
        let [middle, high] = second(rest);
        [turn(low), middle, high]
    }
}

/// A clean stage reads less than this in every band that has sound.
const CLEAN: f64 = -50.0;

#[track_caller]
fn adds_nothing(what: &str, with: &Sound, without: &Sound) {
    let added = Added::of(with, without).unwrap();
    eprintln!("{what}: {}", added.words());
    assert!(added.all < CLEAN && added.bands.iter().flatten().all(|band| *band < CLEAN), "{what}: {added:?}");
}

/// The power of each side in the bands of the answer, all sides together, by one long transform of a number of frames that is a
/// power of two.
fn powers(sound: &Sound, but: &[usize]) -> [f64; 6] {
    let n = sound.frames();
    let mut powers = [0.0; 6];
    for side in &sound.channels {
        let mut wave: Vec<_> = side.iter().map(|v| Complex::new(f64::from(*v), 0.0)).collect();
        FftPlanner::new().plan_fft_forward(n).process(&mut wave);
        for (k, bin) in wave.iter().enumerate().take(n / 2).filter(|(k, _)| !but.contains(k)) {
            let hz = k as f64 * RATE / n as f64;
            if let Some(band) = ADDED_BANDS.iter().position(|(_, from, to)| (*from..*to).contains(&hz)) {
                powers[band] += bin.norm_sqr();
            }
        }
    }
    powers
}

/// Holds the answer against the new sound as it is known.
#[track_caller]
fn reads(what: &str, with: &Sound, without: &Sound, new: [f64; 6]) {
    let (added, all) = (Added::of(with, without).unwrap(), powers(with, &[]));
    let db = |new: f64, all: f64| 10.0 * (new / all).log10();
    let truth: Vec<_> = new.iter().zip(all).map(|(new, all)| db(*new, all)).collect();
    let whole = db(new.iter().sum(), all.iter().sum());
    eprintln!("{what}: {:.2?} {:.2}, truth {truth:.2?} {whole:.2}", added.bands, added.all);
    assert!((added.all - whole).abs() < 1.0, "{what}: {added:?}, in truth {truth:?}, in all {whole}");
    for (read, truth) in added.bands.iter().zip(&truth) {
        assert!(read.is_none_or(|read| (read - truth).abs() < 1.0), "{what}: {added:?}, in truth {truth:?}, in all {whole}");
    }
}

fn less(a: &Sound, b: &Sound, times: f64) -> Sound {
    let side = |(a, b): (&Vec<f32>, &Vec<f32>)| a.iter().zip(b).map(|(a, b)| (f64::from(*a) - times * f64::from(*b)) as f32).collect();
    Sound::new(a.channels.iter().zip(&b.channels).map(side).collect(), RATE)
}

/// The part of the first sound that is the second, at one gain.
fn part(a: &Sound, b: &Sound) -> f64 {
    let sum = |a: &Sound| a.channels.iter().flatten().zip(b.channels.iter().flatten()).map(|(a, b)| f64::from(*a) * f64::from(*b)).sum::<f64>();
    sum(a) / sum(b)
}

#[test]
fn a_split_into_bands_that_sums_back_to_an_all_pass_adds_nothing() {
    let plain = music();
    for hz in [120.0, 250.0, 2_500.0] {
        adds_nothing(&format!("two bands at {hz}"), &through(&plain, || { let mut f = split(hz); move |x| f(x).iter().sum() }), &plain);
    }
    for (low, high) in [(120.0, 2_500.0), (60.0, 250.0)] {
        adds_nothing(&format!("three bands at {low} and {high}"), &through(&plain, || { let mut f = three_bands(low, high); move |x| f(x).iter().sum() }), &plain);
    }
}

#[test]
fn an_all_pass_adds_nothing() {
    let plain = music();
    for (hz, q) in [(80.0, 0.7), (120.0, 2.0), (700.0, 4.0)] {
        adds_nothing(&format!("all-pass at {hz}, Q {q}"), &through(&plain, || filter(Shape::All, hz, q)), &plain);
    }
}

#[test]
fn a_steep_equaliser_adds_nothing() {
    let plain = music();
    let steep = || {
        let (mut low, mut bell, mut dip, mut top) = (split(90.0), filter(Shape::Bell(4.0), 340.0, 8.0), filter(Shape::Bell(0.2), 1_300.0, 6.0), split(9_000.0));
        move |x| { let [bass, rest] = low(x); let [middle, high] = top(dip(bell(0.1 * bass + rest))); middle + 0.3 * high }
    };
    adds_nothing("steep equaliser", &through(&plain, steep), &plain);
}

#[test]
fn a_delay_of_part_of_a_sample_or_of_some_milliseconds_adds_nothing() {
    let plain = music();
    // A windowed sinc of 64 taps, which dulls nothing up to 18 kHz.
    let late = |by: f64| {
        let taps: Vec<f64> = (0..64).map(|i| { let x = i as f64 - 31.0 - by; let w = (PI * x / 33.0).cos().powi(2); w * if x.abs() < 1e-9 { 1.0 } else { (PI * x).sin() / (PI * x) } }).collect();
        Sound::new(plain.channels.iter().map(|side| (0..side.len()).map(|i| taps.iter().enumerate().filter(|(k, _)| *k <= i).map(|(k, tap)| tap * f64::from(side[i - k])).sum::<f64>() as f32).collect()).collect(), RATE)
    };
    for by in [0.3, 0.5] {
        adds_nothing(&format!("{by} samples late"), &late(by), &plain);
    }
    for by in [48, 247, 1_100] {
        let mut later = plain.clone();
        later.channels.iter_mut().for_each(|side| side.splice(0..0, vec![0.0; by]).for_each(drop));
        adds_nothing(&format!("{by} samples late"), &later, &plain);
    }
    for by in [48, 247] {
        let mixed = Sound::new(plain.channels.iter().map(|side| (0..side.len()).map(|i| side[i] + 0.6 * if i < by { 0.0 } else { side[i - by] }).collect()).collect(), RATE);
        adds_nothing(&format!("with itself {by} samples later"), &mixed, &plain);
    }
}

#[test]
fn sides_that_are_mixed_anew_add_nothing() {
    let plain = music();
    let wide = |[l, r]: [f64; 2], width: f64| [(l + r) / 2.0 + width * (l - r) / 2.0, (l + r) / 2.0 - width * (l - r) / 2.0];
    let frames = || plain.channels[0].iter().zip(&plain.channels[1]).map(|(l, r)| [f64::from(*l), f64::from(*r)]);
    adds_nothing("150 % wide", &stereo(frames().map(|x| wide(x, 1.5)).collect()), &plain);
    let mut sides = [split(3_500.0), split(3_500.0)];
    let top = frames().map(|x| {
        let [l, r] = [sides[0](x[0]), sides[1](x[1])];
        let high = wide([l[1], r[1]], 1.4);
        [l[0] + high[0], r[0] + high[1]]
    });
    adds_nothing("wide over 3.5 kHz", &stereo(top.collect()), &plain);
}

#[test]
fn a_gain_that_moves_over_seconds_adds_nothing_and_one_that_dips_for_five_milliseconds_does() {
    let plain = music();
    let ride = |i: usize| 10f64.powf(-6.0 * (1.0 - (TAU * i as f64 / RATE / 8.0).cos()) / 20.0);
    let moved = |gain: &dyn Fn(usize) -> f64| Sound::new(plain.channels.iter().map(|side| side.iter().enumerate().map(|(i, v)| (gain(i) * f64::from(*v)) as f32).collect()).collect(), RATE);
    adds_nothing("a fader that goes down by 12 dB and up in 8 s", &moved(&ride), &plain);
    // The low and the high band of a split ride apart.
    let bands = || { let (mut f, mut i) = (three_bands(120.0, 2_500.0), 0); move |x| { i += 1; let [low, middle, high] = f(x); ride(i) * low + middle + ride(i + 96_000).powf(0.5) * high } };
    let added = Added::of(&through(&plain, bands), &plain).unwrap();
    eprintln!("bands that ride apart: {}", added.words());
    // Where the bands meet in the bass, notes with other gains lie too close together to be told apart.
    assert!(added.bands[0].unwrap() < -28.0 && added.bands[1..].iter().flatten().all(|band| *band < CLEAN), "{added:?}");
    // Noise, that the truth be plain: all of the gain that is not its mean is new.
    let even = Sound::new(noise(-3.0, 2.7), RATE);
    for depth in [0.5, 0.1] {
        let dips = |i: usize| { let at = i % 6_000; if at < 240 { 1.0 - depth * (PI * at as f64 / 240.0).sin() } else { 1.0 } };
        let limited = Sound::new(even.channels.iter().map(|side| side.iter().enumerate().map(|(i, v)| (dips(i) * f64::from(*v)) as f32).collect()).collect(), RATE);
        reads(&format!("dips to {}", 1.0 - depth), &limited, &even, powers(&less(&limited, &even, part(&limited, &even)), &[]));
    }
}

#[test]
fn the_harmonics_of_a_clip_are_read_as_what_they_are() {
    // Tones that fit the length exactly, so what a clip makes of them lies on other lines of one long transform.
    let n = 1 << 17;
    let lines = [301usize, 489, 1_055, 2_501, 4_987, 10_501, 20_011];
    let chord: Vec<f32> = (0..n).map(|i| lines.iter().enumerate().map(|(nr, k)| 0.3 * 0.7f64.powi(nr as i32) * (TAU * ((k * i) % n) as f64 / n as f64 + nr as f64).sin()).sum::<f64>() as f32).collect();
    let chord = Sound::new(vec![chord.clone(), chord], RATE);
    let rough = Sound::new(noise(-3.0, 2.7), RATE);
    let hard = |at: f32| move |v: f32| v.clamp(-at, at);
    let soft = |drive: f32| move |v: f32| (drive * v).tanh() / drive;
    for (what, bent) in [("hard clip, tones", map(&chord, hard(0.4))), ("hardly a clip, tones", map(&chord, hard(0.75))), ("soft clip, tones", map(&chord, soft(1.0)))] {
        reads(what, &bent, &chord, powers(&bent, &lines));
    }
    // The clip of a noise is the noise at one gain and what is new.
    for (what, bent) in [("hard clip, noise", map(&rough, hard(0.1))), ("hardly a clip, noise", map(&rough, hard(0.2))), ("soft clip, noise", map(&rough, soft(4.0)))] {
        reads(what, &bent, &rough, powers(&less(&bent, &rough, part(&bent, &rough)), &[]));
    }
}

#[test]
fn a_clip_behind_a_split_is_read_as_the_clip_alone() {
    let plain = Sound::new(noise(-3.0, 2.7), RATE);
    let turned = through(&plain, || { let mut f = three_bands(120.0, 2_500.0); move |x| f(x).iter().sum() });
    let bent = map(&turned, |v| v.clamp(-0.15, 0.15));
    reads("clip behind three bands", &bent, &plain, powers(&less(&bent, &turned, part(&bent, &turned)), &[]));
}

#[test]
fn noise_that_is_added_is_read_at_its_level() {
    let plain = Sound::new(noise(-3.0, 2.7), RATE);
    let mut hiss = Sound::new(noise(-3.0, 2.7), RATE);
    // The same noise from its other end is another one.
    hiss.channels.iter_mut().for_each(|side| side.reverse());
    for db in [-30.0, -50.0] {
        let with = less(&plain, &hiss, 10f64.powf(db / 20.0));
        reads(&format!("noise at {db} dB"), &with, &plain, powers(&less(&with, &plain, 1.0), &[]));
    }
}

#[test]
fn rumble_where_the_other_sound_has_nothing_does_not_spoil_the_bands_above_it() {
    let noises = Sound::new(noise(-3.0, 2.7), RATE);
    let twice = |hz: f64, side: usize| move || { let (mut a, mut b) = (split(hz), split(hz)); move |x| b(a(x)[side])[side] };
    let (thin, mut rumble) = (through(&noises, twice(150.0, 1)), through(&noises, twice(30.0, 0)));
    rumble.channels.iter_mut().for_each(|side| side.reverse());
    let with = less(&map(&thin, |v| v.clamp(-0.1, 0.1)), &rumble, 0.3);
    let new = powers(&less(&with, &thin, part(&with, &thin)), &[]);
    reads("a clip and rumble", &with, &thin, new);
}
