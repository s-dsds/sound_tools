//! What each unit is supposed to sound like, measured.

mod common;
use bass_fx::*;
use common::*;

/// Runs a unit in blocks of 64.
macro_rules! run {
    ($unit:expr, $settings:expr, $l:expr, $r:expr) => {{
        let s = $settings;
        for (l, r) in $l.chunks_mut(64).zip($r.chunks_mut(64)) {
            $unit.set(&s);
            $unit.process(l, r);
        }
    }};
}

fn cents(a: f64, b: f64) -> f64 {
    1200.0 * (a / b).log2()
}

/// Frequency from rising zero crossings.
fn pitch(x: &[f32], sr: f64) -> f64 {
    let mut at = Vec::new();
    for i in 1..x.len() {
        if x[i - 1] < 0.0 && x[i] >= 0.0 {
            at.push(i as f64 - f64::from(x[i]) / f64::from(x[i] - x[i - 1]));
        }
    }
    (at.len() - 1) as f64 * sr / (at[at.len() - 1] - at[0])
}

#[test]
fn ladders_and_acid_sing_in_tune_at_full_resonance() {
    for sr in [88_200.0, 96_000.0, 192_000.0] {
        for kind in [FilterKind::Ladder24, FilterKind::Ladder12, FilterKind::Acid, FilterKind::Scream] {
            for hz in [60.0f32, 220.0, 1000.0, 3000.0, 5000.0] {
                let mut f = Filter::new(sr);
                let mut l = vec![0.0f32; (sr * if hz < 100.0 { 4.0 } else { 1.2 }) as usize];
                // A whisper to start it, and to keep it from letting go.
                l.iter_mut().step_by(2000).for_each(|v| *v = 1e-4);
                l[0] = 0.5;
                let mut r = l.clone();
                run!(f, FilterSettings { kind, cutoff: hz, reso: 1.0, ..Default::default() }, l, r);
                let end = &l[l.len() * 2 / 3..];
                let off = cents(pitch(end, sr), f64::from(hz));
                println!("{kind:?} {hz} Hz at {sr}: {off:+.2} cents, {:.1} dB", db(rms(end)));
                assert!(rms(end) > 0.02, "{kind:?} at {hz} does not sing");
                let allowed = if kind == FilterKind::Scream { 40.0 } else { 5.0 };
                assert!(off.abs() < allowed, "{kind:?} {hz} Hz at {sr}: {off} cents");
            }
        }
    }
}

#[test]
fn combs_ring_at_the_cutoff() {
    let sr = 96_000.0;
    for kind in [FilterKind::CombPlus, FilterKind::CombMinus] {
        for hz in [55.0f32, 440.0, 2000.0] {
            for morph in [0.0, 0.4] {
                let mut f = Filter::new(sr);
                let mut l = vec![0.0f32; 48_000];
                l[0] = 1.0;
                let mut r = l.clone();
                run!(f, FilterSettings { kind, cutoff: hz, reso: 1.0, morph, ..Default::default() }, l, r);
                let part = &l[4800..];
                let best = (-400..=400)
                    .map(|c| f64::from(c) * 0.25)
                    .max_by(|a, b| {
                        let level = |c: f64| tone(part, f64::from(hz) * (c / 1200.0).exp2(), sr);
                        level(*a).total_cmp(&level(*b))
                    })
                    .unwrap();
                println!("{kind:?} {hz} Hz morph {morph}: {best:+} cents");
                assert!(best.abs() < 8.0, "{kind:?} {hz} Hz morph {morph}: {best} cents");
            }
        }
    }
}

