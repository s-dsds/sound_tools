//! What must hold for any setting: the size of the blocks does not matter, nothing jumps when a parameter
//! moves, and nothing runs away.

mod common;
use common::*;
use duck_engine::params::*;
use duck_engine::{presets, Duck, Settings, Song};

#[test]
fn the_size_of_the_blocks_does_not_matter() {
    let frames = 48_000;
    let x = [noise(frames, -6.0, 1), noise(frames, -6.0, 2)];
    let mut key = noise(frames, -50.0, 3);
    (0..6).for_each(|i| put(&mut key, 1234 + 7777 * i, &kick(-3.0, 0.05, SR)));
    let rows: Vec<Settings> = (0..8usize)
        .map(|i| {
            let s = Settings::default().with(TRIGGER, (i % 3) as f32).with(EVERY, (i % 4) as f32).with(SPLIT, 100.0 + 50.0 * i as f32);
            let s = s.with(SPLIT_ON, f32::from(i != 3)).with(LENGTHS, (i / 2 % 2) as f32).with(BY_LEVEL, 0.1 * i as f32);
            s.with(FALL, 1.0 + 2.0 * i as f32).with(HIGH.depth, 4.0 * i as f32).with(LOW.bend, 0.2 * i as f32 - 0.8)
        })
        .collect();
    let play = |sizes: &[usize]| {
        let mut duck = Duck::new(SR);
        let mut out = x.clone();
        let (mut at, mut k) = (0, 0);
        for (i, s) in rows.iter().enumerate() {
            duck.set(s);
            let end = if i == 7 { frames } else { 6001 * (i + 1) };
            while at < end {
                let n = sizes[k % sizes.len()].min(end - at);
                k += 1;
                let [l, r] = &mut out;
                let song = Song { beat: Some(3.7 + at as f64 * 174.0 / 60.0 / SR), tempo: 174.0 };
                duck.process(&mut l[at..at + n], &mut r[at..at + n], Some([&key[at..at + n], &key[at..at + n]]), &song);
                at += n;
            }
        }
        out
    };
    let whole = play(&[100_000]);
    assert!(rms(&whole[0]) > 0.05 && whole != x);
    for sizes in [&[1usize][..], &[16], &[333], &[1000], &[7, 130, 1, 48, 333]] {
        assert!(play(sizes) == whole, "blocks of {sizes:?}");
    }
}

#[test]
fn no_parameter_clicks_when_a_pattern_moves_it_on_every_row() {
    // A low tone that is ducked all the while: whatever appears high up beyond the ducks' own is made by moving.
    let x = same(sine(200.0, 0.0, 60_000, SR));
    let mut key = vec![0.0; 60_000];
    (0..5).for_each(|i| put(&mut key, 2000 + 12_000 * i, &kick(0.0, 0.05, SR)));
    let top = |y: &Stereo| {
        let y: Vec<f64> = y[0].iter().map(|v| f64::from(*v)).collect();
        db(above(&y, 3000.0, SR)[4000..56_000].iter().fold(0.0f64, |m, v| m.max(v.abs())))
    };
    for (index, p) in PARAMS.iter().enumerate() {
        for base in [Settings::default(), Settings::default().with(TRIGGER, 1.0).with(LENGTHS, 1.0)] {
            let base = base.with(FALL, 8.0).with(HIGH.back, 400.0).with(HIGH.depth, 12.0);
            let ends = if p.spec.is_stepped() { [p.spec.min, p.spec.max] } else { [0.1, 0.9].map(|n| p.spec.from_normalized(n)) };
            let run_all = |values: [f32; 2]| {
                let mut duck = Duck::new(SR);
                let mut out = x.clone();
                let [l, r] = &mut out;
                for (i, (l, r)) in l.chunks_mut(5000).zip(r.chunks_mut(5000)).enumerate() {
                    duck.set(&base.with(index, values[i % 2]));
                    let k = &key[5000 * i..5000 * i + l.len()];
                    duck.process(l, r, Some([k, k]), &Song { beat: Some(5000.0 * i as f64 / 24_000.0), tempo: 120.0 });
                }
                out
            };
            let still = ends.map(|v| top(&run_all([v, v]))).into_iter().fold(-200.0, f64::max);
            let moved = top(&run_all(ends));
            println!("{:18} {moved:7.1} dB over 3 kHz, standing still {still:7.1}", p.spec.name);
            assert!(moved < (still + 6.0).max(-60.0), "{}: {moved:.1}, standing still {still:.1}", p.spec.name);
        }
    }
}

