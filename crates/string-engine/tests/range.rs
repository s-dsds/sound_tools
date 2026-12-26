//! Every key and every touch: it sounds, and about as loud as the ones beside it.

mod common;
use common::*;
use string_engine::render;
use string_engine::{Kind, Patch};

/// Loudness of keys struck together, with the usual touch.
fn heard(patch: &Patch, keys: &[u8]) -> f64 {
    let sound = render(patch, SR, &notes(keys, 0.05, 1.0, 0.8), 120.0, 0.65);
    loudness(&sound)
}

/// What is above 1.5 kHz, in dB.
fn highs(x: &[f32]) -> f64 {
    let by = 1.0 - (-std::f64::consts::TAU * 1500.0 / SR).exp() as f32;
    let mut low = [0.0f32; 2];
    let over = x.iter().map(|v| {
        low[0] += by * (v - low[0]);
        low[1] += by * (v - low[0] - low[1]);
        v - low[0] - low[1]
    });
    db(rms(&over.collect::<Vec<_>>()))
}

/// What is heard of each key of the range when these are held above it.
fn along(patch: &Patch, above: &[u8]) -> Vec<(u8, f64)> {
    let (low, high) = patch.kind.range();
    (low..=high).map(|key| {
        let chord: Vec<u8> = above.iter().map(|a| key + a).filter(|k| *k <= high).collect();
        (key, heard(patch, &chord))
    }).collect()
}

/// Runs a check for each of these at the same time.
fn each<T: Copy + Send>(all: &[T], check: impl Fn(T) + Sync) {
    std::thread::scope(|scope| {
        all.iter().for_each(|one| {
            let (one, check) = (*one, &check);
            scope.spawn(move || check(one));
        });
    });
}

#[test]
fn every_key_sounds_and_about_as_loud_as_its_neighbours() {
    each(&every_take(), |(kind, take)| {
        // One key and chords; those that reach over the end of the neck are of fewer keys.
        let ways: &[(&[u8], f32)] = if kind.is_guitar() {
            &[(&[0], 0.0), (&[0, 4, 7], 0.0), (&[0, 3, 7, 10], 0.0)]
        } else {
            &[(&[0], 0.0)]
        };
        for (above, mode) in ways {
            let patch = dry_take(kind, take);
            let patch = if kind.is_guitar() { patch.with("chord_keys", *mode) } else { patch };
            let heard = along(&patch, above);
            for pair in heard.windows(2) {
                assert!((pair[1].1 - pair[0].1).abs() < 5.0 && pair[1].1 > -40.0, "{kind:?} {take} {above:?}: {heard:.1?}");
            }
        }
    });
}

#[test]
fn a_harder_touch_is_louder_and_brighter_and_never_something_else() {
    each(&every_take(), |(kind, take)| {
        let patch = dry_take(kind, take);
        // How loud: the hands are asked, not a compressor, nor a wah that opens with the level.
        let bare = (kind == Kind::Wacka).then(|| patch.clone().with("comp_on", 0.0).with("wah_on", 0.0));
        for style in kind.styles() {
            // Most of the highs of a dead note are the skin on the string, which is there at any touch.
            let patch = if style.key == "ghost" { patch.clone().with("play_noise", 0.0) } else { patch.clone() };
            let bright = |x: &[Vec<f32>; 2]| highs(&mono(x)) - db(rms(&mono(x)));
            let ladder: Vec<(f32, f64, f64)> = [0.5, 0.7, 0.93, 0.95, 1.0]
                .map(|velocity| {
                    let play = |patch| render(patch, SR, &styled(kind, style.key, keys(kind), velocity), 120.0, 1.3);
                    let x = play(&patch);
                    (velocity, bare.as_ref().map_or_else(|| loudness(&x), |p| loudness(&play(p))), bright(&x))
                })
                .to_vec();
            let louder = ladder.windows(2).all(|w| w[1].1 > w[0].1 - 0.5) && ladder[4].1 > ladder[1].1;
            assert!(louder, "{kind:?} {take} {}: {ladder:.2?}", style.key);
            // A knock is as bright as the place it is on, slides and hammers have the finger's noise in it.
            // All six strings of a splash and a bass that dives get as much more of the lows, and the foot
            // opens a quack the same way whatever the touch: about even. Harmonics, a chuck, a choked chord and a
            // line under the palm drive the amp, which holds its highs back (0.04 to 0.6 dB), and a slapped string
            // has all its highs at any force.
            let even = if ["splash", "drop", "quack", "choke", "chuck", "harmonic", "line", "slap"].contains(&style.key) { 1.0 } else { 0.0 };
            let brighter = ladder[4].2 > ladder[1].2 - even || ["bow", "knock", "slide", "hammer"].contains(&style.key);
            assert!(brighter, "{kind:?} {take} {}: {ladder:.2?}", style.key);
        }
    });
}

#[test]
fn a_soft_slide_is_soft() {
    each(&every_take(), |(kind, take)| {
        let heard = |style: &str, v: f32| loudness(&render(&dry_take(kind, take), SR, &styled(kind, style, keys(kind), v), 120.0, 1.6));
        let plain = kind.styles()[0].key;
        let (slid, struck) = (heard("slide", 0.8) - heard("slide", 0.35), heard(plain, 0.8) - heard(plain, 0.35));
        assert!(slid > 0.6 * struck, "{kind:?} {take}: {slid:.1} dB between a soft and a usual slide, {struck:.1} of a plain stroke");
    });
}

#[test]
fn the_wheel_always_moves_the_foot() {
    for motion in ["Pedal", "Touch", "Beat", "Strokes", "Groove"] {
        for depth in [0.3, 1.0] {
            let kind = Kind::Wacka;
            let mut patch = dry(kind).pick("wah_motion", motion).with("wah_depth", depth).with("wah_pedal", 0.3);
            patch = patch.pick("play_wheel", "Wah");
            patch.grooves = string_engine::factory_patches(kind)[1].grooves;
            let foot = |wheel: f32| {
                let mut e = string_engine::render::engine(&patch.clone().with("groove_on", 1.0), SR);
                e.transport(110.0, Some(0.0));
                e.mod_wheel(wheel);
                keys(kind).iter().for_each(|k| e.note_on(*k, 0.8));
                let mut sum = 0.0;
                for _ in 0..120 {
                    run(&mut e, 0.01);
                    sum += e.telemetry().wah / 120.0;
                }
                sum
            };
            let at = [0.0, 0.3, 1.0].map(foot);
            assert!(at[1] > at[0] + 0.05 && at[2] > at[1] + 0.05, "{motion}, depth {depth}: the foot is at {at:.2?} on average");
        }
    }
}

#[test]
fn every_pickup_hears_the_top_of_the_neck() {
    let electric = every_take().into_iter().filter(|(kind, _)| *kind != Kind::Upright).collect::<Vec<_>>();
    each(&electric, |(kind, take)| {
        for (i, name) in kind.pickup_names().iter().enumerate() {
            let patch = dry_take(kind, take).with("pickup_select", i as f32);
            let (_, top) = kind.range();
            let heard = |key: u8| loudness(&render(&patch, SR, &notes(&[key], 1.0, 1.0, 0.8), 120.0, 1.0));
            let (middle, top) = (heard(top - 12), heard(top));
            assert!(top > middle - 11.0, "{kind:?} {take}, {name}: the highest note is at {top:.1} LUFS, the one an octave down at {middle:.1}");
        }
    });
}