#[test]
fn morph_gives_back_the_low_end_that_resonance_eats() {
    let sr = 96_000.0;
    for kind in [FilterKind::Ladder24, FilterKind::Ladder12, FilterKind::Acid] {
        let level = |reso, morph| {
            let mut f = Filter::new(sr);
            let mut l = sine(50.0, 0.3, sr, 48_000);
            let mut r = l.clone();
            run!(f, FilterSettings { kind, cutoff: 1500.0, reso, morph, ..Default::default() }, l, r);
            db(tone(&l[24_000..], 50.0, sr))
        };
        let (open, thin, fat) = (level(0.0, 0.0), level(0.9, 0.0), level(0.9, 1.0));
        println!("{kind:?}: {open:.1} thin {thin:.1} fat {fat:.1} dB");
        assert!(thin < open - 6.0, "{kind:?}: {thin} against {open}");
        assert!((fat - open).abs() < 4.0, "{kind:?}: {fat} against {open}");
    }
}

#[test]
fn eight_octaves_in_five_milliseconds_neither_click_nor_explode() {
    let sr = 96_000.0;
    for &kind in FilterKind::ALL {
        let mut f = Filter::new(sr);
        let mut l = saw(43.65, 0.5, sr, 96_000);
        let mut r = l.clone();
        for (i, (l, r)) in l.chunks_mut(64).zip(r.chunks_mut(64)).enumerate() {
            let phase = (i as f32 * 64.0 / 480.0) % 2.0;
            let up = if phase < 1.0 { phase } else { 2.0 - phase };
            f.set(&FilterSettings { kind, cutoff: 60.0 * (8.0 * up).exp2(), reso: 1.0, ..Default::default() });
            f.process(l, r);
        }
        assert!(peak(&l) < 6.0, "{kind:?}: {}", peak(&l));
    }
}

#[test]
fn vowels_have_their_formants_and_the_cutoff_moves_them() {
    let sr = 96_000.0;
    let spectrum = |morph: f32, cutoff: f32, hz: f64| {
        let mut f = Filter::new(sr);
        let mut l = sine(hz, 0.1, sr, 19_200);
        let mut r = l.clone();
        run!(f, FilterSettings { kind: FilterKind::Vowel, cutoff, reso: 0.5, morph, ..Default::default() }, l, r);
        db(tone(&l[9600..], hz, sr))
    };
    // (vowel, on a formant, between two)
    for (morph, on, between) in [(0.0, 690.0, 1700.0), (0.25, 1850.0, 1000.0), (0.5, 2250.0, 900.0), (0.75, 430.0, 1500.0), (1.0, 300.0, 1300.0)] {
        let depth = spectrum(morph, 800.0, on) - spectrum(morph, 800.0, between);
        println!("vowel {morph}: {depth:.1} dB");
        assert!(depth > 14.0, "vowel at {morph}: {depth} dB");
    }
    assert!(spectrum(0.0, 1600.0, 1380.0) > spectrum(0.0, 800.0, 1380.0) + 5.0);
}

#[test]
fn distortion_keeps_its_loudness_whatever_the_drive() {
    let sr = 48_000.0;
    for &kind in DistKind::ALL {
        for level in [0.25, 0.4] {
            for input in [saw(43.65, level, sr, 24_000), sine(55.0, level, sr, 24_000)] {
                for step in 0..=10 {
                    let mut u = Dist::new(sr);
                    let (mut l, mut r) = (input.clone(), input.clone());
                    run!(u, DistSettings { kind, drive: step as f32 / 10.0, ..Default::default() }, l, r);
                    let change = db(rms(&l[12_000..]) / rms(&input[12_000..]));
                    
                    // Far louder than it is tuned for, a clipper cannot but take some off.
                    let allowed = if level > 0.3 { 8.0 } else { 3.0 };
                    assert!(change.abs() < allowed, "{kind:?} at drive {step}0 %, level {level}: {change} dB");
                }
            }
        }
    }
}

