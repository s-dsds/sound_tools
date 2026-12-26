//! Dubwise as a host hears it: a wire where it is a wire, and the pads of the desk on every factory sound.

mod common;
#[allow(dead_code)]
#[path = "../examples/common/song.rs"]
mod song;

use amp_kit::Category::{Echoes, Spaces};
use common::*;
use string_engine::params::knobs;
use string_engine::render::{effect, engine, Move};
use string_engine::rigs::rigs;
use string_engine::{factory_patches, Kind, Patch, Rig};

type Sound = [Vec<f32>; 2];

fn init() -> Patch {
    Patch::init(Kind::Dubwise)
}

/// Nothing but a cable.
fn wire() -> Patch {
    let mut p = init();
    let mut board = p.board();
    board.rig = Rig::straight();
    p.set_board(&board);
    p
}

/// The factory sounds, and the rigs of the shop, in which echoes and spaces stand in the row.
fn all() -> Vec<Patch> {
    let shop = rigs().iter().map(|r| {
        let mut p = Patch::named(Kind::Dubwise, r.name(), "Shop");
        p.set_board(&r.board);
        p
    });
    factory_patches(Kind::Dubwise).iter().cloned().chain(shop).collect()
}

/// Whether anything of this kind is on and heard.
fn has(p: &Patch, what: &[amp_kit::Category]) -> bool {
    let (knobs, heard) = (knobs(&p.values), p.rig.plan().heard);
    (0..knobs.len()).any(|i| knobs[i][0] >= 0.5 && heard[i] && p.rig.device(i).is_some_and(|m| what.contains(&m.category)))
}

fn go(p: &Patch, x: &Sound, moves: &[(f64, &str, f32)], seconds: f64) -> Sound {
    let moves: Vec<Move> = moves.iter().map(|(at, key, v)| Move::new(*at, key, *v)).collect();
    effect(p, SR, [&x[0], &x[1]], song::BPM, &moves, seconds)
}

fn both(x: Vec<f32>) -> Sound {
    [x.clone(), x]
}
fn sine(hz: f64, level: f32, seconds: f64) -> Sound {
    both((0..(seconds * SR) as usize).map(|i| level * (std::f64::consts::TAU * hz * i as f64 / SR).sin() as f32).collect())
}
/// Somewhere between two times, on both sides.
fn at(x: &Sound, from: f64, to: f64) -> Sound {
    [part(&x[0], from, to).to_vec(), part(&x[1], from, to).to_vec()]
}
fn level(x: &Sound) -> f64 {
    db(((rms(&x[0]).powi(2) + rms(&x[1]).powi(2)) * 0.5).sqrt())
}
fn finite(x: &Sound) -> bool {
    x.iter().flatten().all(|x| x.is_finite())
}
/// Runs the pieces side by side: some of this takes a while.
fn each(patches: Vec<Patch>, test: impl Fn(&Patch) -> Result<(), String> + Sync) {
    let next = std::sync::atomic::AtomicUsize::new(0);
    let wrong = std::sync::Mutex::new(Vec::new());
    std::thread::scope(|s| {
        for _ in 0..3 {
            s.spawn(|| {
                while let Some(p) = patches.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) {
                    if let Err(e) = test(p) {
                        wrong.lock().unwrap().push(format!("{} / {}: {e}", p.category, p.name));
                    }
                }
            });
        }
    });
    let wrong = wrong.into_inner().unwrap();
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn with_a_cable_for_a_rig_it_is_a_wire() {
    let x = song::track("mix", SR, 6.0).unwrap();
    let y = go(&wire(), &x, &[], 6.0);
    let off: Vec<f32> = x.iter().flatten().zip(y.iter().flatten()).map(|(a, b)| a - b).collect();
    assert!(db(rms(&off)) < -120.0, "{:.1}", db(rms(&off)));
    assert_eq!(engine(&wire(), SR).latency(), 32);
}

#[test]
fn how_a_host_cuts_its_blocks_changes_nothing() {
    let x = song::track("mix", SR, 4.0).unwrap();
    each(all(), |p| {
        let whole = go(p, &x, &[], 4.0);
        let (mut e, mut y, mut rng) = (engine(p, SR), x.clone(), Rng(9));
        e.transport(song::BPM, Some(0.0));
        let mut done = 0;
        while done < y[0].len() {
            let n = (1 + rng.below(700) as usize).min(y[0].len() - done);
            let [l, r] = &mut y;
            e.process(&mut l[done..done + n], &mut r[done..done + n]);
            done += n;
        }
        let late = e.latency();
        let same = (0..2).all(|c| y[c][late..] == whole[c][..whole[c].len() - late]);
        same.then_some(()).ok_or_else(|| "not the same".into())
    });
}

