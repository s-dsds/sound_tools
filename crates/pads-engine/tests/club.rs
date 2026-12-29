//! The club kits as Pads plays them: nothing in the sum that is not in the drums, kicks that repeat to
//! the last bit, hats that do not.

use drum_synth::analysis::{band, loudness, onset, peak, rms, to_db};
use pads_engine::{kit_named, Controls, Engine};
use std::sync::Arc;

const RATE: f64 = 48_000.0;
const BLOCK: usize = 240;
const CLUB: [&str; 3] = ["Modern Bass", "Half-Time", "Hard Dance"];

/// Hits of a kit as it comes, as (block of 5 ms, pad, velocity); left and right.
fn play(name: &str, change: impl Fn(&mut Controls), hits: &[(usize, usize, f32)], blocks: usize) -> [Vec<f32>; 2] {
    let ready = kit_named(name).unwrap();
    let mut e = Engine::new(RATE, BLOCK);
    e.controls = ready.bus.on(Controls { volume: 1.0, ..Controls::default() });
    change(&mut e.controls);
    drop(e.set_kit(Arc::new(ready.kit)));
    let mut out = [Vec::new(), Vec::new()];
    for block in 0..blocks {
        hits.iter().filter(|h| h.0 == block).for_each(|h| e.note_on(h.1, h.2));
        e.process(BLOCK);
        let (l, r) = e.bus(0);
        out[0].extend_from_slice(l);
        out[1].extend_from_slice(r);
    }
    out
}

/// Two bars of two steps at 175 bpm, near enough: a sixteenth is 17 blocks.
fn beat() -> Vec<(usize, usize, f32)> {
    let mut hits = Vec::new();
    for bar in 0..2 {
        let at = |step: usize| (bar * 16 + step) * 17;
        hits.extend([(at(0), 0, 1.0), (at(10), 0, 1.0), (at(4), 2, 1.0), (at(12), 2, 1.0), (at(7), 1, 0.3), (at(9), 1, 0.25)]);
        hits.extend((0..16).map(|s| (at(s), 6, if s % 2 == 0 { 0.8 } else { 0.4 })));
    }
    hits
}

#[test]
fn a_club_kit_is_the_sum_of_its_drums_and_nothing_else() {
    for name in CLUB {
        let still = |c: &mut Controls| c.humanize = 0.0;
        let whole = play(name, still, &beat(), 600);
        let mut parts = [vec![0.0f32; whole[0].len()], vec![0.0f32; whole[0].len()]];
        // The hats choke each other but no other pad: pad by pad is all there is to add up.
        for pad in [0, 1, 2, 6] {
            let hits: Vec<_> = beat().into_iter().filter(|h| h.1 == pad).collect();
            for (sum, x) in parts.iter_mut().zip(play(name, still, &hits, 600)) {
                sum.iter_mut().zip(x).for_each(|(s, x)| *s += x);
            }
        }
        for (whole, parts) in whole.iter().zip(&parts) {
            let rest: Vec<f32> = whole.iter().zip(parts).map(|(a, b)| a - b).collect();
            let db = to_db(rms(&rest) / rms(whole));
            println!("{name}: {db:.0} dB that is in no drum");
            assert!(db < -100.0, "{name}: {db:.1} dB of something else");
        }
    }
}

/// The hits of one pad, a whole second apart, as the kit comes.
fn row(name: &str, pad: usize) -> Vec<Vec<f32>> {
    let hits: Vec<_> = (0..8).map(|k| (k * 200, pad, 1.0)).collect();
    play(name, |_| (), &hits, 1600)[0].chunks(200 * BLOCK).map(<[f32]>::to_vec).collect()
}

#[test]
fn kicks_repeat_to_the_last_bit_and_on_time_while_hats_and_snares_do_not() {
    for name in CLUB {
        // Humanize is on in every one of them.
        assert!(kit_named(name).unwrap().bus.humanize > 0.0);
        let kicks = row(name, 0);
        assert!(kicks.iter().all(|k| *k == kicks[0]), "{name}");
        assert!(onset(&kicks[0]) < 10, "{name} begins at {}", onset(&kicks[0]));
        for pad in [2, 6, 8, 10] {
            let hits = row(name, pad);
            assert!(hits.windows(2).all(|h| h[0] != h[1]), "{name} pad {pad}");
        }
        // Nor are the hats alike by chance only in when they come.
        let loud: Vec<f32> = row(name, 6).iter().map(|x| to_db(rms(x))).collect();
        let far = loud.iter().fold(f32::MIN, |a, b| a.max(*b)) - loud.iter().fold(f32::MAX, |a, b| a.min(*b));
        assert!((0.2..3.0).contains(&far), "{name}: hats {loud:.1?}");
    }
}

#[test]
fn kick_and_snare_lead_and_the_rest_lies_under_them() {
    for name in CLUB {
        let ready = kit_named(name).unwrap();
        let loud: Vec<f32> = (0..16)
            .map(|pad| {
                let [l, r] = play(name, |c| c.humanize = 0.0, &[(0, pad, 1.0)], 600);
                let top = to_db(peak(&l).max(peak(&r)));
                assert!(top < -2.0, "{name} {} peaks at {top:.1} dBFS", ready.pads[pad]);
                let sum = |x: &[f32]| 10f32.powf(loudness(x, RATE) / 10.0);
                let lufs = 10.0 * (sum(&l) + sum(&r)).log10();
                println!("{name:<12} {:<18} peak {top:6.1}  loud {lufs:6.1}", ready.pads[pad]);
                lufs
            })
            .collect();
        for (pad, l) in loud.iter().enumerate() {
            assert!(*l <= loud[2] + 0.5 || matches!(pad, 0 | 4 | 5), "{name}: {} is louder than the snare", ready.pads[pad]);
        }
        for pad in [6, 8, 10, 13, 15] {
            assert!(loud[pad] < loud[2] - 3.0, "{name}: {} stands over the snare", ready.pads[pad]);
        }
        let hat = &play(name, |_| (), &[(0, 6, 1.0)], 60)[0];
        assert!(to_db(rms(&band(hat, RATE, 0.0, 500.0)) / rms(hat)) < -35.0, "{name}: a hat with a low end");
    }
}
