//! What the pieces do, measured: strokes that differ on drums that do not, grains that follow a hand, jingles, claps.

mod common;
use common::*;
use drum_synth::analysis;
use percussion_engine::keys::{Act, Touch, BONGO_HIGH, BONGO_LOW, CONGA, KEYS, QUINTO, TIMBALE_HIGH, TIMBALE_LOW, TUMBA};
use percussion_engine::people::knocks;
use percussion_engine::render::engine;
use percussion_engine::rng::Rng;
use percussion_engine::skin::DRUMS;
use percussion_engine::tambourine::{meetings, How, PAIRS};
use percussion_engine::Patch;

const OPEN: Act = Act::Skin(CONGA, Touch::Open);
const SLAP: Act = Act::Skin(CONGA, Touch::Slap);

/// The strongest frequency within half a semitone of `hz`.
fn pitch(x: &[f32], hz: f64) -> f64 {
    const LEN: usize = 1 << 18;
    let turn = |i: usize| std::f64::consts::TAU * i as f64 / x.len() as f64;
    let mut data: Vec<(f64, f64)> = x.iter().enumerate().map(|(i, v)| (f64::from(*v) * (0.5 - 0.5 * turn(i).cos()), 0.0)).collect();
    data.resize(LEN, (0.0, 0.0));
    analysis::fft(&mut data);
    let bin = |hz: f64| (hz / SR * LEN as f64) as usize;
    let power = |k: &usize| data[*k].0.hypot(data[*k].1);
    let best = (bin(hz * 0.97)..bin(hz * 1.03)).max_by(|a, b| power(a).total_cmp(&power(b))).unwrap();
    best as f64 * SR / LEN as f64
}

/// A shaker, forward and back, with every fourth stroke at `loud`.
fn sixteenths(count: usize, step: f64, loud: f32, soft: f32) -> Vec<(f64, Act, f32)> {
    let act = |i: usize| if i % 2 == 0 { Act::ShakerForward } else { Act::ShakerBack };
    (0..count).map(|i| (i as f64 * step, act(i), if i % 4 == 0 { loud } else { soft })).collect()
}

/// How alike two sounds are, at the best of some shifts: 1 the same.
fn alike(a: &[f32], b: &[f32]) -> f32 {
    let size = |x: &[f32]| x.iter().map(|v| v * v).sum::<f32>().sqrt();
    let product = |p: usize, q: usize| a[p..].iter().zip(&b[q..]).map(|(x, y)| x * y).sum::<f32>().abs();
    (0..200).map(|d| product(d, 0).max(product(0, d))).fold(0.0, f32::max) / (size(a) * size(b))
}

/// Octave bands that hold what is heard of a sound: those within 25 dB of the loudest.
fn apart(a: &[f32], b: &[f32]) -> f32 {
    let (a, b) = (octaves(a), octaves(b));
    let top = a.iter().copied().fold(f32::MIN, f32::max);
    a.iter().zip(&b).filter(|(a, _)| **a > top - 25.0).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max)
}

#[test]
fn two_strokes_differ_and_the_pitch_of_the_drum_stays() {
    let hands = [(TUMBA, 0.8), (CONGA, 0.8), (QUINTO, 0.8), (BONGO_LOW, 0.5), (BONGO_HIGH, 0.5)].map(|(d, s)| (d, Touch::Open, s));
    let sticks = [(TIMBALE_HIGH, Touch::Stick, 0.8), (TIMBALE_LOW, Touch::Stick, 0.8)];
    for (drum, touch, seconds) in hands.into_iter().chain(sticks) {
        let hz = DRUMS[usize::from(drum)].hz;
        let act = Act::Skin(drum, touch);
        let strokes: [_; 10] = std::array::from_fn(|t| (t as f64, act, if t < 8 { 0.75 } else { 0.35 }));
        let all = play(&dry(), 10.0, &strokes);
        let strokes: Vec<&[f32]> = (0..10).map(|i| span(&all, f64::from(i), f64::from(i) + seconds)).collect();
        for x in &strokes {
            let at = pitch(span(x, 0.05, 0.05 + 0.6 * seconds), hz);
            assert!((at / hz - 1.0).abs() < 0.01, "{act:?}: {at} instead of {hz}");
        }
        let apart: Vec<f32> = strokes[..8].windows(2).map(|p| apart(p[0], p[1])).collect();
        println!("{act:?}: two strokes apart by {apart:.1?} dB");
        let mean = apart.iter().sum::<f32>() / apart.len() as f32;
        assert!((1.0..6.0).contains(&mean), "{act:?}: {apart:?}");
        assert!(apart.iter().all(|a| *a < 9.0), "{act:?}: {apart:?}");
    }
}