#[test]
fn nothing_in_nothing_out_and_it_goes_to_sleep_and_wakes_up() {
    each(all(), |p| {
        let mut e = engine(p, SR);
        let silent = run(&mut e, 0.5);
        if !silent.iter().flatten().all(|x| *x == 0.0) || !e.is_idle() {
            return Err("it is not silent by itself".into());
        }
        let x = song::track("snare", SR, 1.0).unwrap();
        let mut first = x.clone();
        let [l, r] = &mut first;
        e.process(l, r);
        if peak(&first[0]) < 0.05 {
            return Err(format!("nothing is heard: {:.3}", peak(&first[0])));
        }
        until_idle(&mut e, 60.0).ok_or("it rings for ever")?;
        let mut again = x.clone();
        let [l, r] = &mut again;
        e.process(l, r);
        // What sweeps is somewhere else by then.
        let off = (level(&again) - level(&first)).abs();
        (off < 7.0).then_some(()).ok_or_else(|| format!("{off:.1} dB off after a sleep"))
    });
}

#[test]
fn what_is_no_sound_does_not_stay_in_it() {
    let clean = song::track("skank", SR, 3.0).unwrap();
    let mut x = clean.clone();
    for (i, bad) in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 1e30, f32::NAN].into_iter().enumerate() {
        x[i % 2][30_000 + 7 * i] = bad;
    }
    each(all(), |p| {
        let y = go(p, &x, &[], 12.0);
        if !finite(&y) {
            return Err("it is in there".into());
        }
        // One sample of 30 dB is a loud click, but that is all there is of it later.
        let (after, usual) = (level(&at(&y, 9.0, 12.0)), level(&at(&go(p, &clean, &[], 12.0), 9.0, 12.0)));
        (after < usual.max(-60.0) + 6.0).then_some(()).ok_or_else(|| format!("{after:.1} dB are left, {usual:.1} usually"))
    });
}

/// Where the dry sound of a click at 1 s comes out, and how loud its first half millisecond is.
fn dry(p: &Patch, moves: &[(f64, &str, f32)], start: Option<usize>) -> (usize, f64) {
    let mut x = [vec![0.0; 72_000], vec![0.0; 72_000]];
    x.iter_mut().for_each(|x| x[48_000] = 1.0);
    let y = go(p, &x, moves, 1.5);
    let start = start.unwrap_or_else(|| {
        let most = peak(&y[0][47_990..48_480]) as f32;
        (47_990..48_480).find(|i| y[0][*i].abs() > 0.2 * most).unwrap_or(48_000)
    });
    (start, peak(&y[0][start..start + 24]).max(peak(&y[1][start..start + 24])))
}

#[test]
fn drop_takes_the_dry_sound_away() {
    each(all(), |p| {
        let (start, open) = dry(p, &[], None);
        let (_, dropped) = dry(p, &[(0.5, "desk_drop", 1.0)], Some(start));
        let (_, back) = dry(p, &[(0.2, "desk_drop", 1.0), (0.5, "desk_drop", 0.0)], Some(start));
        if open < 5e-4 {
            return Err(format!("there is no dry sound: {open:.3}"));
        }
        if db(dropped / open) > -34.0 {
            return Err(format!("{:.1} dB of it are left", db(dropped / open)));
        }
        (db(back / open).abs() < 1.0).then_some(()).ok_or_else(|| format!("it comes back with {:.1} dB", db(back / open)))
    });
}

#[test]
fn after_a_drop_echoes_and_springs_ring_on() {
    let x = song::track("skank", SR, 4.0).unwrap();
    each(all().into_iter().filter(|p| has(p, &[Echoes, Spaces])).collect(), |p| {
        // Sends that are closed as it stands ring with what was thrown.
        let throw = [(1.0, "throw", 1.0), (3.9, "throw", 0.0)];
        let ringing = |more: &[(f64, &str, f32)]| level(&at(&go(p, &x, &[&throw[..], more].concat(), 6.0), 4.02, 4.6));
        let (free, dropped) = (ringing(&[]), ringing(&[(3.95, "desk_drop", 1.0)]));
        ((free - dropped).abs() < 2.5).then_some(()).ok_or_else(|| format!("{free:.1} dB, and {dropped:.1} after a drop"))
    });
}

#[test]
fn throw_and_drop_together_leave_what_is_thrown() {
    each(all().into_iter().filter(|p| has(p, &[Echoes])).collect(), |p| {
        let moves = [(0.4, "desk_drop", 1.0), (0.5, "throw", 1.0)];
        let (start, open) = dry(p, &[], None);
        let (_, thrown) = dry(p, &moves, Some(start));
        if db(thrown / open) > -34.0 {
            return Err(format!("{:.1} dB of the dry sound are left", db(thrown / open)));
        }
        let snare = song::track("snare", SR, 1.0).unwrap();
        let echo = level(&go(p, &snare, &[(0.0, "desk_drop", 1.0), (0.0, "throw", 1.0)], 3.0));
        (echo > level(&snare) - 26.0).then_some(()).ok_or_else(|| format!("the echo is not heard: {echo:.1} dB"))
    });
}