#[test]
fn mix_never_combs_a_distortion() {
    // Nothing driven: wet and dry are nearly the same, so any delay between them would show.
    let sr = 48_000.0;
    for hz in [100.0, 1000.0, 5000.0, 12_000.0, 18_000.0] {
        for mix in [0.0, 0.5, 1.0] {
            let mut u = Dist::new(sr);
            let mut l = sine(hz, 0.05, sr, 9600);
            let mut r = l.clone();
            run!(u, DistSettings { kind: DistKind::HardClip, drive: 0.0, mix, ..Default::default() }, l, r);
            let gain = db(tone(&l[4800..], hz, sr) / 0.05);
            assert!(gain.abs() < 0.2, "{hz} Hz at mix {mix}: {gain} dB");
        }
    }
}

#[test]
fn the_dry_path_is_untouched_at_mix_0() {
    let sr = 48_000.0;
    let input = saw(110.0, 0.5, sr, 9600);
    for (name, mut u) in Unit::all(sr) {
        let (mut l, mut r) = (input.clone(), input.clone());
        for (l, r) in l.chunks_mut(64).zip(r.chunks_mut(64)) {
            match &mut u {
                Unit::Filter(u, kind) => u.set(&FilterSettings { kind: *kind, mix: 0.0, reso: 0.9, ..Default::default() }),
                Unit::Hyper(u) => u.set(&HyperSettings { mix: 0.0, ..Default::default() }),
                Unit::Phaser(u, kind) => u.set(&PhaserSettings { kind: *kind, mix: 0.0, ..Default::default() }),
                Unit::Eq(u) => u.set(&EqSettings::default()),
                Unit::Delay(u) => u.set(&DelaySettings { mix: 0.0, ..Default::default() }),
                Unit::Reverb(u) => u.set(&ReverbSettings { mix: 0.0, ..Default::default() }),
                // These turn phases, as their wet path does: only the levels stay.
                Unit::Dist(u, kind) => u.set(&DistSettings { kind: *kind, mix: 0.0, drive: 1.0, ..Default::default() }),
                Unit::Shifter(u) => u.set(&ShifterSettings { mix: 0.0, shift: 300.0, ..Default::default() }),
                Unit::Squash(u) => u.set(&SquashSettings { depth: 0.0, ..Default::default() }),
                Unit::Output(u) => u.set(&OutputSettings { volume: 0.0, clip: 0.0, width: 0.5 }),
            }
            u.process(l, r);
        }
        if matches!(u, Unit::Dist(..) | Unit::Shifter(_) | Unit::Squash(_) | Unit::Output(_)) {
            for h in [1.0, 2.0, 9.0, 40.0, 100.0] {
                let gain = db(tone(&l[4800..], 110.0 * h, sr) / tone(&input[4800..], 110.0 * h, sr));
                assert!(gain.abs() < 0.3, "{name}: {gain} dB at {} Hz", 110.0 * h);
            }
        } else {
            assert!(l == input && r == input, "{name} changes the dry sound");
        }
    }
}

#[test]
fn squash_levels_loud_and_quiet_and_leaves_hiss_alone() {
    let sr = 48_000.0;
    let level = |amp: f32| {
        let mut u = Squash::new(sr);
        let mut l = saw(43.65, amp, sr, 96_000);
        let mut r = l.clone();
        run!(u, SquashSettings { depth: 1.0, ..Default::default() }, l, r);
        db(rms(&l[48_000..]))
    };
    let (loud, middle, quiet, hiss) = (level(0.7), level(0.25), level(0.01), level(1e-5));
    println!("squash: {loud:.1} {middle:.1} {quiet:.1} {hiss:.1} dB (in: {:.1})", db(rms(&saw(43.65, 0.25, sr, 48_000))));
    assert!(loud - quiet < 14.0, "37 dB in become {} dB", loud - quiet);
    assert!((middle - db(rms(&saw(43.65, 0.25, sr, 48_000)))).abs() < 4.0, "{middle}");
    assert!(hiss < -100.0, "{hiss}");
}