#[test]
fn without_vary_and_hands_two_strokes_are_the_same() {
    let still = dry().with("vary", 0.0).with("hands", 0.0);
    let x = play(&still, 8.0, &[(0.0, OPEN, 0.8), (4.0, OPEN, 0.8)]);
    let far = span(&x, 0.0, 1.0).iter().zip(span(&x, 4.0, 5.0)).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max);
    assert!(far < 1e-6, "{far}");
}

#[test]
fn an_open_stroke_sings_a_slap_cracks_and_a_closed_slap_ends_the_note() {
    let open = play(&dry(), 2.0, &[(0.0, OPEN, 0.8)]);
    let ring = t60(&open, 170.0, 225.0);
    println!("the open conga rings {ring:.2} s");
    assert!((0.35..0.8).contains(&ring), "{ring}");
    let slap = play(&dry(), 2.0, &[(0.0, SLAP, 0.8)]);
    let (a, b) = (mean_hz(&open), mean_hz(&slap));
    println!("mean frequency: open {a:.0} Hz, slap {b:.0} Hz");
    assert!(b > 2.5 * a);

    // A closed slap on a drum that rings.
    let alone = play(&dry(), 1.0, &[(0.0, OPEN, 0.9)]);
    let stopped = play(&dry(), 1.0, &[(0.0, OPEN, 0.9), (0.15, Act::Skin(CONGA, Touch::Closed), 0.6)]);
    let fall = db(energy(span(&alone, 0.25, 0.4), 150.0, 240.0) / energy(span(&stopped, 0.25, 0.4), 150.0, 240.0).max(1e-12));
    println!("the open note is {fall:.0} dB lower 0.1 s after a closed slap");
    assert!(fall > 20.0);
    // An open stroke on it goes on from what rings, a little of which the hand takes.
    let again = play(&dry(), 1.0, &[(0.0, OPEN, 0.9), (0.15, Act::Skin(CONGA, Touch::Tip), 0.02)]);
    let left = db(energy(span(&again, 0.13, 0.15), 150.0, 240.0) / energy(span(&alone, 0.13, 0.15), 150.0, 240.0));
    assert!(left.abs() < 0.1);
}

#[test]
fn heel_tip_and_bass_are_three_different_things() {
    let one = |touch: Touch, drum: u8| play(&dry(), 1.0, &[(0.0, Act::Skin(drum, touch), 0.7)]);
    let (heel, tip, bass, open) = (one(Touch::Heel, CONGA), one(Touch::Tip, CONGA), one(Touch::Bass, TUMBA), one(Touch::Open, TUMBA));
    let (h, t, b, o) = (mean_hz(&heel), mean_hz(&tip), mean_hz(&bass), mean_hz(&open));
    println!("heel {h:.0} Hz, tip {t:.0} Hz, bass {b:.0} Hz, open tumba {o:.0} Hz");
    assert!(t > 1.3 * h && b < 0.75 * o);
    for x in [&heel, &tip] {
        assert!(analysis::time_to_drop(x, SR, 40.0).unwrap() < 0.12, "a hand lies on it");
    }
}