#[test]
fn what_is_held_goes_on_for_two_minutes() {
    let x = song::track("mix", SR, 4.0).unwrap();
    each(factory_patches(Kind::Dubwise).iter().filter(|p| has(p, &[Echoes])).cloned().collect(), |p| {
        let moves = [(0.5, "throw", 1.0), (3.9, "throw", 0.0), (3.9, "desk_hold", 1.0), (124.0, "desk_hold", 0.0)];
        let y = go(p, &x, &moves, 154.0);
        // Long enough for whatever sweeps on the way out.
        let (first, last) = (level(&at(&y, 14.0, 44.0)), level(&at(&y, 94.0, 124.0)));
        if first < -60.0 {
            return Err(format!("nothing is held: {first:.1} dB"));
        }
        if (last - first).abs() > 0.5 {
            return Err(format!("{first:.2} dB become {last:.2}"));
        }
        let left = level(&at(&y, 150.0, 154.0));
        (left < last - 30.0).then_some(()).ok_or_else(|| format!("{left:.1} dB are left of {last:.1}"))
    });
}

#[test]
fn a_held_chop_with_long_silence_around_it_does_not_fall_asleep() {
    let mut p = init();
    let echo = (0..12).find(|i| p.rig.device(*i).is_some_and(|m| m.category == Echoes)).unwrap();
    let time = p.rig.device(echo).unwrap().knob("time").unwrap();
    let mut board = p.board();
    board.knobs[echo][time + 1] = 1.0;
    board.set(echo, "free", 2000.0);
    p.set_board(&board);
    let x = song::track("snare", SR, 0.4).unwrap();
    let moves = [(0.0, "throw", 1.0), (0.45, "throw", 0.0), (0.5, "desk_hold", 1.0)];
    let y = go(&p, &x, &moves, 60.0);
    let (first, last) = (peak(part(&y[0], 3.0, 5.0)), peak(part(&y[0], 57.0, 59.0)));
    assert!(first > 0.02 && (db(last) - db(first)).abs() < 1.0, "{first} {last}");
}

/// The largest corner in a low tone.
fn corner(x: &[f32]) -> f32 {
    x.windows(3).map(|w| (w[2] - 2.0 * w[1] + w[0]).abs()).fold(0.0, f32::max)
}

#[test]
fn no_pad_clicks() {
    let x = sine(80.0, 0.25, 6.0);
    each(all(), |p| {
        for pad in ["desk_drop", "desk_hold", "throw", "desk_hand1", "desk_hand2"] {
            let y = go(p, &x, &[(3.0031, pad, 1.0), (4.0047, pad, 0.0)], 6.0);
            let usual = corner(part(&y[0], 2.0, 3.0)).max(corner(part(&y[0], 3.5, 4.0))).max(corner(part(&y[0], 5.0, 6.0)));
            let most = corner(part(&y[0], 2.99, 3.1)).max(corner(part(&y[0], 3.99, 4.1)));
            // A click of 1 % has a corner of 1e-2. A knob with steps goes through all of them on the way.
            let steps = p.name == "Big Knob" && pad == "desk_hand1";
            if most > 3.0 * usual + if steps { 9e-3 } else { 4e-3 } {
                return Err(format!("{pad}: {most:.4}, usually {usual:.4}"));
            }
        }
        Ok(())
    });
}

#[test]
fn a_kick_is_heard_where_there_are_springs() {
    each(factory_patches(Kind::Dubwise).to_vec(), |p| {
        let heard = p.rig.plan().heard;
        let springs = (0..12).any(|i| heard[i] && p.rig.device(i).is_some_and(|m| m.key == "spring" || m.key == "three_heads"));
        let y = go(p, &[vec![], vec![]], &[(0.5, "desk_kick", 1.0), (0.6, "desk_kick", 0.0)], 2.0);
        let loud = peak(part(&y[0], 0.5, 2.0));
        if springs { (0.05..0.7).contains(&loud) } else { loud == 0.0 }.then_some(()).ok_or_else(|| format!("{loud:.3}"))
    });
}