#[test]
fn the_shifter_moves_one_way_only() {
    let sr = 48_000.0;
    for hz in [55.0, 440.0, 3000.0] {
        for shift in [37.0f32, -23.0] {
            let mut u = Shifter::new(sr);
            let mut l = sine(hz, 0.5, sr, 96_000);
            let mut r = l.clone();
            run!(u, ShifterSettings { shift, mix: 1.0, ..Default::default() }, l, r);
            let part = &l[48_000..];
            let (right, wrong, left) = (tone(part, hz + f64::from(shift), sr), tone(part, hz - f64::from(shift), sr), tone(part, hz, sr));
            println!("{hz} {shift:+}: image {:.1} dB, carrier {:.1} dB", db(wrong / right), db(left / right));
            assert!((db(right / 0.5)).abs() < 0.2, "{}", db(right / 0.5));
            assert!(db(wrong / right) < -50.0 && db(left / right) < -50.0);
        }
    }
}

#[test]
fn the_barber_pole_only_ever_rises() {
    let sr = 48_000.0;
    let mut u = Phaser::new(sr);
    let mut rng = Rng(5);
    let s = PhaserSettings { kind: PhaserKind::BarberPole, rate: 0.5, depth: 0.7, feedback: 0.0, mix: 1.0, ..Default::default() };
    // Follow the deepest notch through white noise, in steps of a tenth of a second.
    let bands: Vec<f64> = (0..60).map(|i| 150.0 * 2f64.powf(i as f64 / 12.0)).collect();
    let (mut rises, mut falls, mut last) = (0, 0, f64::NAN);
    let mut average = vec![0.0; bands.len()];
    for step in 0..80 {
        let mut l: Vec<f32> = (0..4800).map(|_| rng.range(-0.5, 0.5)).collect();
        let input = l.clone();
        let mut r = l.clone();
        run!(u, s, l, r);
        for (a, hz) in average.iter_mut().zip(&bands) {
            let near = |x: &[f32]| (-3..=3).map(|k| tone(x, hz * (1.0 + 0.012 * f64::from(k)), sr).powi(2)).sum::<f64>();
            *a = near(&l) / near(&input);
        }
        let lowest = (12..48).min_by(|a, b| average[*a].total_cmp(&average[*b])).unwrap();
        let hz = bands[lowest];
        let moved = (hz / last).log2();
        // Jumps are the next notch taking over.
        if step > 2 && moved.abs() < 0.4 {
            if moved > 0.05 { rises += 1 } else if moved < -0.05 { falls += 1 }
        }
        last = hz;
    }
    println!("rises {rises}, falls {falls}");
    assert!(rises > 20 && falls * 5 < rises, "rises {rises}, falls {falls}");
}

#[test]
fn nothing_gets_past_the_output() {
    let sr = 48_000.0;
    let mut u = Output::new(sr);
    let mut rng = Rng(3);
    for i in 0..4000 {
        u.set(&OutputSettings { volume: rng.range(-20.0, 12.0), width: rng.unit(), clip: if i % 3 == 0 { 0.0 } else { rng.unit() } });
        let level = [0.5, 2.0, 60.0, 1e6][i / 10 % 4];
        let mut l: Vec<f32> = (0..64).map(|_| rng.range(-level, level)).collect();
        let mut r: Vec<f32> = (0..64).map(|k| if (k + i) % 30 < 15 { level } else { -level }).collect();
        u.process(&mut l, &mut r);
        assert!(peak(&l) <= 1.0 && peak(&r) <= 1.0);
    }
}

#[test]
fn width_goes_from_mono_to_extra_wide() {
    let sr = 48_000.0;
    let side = |width| {
        let mut u = Output::new(sr);
        let (mut l, mut r) = (sine(500.0, 0.2, sr, 9600), sine(800.0, 0.2, sr, 9600));
        run!(u, OutputSettings { volume: 0.0, clip: 0.0, width }, l, r);
        let d: Vec<f32> = l.iter().zip(&r).map(|(a, b)| 0.5 * (a - b)).collect();
        rms(&d[4800..])
    };
    assert!(side(0.0) < 1e-6);
    assert!((side(1.0) / side(0.5) - 2.0).abs() < 0.02);
}