#[test]
fn force_changes_the_timbre_of_every_key_and_not_only_its_level() {
    let still = dry().with("vary", 0.0);
    for key in &KEYS {
        let share = |v: f32| {
            let x = play(&still, 1.0, &[(0.0, key.act, v)]);
            // What lies above the middle of the loud stroke's own sound.
            (mean_hz(&x), x)
        };
        let ((_, soft), (hz, hard)) = (share(0.25), share(1.0));
        let from = (1.6 * hz).min(9000.0);
        let above = |x: &[f32]| db(energy(x, from, 20_000.0) / energy(x, 20.0, 20_000.0));
        let more = above(&hard) - above(&soft);
        let louder = db(energy(&hard, 20.0, 20_000.0) / energy(&soft, 20.0, 20_000.0));
        println!("{:22} {louder:5.1} dB louder, above {from:5.0} Hz {more:4.1} dB more of it", key.name);
        assert!((9.0..34.0).contains(&louder), "{}: {louder}", key.name);
        assert!(more > 1.0, "{}: {more}", key.name);
    }
}

#[test]
fn shaker_strokes_are_never_the_same_and_always_alike() {
    let x = play(&dry(), 8.0, &[0.0, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0].map(|t| (t, Act::ShakerForward, 0.7)));
    let strokes: Vec<&[f32]> = (0..8).map(|i| span(&x, f64::from(i), f64::from(i) + 0.3)).collect();
    let mean = |list: Vec<f32>| list.iter().sum::<f32>() / list.len() as f32;
    let same: Vec<f32> = strokes.windows(2).map(|p| alike(p[0], p[1])).collect();
    let far: Vec<f32> = strokes.windows(2).map(|p| octaves(p[0]).iter().zip(octaves(p[1])).skip(5).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max)).collect();
    println!("alike {same:.2?}, bands apart {far:.1?} dB, mean frequency {:.0} Hz", mean_hz(strokes[0]));
    assert!(same.iter().all(|c| *c < 0.3));
    assert!(mean(far.clone()) < 2.5 && far.iter().all(|f| *f < 4.5));
    for (act, v) in [(Act::ShakerForward, 0.3), (Act::ShakerForward, 1.0), (Act::ShakerBack, 0.3), (Act::ShakerBack, 1.0)] {
        let hz = mean_hz(&play(&dry(), 0.5, &[(0.0, act, v)]));
        assert!((5500.0..8000.0).contains(&hz), "{act:?} at {v}: {hz}");
    }
}

/// Collisions in each millisecond after strokes at some seconds.
fn grains(strokes: &[(f64, Act, f32)], ms: usize) -> Vec<u32> {
    let mut e = engine(&dry(), SR);
    let mut out = [vec![], vec![]];
    let mut next = strokes.iter().peekable();
    let mut last = 0;
    (0..ms)
        .map(|t| {
            while let Some((_, act, v)) = next.next_if(|s| s.0 * 1000.0 <= t as f64) {
                e.note_on(note(*act), *v);
            }
            go_on(&mut e, 48, 48, &mut out);
            let now = e.collisions() - last;
            last += now;
            now
        })
        .collect()
}

#[test]
fn the_grains_follow_the_hand() {
    let sum = |x: &[u32]| x.iter().sum::<u32>();
    let g = grains(&[(0.0, Act::ShakerForward, 0.8)], 400);
    let at = (0..60).max_by_key(|t| sum(&g[*t..*t + 8])).unwrap() + 4;
    let end = g.iter().rposition(|n| *n > 0).unwrap();
    println!("one stroke: {} collisions, most after {at} ms, the last after {end} ms", sum(&g));
    assert!((6..30).contains(&at), "the turn is where the note is: {at}");
    // The catch is over some 110 ms after the note; the grains lie still 60 ms later.
    assert!(end < 170 && sum(&g) > 150, "{end}");
    // The hand catches the tube: more grains fly again after they had calmed down.
    let (low, catch) = (sum(&g[70..82]), sum(&g[92..112]) * 12 / 20);
    assert!(catch > low, "{low} and then {catch}");
    // An accent is a stronger motion: more grains, not only louder ones.
    let soft = sum(&grains(&[(0.0, Act::ShakerForward, 0.3)], 400));
    assert!(f64::from(sum(&g)) > 1.4 * f64::from(soft), "{soft}");
    // In sixteenths the hand never stops: something moves in every 25 ms.
    let step = 60.0 / 112.0 / 4.0;
    let part = sixteenths(16, step, 0.9, 0.5);
    let g = grains(&part, 2100);
    assert!(g.chunks(25).all(|c| sum(c) > 0), "{:?}", g.chunks(25).map(sum).collect::<Vec<_>>());
}