#[test]
fn both_hands_have_something_to_move() {
    let x = song::track("mix", SR, 5.0).unwrap();
    each(factory_patches(Kind::Dubwise).to_vec(), |p| {
        // What moves an echo is heard only when there is one.
        let throw = [(0.5, "throw", 1.0), (2.0, "throw", 0.0)];
        let still = go(p, &x, &throw, 5.0);
        for hand in ["desk_hand1", "desk_hand2"] {
            let y = go(p, &x, &[&throw[..], &[(0.0, hand, 1.0)]].concat(), 5.0);
            let off: Vec<f32> = y.iter().flatten().zip(still.iter().flatten()).map(|(a, b)| a - b).collect();
            if db(rms(&off)) < level(&still) - 36.0 {
                return Err(format!("{hand} moves {:.1} dB of {:.1}", db(rms(&off)), level(&still)));
            }
            if peak(&y[0]) > 1.6 {
                return Err(format!("{hand} gets as loud as {:.2}", peak(&y[0])));
            }
        }
        Ok(())
    });
}

#[test]
fn the_picture_of_a_drop_is_what_a_drop_does() {
    let p = init();
    let (dropped, thrown) = (p.rig.dropped(&knobs(&p.values)), p.rig.thrown());
    let name = |i: usize| p.rig.cables[i].map(|c| (c.from, c.to));
    use string_engine::rig::End::{Box, Input, Output};
    let closed: Vec<_> = (0..24).filter(|i| dropped.cables[*i]).filter_map(name).collect();
    assert_eq!(closed, [(Input(0), Output)]);
    let open: Vec<_> = (0..24).filter(|i| thrown[*i]).filter_map(name).collect();
    assert_eq!(open, [(Box(0), Box(1))]);
    assert_eq!(dropped.boxes, [false; 12]);
    // Without echo and springs it is the way in.
    assert!(wire().rig.dropped(&knobs(&wire().values)).cables[0]);
}

#[test]
fn the_host_is_told_how_long_it_rings() {
    let x = song::track("mix", SR, 3.0).unwrap();
    each(all(), |p| {
        let mut e = engine(p, SR);
        e.transport(song::BPM, Some(0.0));
        let Some(tail) = e.tail() else {
            return Err("it says for ever".into());
        };
        // What is closed as it stands may have been thrown a moment ago.
        let y = go(p, &x, &[(0.0, "throw", 1.0), (3.0, "throw", 0.0)], 3.0 + tail + 1.0);
        let (loud, left) = (level(&at(&y, 0.0, 3.0)), level(&at(&y, 3.0 + tail, 4.0 + tail)));
        if left > loud - 60.0 {
            return Err(format!("{:.1} dB are left after {tail:.1} s", left - loud));
        }
        // Not ten times as long as it takes, either.
        let half = level(&at(&y, 3.0 + 0.1 * tail, 4.0 + 0.1 * tail));
        (tail < 1.0 || half > loud - 75.0).then_some(()).ok_or_else(|| format!("{tail:.1} s are far too long"))
    });
    let held = init().with("desk_hold", 1.0);
    assert_eq!((engine(&wire(), SR).tail(), engine(&held, SR).tail()), (Some(0.0), None));
}

#[test]
fn tempo_and_place_in_the_song_get_to_the_echoes() {
    let p = factory_patches(Kind::Dubwise).iter().find(|p| p.name == "Dub Station").unwrap();
    let x = song::track("snare", SR, 1.0).unwrap();
    let play = |bpm: f64| effect(p, SR, [&x[0], &x[1]], bpm, &[], 3.0);
    assert!(play(76.0) != play(120.0));
}

/// Everything in it that echoes and rings and nothing else: what is left when the dry sound is dropped.
fn wet(p: &Patch, x: &Sound, seconds: f64) -> Sound {
    go(p, x, &[(0.0, "desk_drop", 1.0)], seconds)
}

#[test]
fn turning_it_on_makes_no_track_louder_and_leaves_the_lows_alone() {
    let tracks = ["mix", "drums", "bass", "skank"].map(|name| (name, song::track(name, SR, 7.0).unwrap()));
    each(factory_patches(Kind::Dubwise).to_vec(), |p| {
        let (mut line, mut wrong) = (format!("{:16}", p.name), Vec::new());
        for (name, x) in &tracks {
            let y = go(p, x, &[], 7.0);
            let louder = loudness(&y) - loudness(x);
            let lows = between(&y, 30.0, 110.0) - between(x, 30.0, 110.0);
            let wet = level(&wet(p, x, 7.0)) - level(x);
            line += &format!(" | {name} {louder:5.2} low {lows:5.2} wet {wet:5.1} peak {:4.2}", peak(&y[0]).max(peak(&y[1])));
            // A single track may drown a little: that is what some are for. A mix may not.
            let most = if *name == "skank" { 2.6 } else { 1.05 };
            if !(-2.1..most).contains(&louder) {
                wrong.push(format!("{name} is {louder:.2} dB louder"));
            }
            if *name != "skank" && lows.abs() > 1.5 {
                wrong.push(format!("the lows of {name} are {lows:.2} dB louder"));
            }
        }
        println!("{line}");
        if wrong.is_empty() { Ok(()) } else { Err(wrong.join(", ")) }
    });
}