#[test]
fn low_and_high_of_the_split_add_up_flat() {
    let sr = 48_000.0;
    for freq in [40.0, 90.0, 400.0] {
        for hz in [20.0, 45.0, 90.0, 150.0, 400.0, 1000.0, 10_000.0] {
            let mut u = Split::new(sr);
            let mut l = sine(hz, 0.5, sr, 48_000);
            let mut r = l.clone();
            let mut low = vec![0.0; l.len()];
            u.set(&SplitSettings { freq });
            u.process(&mut l, &mut r, &mut low);
            let sum: Vec<f32> = l.iter().zip(&low).map(|(a, b)| a + b).collect();
            let gain = db(tone(&sum[24_000..], hz, sr) / 0.5);
            assert!(gain.abs() < 0.05, "split {freq}, {hz} Hz: {gain} dB");
            if hz <= f64::from(freq) / 4.0 {
                assert!(db(tone(&l[24_000..], hz, sr) / 0.5) < -40.0);
            }
        }
    }
}

#[test]
fn halving_and_doubling_the_rate_is_flat_and_clean() {
    for sr in [44_100.0, 48_000.0] {
        let n = 9600;
        for hz in [50.0, 1000.0, 10_000.0, 18_000.0, 20_000.0] {
            let x = sine(hz, 0.5, sr, n);
            let (mut a, mut b) = (vec![0.0; 2 * n], vec![0.0; 2 * n]);
            Up2::new().process([&x, &x], [&mut a, &mut b]);
            let image = db(tone(&a[n..], sr - hz, 2.0 * sr) / 0.5);
            let pass = db(tone(&a[n..], hz, 2.0 * sr) / 0.5);
            // Just past what the lower rate can hold: must vanish, not fold down.
            let y = sine(sr - hz, 0.5, 2.0 * sr, 2 * n);
            let (mut c, mut d) = (vec![0.0; n], vec![0.0; n]);
            Down2::new().process([&y, &y], [&mut c, &mut d]);
            let alias = db(tone(&c[n / 2..], hz, sr) / 0.5);
            println!("{sr} {hz}: pass {pass:.3}, image {image:.1}, alias {alias:.1} dB");
            assert!(pass.abs() < 0.05 && image < -85.0 && alias < -85.0, "{hz} at {sr}: {pass} {image} {alias}");
        }
        // The way up and down again takes well under half a millisecond.
        let mut x = vec![0.0f32; 256];
        x[0] = 1.0;
        let (mut a, mut b) = (vec![0.0; 512], vec![0.0; 512]);
        Up2::new().process([&x, &x], [&mut a, &mut b]);
        let (mut c, mut d) = (vec![0.0; 256], vec![0.0; 256]);
        Down2::new().process([&a, &b], [&mut c, &mut d]);
        let delay = c.iter().enumerate().map(|(i, v)| i as f64 * f64::from(*v)).sum::<f64>();
        println!("round trip {delay:.1} frames");
        assert!(delay < 12.0, "{delay}");
    }
}

#[test]
fn echoes_come_in_time_and_long_ones_fold_into_the_line() {
    let sr = 48_000.0;
    for (time, expected) in [(0.25f32, 0.25), (20.0, 10.0)] {
        let mut u = Delay::new(sr);
        let mut l = vec![0.0f32; (sr * (expected + 0.1)) as usize];
        l[0] = 0.5;
        let mut r = l.clone();
        run!(u, DelaySettings { time, pingpong: 0.0, duck: 0.0, mix: 1.0, ..Default::default() }, l, r);
        let first = (100..l.len()).find(|i| l[*i].abs() > 0.1).expect("an echo");
        assert_eq!(first, (expected * sr) as usize);
    }
}