#[test]
fn forward_and_back_are_two_strokes_and_accents_carry_the_beat() {
    let average = |act: Act| {
        let all: Vec<_> = (0..12).map(|i| (f64::from(i), act, 0.7)).collect();
        let x = play(&dry(), 12.0, &all);
        (mean_hz(&x), energy(&x, 1000.0, 20_000.0))
    };
    let (forward, back) = (average(Act::ShakerForward), average(Act::ShakerBack));
    let louder = db(forward.1 / back.1);
    println!("forward {:.0} Hz, back {:.0} Hz and {louder:.1} dB softer", forward.0, back.0);
    assert!(back.0 < 0.97 * forward.0 && back.0 > 0.85 * forward.0);
    assert!((1.0..6.0).contains(&louder));
    // Sixteenths with accents on the beat: each accent stands out of its neighbours.
    let step = 60.0 / 104.0 / 4.0;
    let part = sixteenths(32, step, 0.85, 0.4);
    let x = play(&dry(), 32.0 * step, &part);
    let power: Vec<f32> = (0..32).map(|i| energy(span(&x, f64::from(i) * step, f64::from(i) * step + 0.06), 1000.0, 20_000.0)).collect();
    for beat in 1..7 {
        let i = beat * 4;
        let over = db(power[i] / (0.5 * (power[i - 1] + power[i + 1])));
        assert!((4.0..20.0).contains(&over), "accent {beat}: {over}");
    }
}

#[test]
fn every_pair_of_jingles_meets_three_to_seven_times() {
    let mut rng = Rng::new(5);
    for i in 0..400 {
        let how = [How::Struck, How::Held, How::Forward, How::Back][i % 4];
        let all = meetings(i % PAIRS, how, 0.1 + 0.9 * (i % 10) as f32 / 9.0, 1.0, &mut rng);
        let real: Vec<_> = all.iter().filter(|m| m.1 > 0.0).collect();
        assert!((3..=7).contains(&real.len()));
        for pair in real.windows(2) {
            let gap = pair[1].0 - pair[0].0;
            assert!((0.0039..0.0151).contains(&gap), "{gap}");
            assert!(pair[1].1 < pair[0].1);
        }
    }
}

#[test]
fn a_tambourine_rings_shimmers_and_is_held() {
    let one = |act: Act| play(&dry(), 1.5, &[(0.0, act, 0.8)]);
    let (open, held, shake) = (one(Act::Tambourine), one(Act::TambourineHeld), one(Act::TambourineShake));
    let (a, b) = (t60(&open, 4000.0, 16_000.0), t60(&held, 4000.0, 16_000.0));
    println!("jingles ring {a:.2} s, held {b:.2} s; hit {:.0} Hz, shaken {:.0} Hz", mean_hz(&open), mean_hz(&shake));
    assert!((0.18..0.40).contains(&a) && b < 0.10);
    // Only a hit has the knock of the frame.
    let knock = |x: &[f32]| db(energy(x, 300.0, 1000.0) / energy(x, 4000.0, 20_000.0));
    assert!(knock(&open) > knock(&shake) + 10.0);
    let skin = play(&dry().with("tambourine_skin", 1.0), 1.5, &[(0.0, Act::Tambourine, 0.8)]);
    assert!(db(energy(&skin, 200.0, 300.0) / energy(&open, 200.0, 300.0)) > 10.0);
}