#[test]
fn every_preset_ducks_and_is_open_again_before_the_next_hit_it_is_made_for() {
    let frames = 200_000;
    for p in presets() {
        let s = p.settings();
        // The bands one by one: a low and a high tone.
        let gap = if p.name.starts_with("Fast") { 14_400 } else { 22_500 };
        let mut key = vec![0.0; frames];
        let hit: Vec<f32> = if s.get(LISTEN_LOW) > 100.0 {
            kick(-3.0, 0.05, SR).iter().enumerate().map(|(i, _)| (0.7 * (0.0245 * i as f64).sin() * (-(i as f64) / 2000.0).exp()) as f32).collect()
        } else {
            kick(0.0, 0.05, SR)
        };
        (0..8).for_each(|i| put(&mut key, gap * i + 1000, &hit));
        let mut duck = Duck::new(SR);
        let mut low = 1.0f32;
        let (mut l, mut r) = (vec![0.1; frames], vec![0.1; frames]);
        let mut open = 0;
        for i in (0..frames).step_by(48) {
            duck.set(&s);
            // Notes a little before the same hits, as near as these steps come.
            if i % gap < 48 {
                duck.note(0.8);
            }
            let song = Song { beat: Some(i as f64 / 22_500.0), tempo: 128.0 };
            duck.process(&mut l[i..(i + 48).min(frames)], &mut r[i..(i + 48).min(frames)], Some([&key[i..(i + 48).min(frames)]; 2]), &song);
            let g = duck.telemetry().gains;
            low = low.min(g[0]).min(g[1]);
            open += usize::from(g == [1.0; 2]);
        }
        println!("{:26} {} ducks, down to {:.1} dB, open {} % of the time", p.name, duck.telemetry().ducks, db(f64::from(low)), open * 4800 / frames);
        assert!(low < 0.8 && duck.telemetry().ducks >= 3 && open > 0, "{}", p.name);
    }
}

#[test]
fn garbage_and_extremes_do_no_lasting_harm() {
    let mut rng = Rng(8);
    let mut duck = Duck::new(44_100.0);
    for round in 0..300 {
        let places: Vec<f32> = PARAMS.iter().map(|_| (0.5 + 0.5 * rng.next()) as f32).collect();
        duck.set(&Settings::from_fn(|i| PARAMS[i].spec.from_normalized(places[i])));
        let mut x: Vec<f32> = (0..700)
            .map(|_| match round % 10 {
                3 if rng.next() > 0.9 => f32::NAN,
                4 => 1e30,
                5 => f32::MAX,
                6 => f32::NEG_INFINITY,
                7 => 1e-42,
                _ => rng.next() as f32,
            })
            .collect();
        let (key, mut r) = (x.clone(), x.clone());
        let beat = [Some(1e18), None, Some(f64::NAN), Some(-3.0), Some(f64::from(round))][round as usize % 5];
        let tempo = [120.0, f64::NAN, 0.0, 1e9, -4.0][round as usize % 5];
        duck.process(&mut x, &mut r, Some([&key, &key[..100]]), &Song { beat, tempo });
        assert!(x.iter().chain(&r).all(|v| v.is_finite()), "round {round}");
    }
    // Afterwards it is itself again.
    duck.set(&Settings::default());
    let mut quiet = vec![0.0; 88_200];
    duck.process(&mut quiet.clone(), &mut quiet, None, &Song::default());
    let dry = sine(300.0, -10.0, 20_000, 44_100.0);
    let (mut l, mut r) = (dry.clone(), dry.clone());
    duck.process(&mut l, &mut r, None, &Song::default());
    let late = duck.latency();
    assert!(l[late..] == dry[..20_000 - late]);
}

#[test]
fn a_reset_duck_is_as_good_as_new() {
    let x = [noise(20_000, -10.0, 1), noise(20_000, -10.0, 2)];
    let mut key = vec![0.0; 20_000];
    put(&mut key, 15_000, &kick(0.0, 0.05, SR));
    let mut duck = Duck::new(SR);
    let s = Settings::default().with(TRIGGER, 2.0);
    let first = run_with(&mut duck, &s, &x, Some(&key), Some(140.0), SR, 100);
    duck.reset();
    assert!(run_with(&mut duck, &s, &x, Some(&key), Some(140.0), SR, 100) == first);
}

#[test]
fn the_window_sees_the_levels_and_the_gains_as_they_passed() {
    let mut key = vec![0.0; 48_000];
    put(&mut key, 24_000, &kick(-6.0, 0.05, SR));
    let mut duck = Duck::new(SR);
    let watch = duck.watch();
    run_with(&mut duck, &Settings::default(), &same(sine(100.0, -12.0, 48_000, SR)), Some(&key), None, SR, 512);
    let past = watch.past();
    assert!(past.abs_diff(240) <= 1, "{past}");
    let all: Vec<_> = (0..past).map(|i| watch.moment(i).unwrap()).collect();
    let max = |f: fn(&duck_engine::watch::Moment) -> f32| all.iter().map(f).fold(0.0, f32::max);
    assert!((db(f64::from(max(|m| m.key))) + 6.0).abs() < 0.5 && (db(f64::from(max(|m| m.input))) + 12.0).abs() < 0.1);
    assert!(all[..115].iter().all(|m| m.gains == [1.0; 2]) && all.iter().any(|m| m.gains[0] == 0.0));
    assert_eq!(duck.telemetry().ducks, 1);
}