#[test]
fn the_reverb_dies_away_in_the_decay_time() {
    let sr = 48_000.0;
    for size in [0.2, 0.5, 1.0] {
        for decay in [0.5f32, 2.0] {
            let mut u = Reverb::new(sr);
            let mut rng = Rng(11);
            let mut l: Vec<f32> = (0..(sr * 3.5) as usize).map(|i| if i < 24_000 { rng.range(-0.3, 0.3) } else { 0.0 }).collect();
            let mut r = l.clone();
            run!(u, ReverbSettings { size, decay, damp: 0.0, duck: 0.0, mix: 1.0, ..Default::default() }, l, r);
            let at = |t: f64| {
                let i = 24_000 + (t * sr) as usize;
                db(rms(&l[i..i + 4800]))
            };
            let d = f64::from(decay);
            let slope = (at(0.15) - at(0.15 + 0.4 * d)) / (0.4 * d);
            println!("size {size} decay {decay}: {:.2} s, level {:.1} dB", 60.0 / slope, at(0.0));
            assert!((60.0 / slope / d - 1.0).abs() < 0.3, "size {size}: {} s for {decay}", 60.0 / slope);
        }
    }
}

#[test]
fn the_low_cut_keeps_lows_out_of_the_distortion_and_is_off_at_20_hz() {
    let sr = 48_000.0;
    // Two detuned lows and one high note.
    let input: Vec<f32> = (0..48_000)
        .map(|i| {
            let s = |hz: f64| (std::f64::consts::TAU * hz * i as f64 / sr).sin() as f32;
            0.2 * (s(43.0) + s(45.0)) + 0.1 * s(1000.0)
        })
        .collect();
    let play = |lowcut: f32| {
        let (mut l, mut r) = (input.clone(), input.clone());
        let mut u = Dist::new(sr);
        run!(u, DistSettings { drive: 0.0, lowcut, ..Default::default() }, l, r);
        l[24_000..].to_vec()
    };
    let level = |x: &[f32], hz: f64| {
        let (mut a, mut b) = (0.0, 0.0);
        for (i, v) in x.iter().enumerate() {
            let (s, c) = (std::f64::consts::TAU * hz * i as f64 / sr).sin_cos();
            a += f64::from(*v) * s;
            b += f64::from(*v) * c;
        }
        20.0 * (a.hypot(b) / x.len() as f64 * 2.0).log10()
    };
    let (off, on) = (play(20.0), play(200.0));
    let low = level(&off, 43.0) - level(&on, 43.0);
    assert!((low - 26.7).abs() < 1.5, "12 dB per octave: {low}");
    assert!((level(&off, 1000.0) - level(&on, 1000.0)).abs() < 1.5, "highs stay");
    assert!(off.iter().zip(play(0.0)).all(|(a, b)| *a == b), "20 Hz is the end of the range");
}

#[test]
fn the_clip_holds_its_ceiling_and_keeps_the_loudness() {
    for sr in [44_100.0, 48_000.0, 96_000.0] {
        for clip in [0.2f32, 0.4, 1.0] {
            let mut u = Output::new(sr);
            let mut phase = [0.0f64; 9];
            // Nine saws, far too loud: the worst there is for a clipper.
            let mut l: Vec<f32> = (0..96_000)
                .map(|_| {
                    phase.iter_mut().enumerate().map(|(k, p)| {
                        *p = (*p + 55.0 * (1.0 + 0.013 * k as f64) / sr).fract();
                        (2.0 * *p - 1.0) as f32
                    }).sum::<f32>() * 0.4
                })
                .collect();
            let mut r = l.clone();
            run!(u, OutputSettings { volume: 0.0, clip, width: 0.5 }, l, r);
            let ceiling = -3.0 * clip;
            let top = 20.0 * peak(&l).log10();
            assert!(top <= ceiling + 0.01 && top > ceiling - 0.3, "clip {clip} at {sr}: {top} dB");
        }
    }
}