#[test]
fn a_clap_is_many_hands_and_never_twice_the_same() {
    let mut rng = Rng::new(9);
    let mut seen: Vec<Vec<i32>> = vec![];
    let mut counts = vec![];
    for _ in 0..200 {
        let mut times: Vec<f32> = (0..5).flat_map(|i| knocks(i, 0.8, 0.5, &mut rng)[..3].to_vec()).filter(|k| k.1 > 0.0).map(|k| k.0).collect();
        times.sort_by(f32::total_cmp);
        assert_eq!(times[0], 0.0, "somebody is on time");
        assert!(*times.last().unwrap() < 0.036);
        counts.push(times.len());
        let rounded = times.iter().map(|t| (t * 1e4) as i32).collect();
        assert!(!seen.contains(&rounded));
        seen.push(rounded);
    }
    println!("{} to {} knocks, {:.1} on average", counts.iter().min().unwrap(), counts.iter().max().unwrap(), counts.iter().sum::<usize>() as f32 / 200.0);
    assert!(counts.iter().all(|c| (5..=13).contains(c)));
    let x = play(&dry(), 8.0, &[0.0, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0].map(|t| (t, Act::Claps, 0.85)));
    let claps: Vec<&[f32]> = (0..8).map(|i| span(&x, f64::from(i), f64::from(i) + 0.3)).collect();
    let long: Vec<f64> = claps.iter().map(|c| analysis::time_to_drop(c, SR, 25.0).unwrap()).collect();
    println!("claps last {long:.3?} s to -25 dB; alike {:.2?}", claps.windows(2).map(|p| alike(p[0], p[1])).collect::<Vec<_>>());
    assert!(long.iter().all(|l| (0.018..0.050).contains(l)));
    assert!(claps.windows(2).all(|p| alike(p[0], p[1]) < 0.75));
}

#[test]
fn bells_wood_and_triangle_are_what_they_are() {
    let one = |act: Act| play(&dry(), 4.0, &[(0.0, act, 0.8)]);
    let (mouth, neck) = (one(Act::BellMouth), one(Act::BellNeck));
    assert!(mean_hz(&neck) > 1.25 * mean_hz(&mouth), "the neck is the higher of the two");
    let share = |x: &[f32], hz: f64| db(energy(x, 0.97 * hz, 1.03 * hz) / energy(x, 20.0, 20_000.0));
    assert!(share(&mouth, 561.0) > -6.0 && share(&mouth, 846.0) > -6.0 && share(&one(Act::Clave), 2380.0) > -2.0);
    let (open, held) = (one(Act::TriangleOpen), one(Act::TriangleHeld));
    let (a, b) = (t60(&open, 1000.0, 5000.0), t60(&held, 1000.0, 5000.0));
    println!("triangle {a:.1} s open, {b:.2} s held");
    assert!((1.4..2.8).contains(&a) && b < 0.2);
    // A hand that closes on it stops what rings.
    let x = play(&dry(), 2.0, &[(0.0, Act::TriangleOpen, 0.9), (0.6, Act::TriangleHeld, 0.3)]);
    assert!(db(energy(span(&x, 0.9, 1.0), 1000.0, 20_000.0) / energy(span(&open, 0.9, 1.0), 1000.0, 20_000.0)) < -20.0);
}

#[test]
fn every_sound_is_silent_after_four_seconds_and_about_as_loud_as_the_others() {
    let mut loud = vec![];
    for patch in percussion_engine::factory_patches() {
        for key in &KEYS {
            let mut e = engine(&patch, SR);
            let mut out = [vec![], vec![]];
            e.note_on(note(key.act), 1.0);
            go_on(&mut e, (4.0 * SR) as usize, 512, &mut out);
            let end = out.iter().map(|x| peak(&x[(3.9 * SR) as usize..])).fold(0.0, f32::max);
            assert!(end < 3.2e-5, "{} {}: {end}", patch.name, key.name);
        }
        let step = 60.0 / 104.0 / 4.0;
        let mut part = groove(step);
        part.push((0.0, Act::Tambourine, 0.7));
        part.sort_by(|a, b| a.0.total_cmp(&b.0));
        let x = play(&patch, 32.0 * step, &part);
        loud.push(analysis::loudness(&x, SR));
        println!("{}: {:.1} LUFS, peak {:.1} dB", patch.name, loud.last().unwrap(), analysis::to_db(peak(&x)));
    }
    let (low, high) = loud.iter().fold((f32::MAX, f32::MIN), |(a, b), l| (a.min(*l), b.max(*l)));
    assert!(high - low < 4.0, "{loud:?}");
}

#[test]
fn nothing_clicks_and_open_drums_have_no_dirt_up_high() {
    // A stroke on a drum that rings: the step from frame to frame is no larger than that of the stroke itself.
    let step = |x: &[f32]| x.windows(2).map(|p| (p[1] - p[0]).abs()).fold(0.0, f32::max);
    let still = Patch::init().with("vary", 0.0).with("hands", 0.0);
    for act in [OPEN, SLAP, Act::BellMouth, Act::TriangleOpen, Act::Clave, Act::Skin(TIMBALE_HIGH, Touch::Stick)] {
        let x = play(&still, 0.7, &[(0.0, act, 0.9), (0.3, act, 0.9)]);
        let (first, second) = (step(span(&x, 0.0, 0.2)), step(span(&x, 0.299, 0.5)));
        assert!(second < 1.5 * first, "{act:?}: {first} and {second}");
    }
    // Where a piece falls asleep nothing jumps.
    let x = play(&dry(), 3.0, &[(0.0, OPEN, 1.0)]);
    let end = x.iter().rposition(|v| *v != 0.0).unwrap();
    assert!(x[end].abs() < 2e-5, "{}", x[end]);
    // A drum has nothing up there: what is found would be folded back or cut.
    let x = play(&dry(), 1.0, &[(0.0, OPEN, 1.0)]);
    // Faded in and out, or the cut itself would be found.
    let late = span(&x, 0.05, 1.0);
    let late: Vec<f32> = late.iter().enumerate().map(|(i, v)| v * (std::f32::consts::PI * i as f32 / late.len() as f32).sin().powi(4)).collect();
    let high = db(energy(&late, 9000.0, 20_000.0) / energy(&x, 20.0, 20_000.0));
    println!("open conga after 50 ms: {high:.0} dB above 9 kHz");
    assert!(high < -90.0);
}

#[test]
fn a_drum_sounds_the_same_at_every_rate() {
    for act in [OPEN, SLAP, Act::BellMouth, Act::TriangleOpen, Act::Woodblock, Act::Skin(TUMBA, Touch::Bass)] {
        let bands = |rate: f64| {
            let x = mono(&play_cut(&dry().with("hands", 0.0), rate, 0.5, 512, &[(0.0, Do::Hit(act, 0.9))]));
            // Every second frame of the double rate, after taking away what the lower one cannot hold.
            let x = if rate > 90_000.0 { analysis::band(&x, rate, 20.0, 15_000.0).iter().step_by(2).copied().collect() } else { analysis::band(&x, rate, 20.0, 15_000.0) };
            octaves(&x)
        };
        let (a, b) = (bands(48_000.0), bands(96_000.0));
        let top = a.iter().copied().fold(f32::MIN, f32::max);
        for (i, (a, b)) in a.iter().zip(&b).enumerate().filter(|(_, (a, _))| **a > top - 40.0) {
            assert!((a - b).abs() < 1.5, "{act:?}, octave {i}: {a} and {b}");
        }
    }
}
