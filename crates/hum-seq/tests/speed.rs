//! Large songs. The limits are far above what it takes, for a busy machine and a build that is not optimized much.

mod common;

use common::*;
use hum_seq::{Event, MachineId, Plan, Player, Sink};
use hum_song::*;
use std::sync::Arc;
use std::time::Instant;

/// Seconds this thread has been computing: other programs may keep the machine busy.
fn computing() -> f64 {
    let stat = std::fs::read_to_string("/proc/thread-self/schedstat").expect("a Linux machine");
    stat.split(' ').next().unwrap().parse::<f64>().unwrap() / 1e9
}

struct Tally(usize);

impl Sink for Tally {
    fn event(&mut self, _machine: MachineId, _event: Event) {
        self.0 += 1;
    }
}

/// 24 lanes of 40 clips of 16 beats each: 960 clips, over 5 minutes. Patterns of 256 rows with 4 tracks, a note and a
/// parameter column in each, a curve, and an envelope on every lane.
fn large() -> Song {
    let mut song = song();
    for lane in 0..24usize {
        let tracks = (0..4).map(|t| {
            let every = |n: usize| (n..256).step_by(6 + t).map(|row| (row, "C-5 v60 D02")).collect::<Vec<_>>();
            let glide = |n: usize| (n..256).step_by(32).map(|row| (row, (row * 200) as u16, row % 64 == 0)).collect::<Vec<_>>();
            track(1, vec![notes(256, &every(lane % 5)), values(at(LEAD, CUTOFF), 256, &glide(t))])
        });
        let pattern = add_pattern(&mut song, 256, tracks.collect());
        let curve = Curve { target: at(BASS, CUTOFF), points: points(&[(0.0, 0.0, Shape::Line), (200.0, 1.0, Shape::Smooth)]) };
        song.pattern_mut(pattern).unwrap().curves.push(curve);
        let clips: Vec<_> = (0..40).map(|n| (pattern, f64::from(n) * 16.0, 16.0, (n as u32 % 4) * 64)).collect();
        add_lane(&mut song, &clips);
        add_envelope(&mut song, EnvTarget::Param(at(BASS, WIDTH)), &[(0.0, 0.0, Shape::Line), (640.0, 1.0, Shape::Line)]);
    }
    song
}

#[test]
fn a_song_of_a_thousand_clips_plays_much_faster_than_it_sounds() {
    let mut song = large();
    let begin = Instant::now();
    let first = plan(&song);
    let compiled = begin.elapsed();

    let mut player = Player::new(first.clone(), RATE);
    let mut tally = Tally(0);
    let seconds = first.length() * 60.0 / 125.0;
    let begin = computing();
    player.play();
    let mut left = (seconds * RATE) as usize;
    while left > 0 {
        left -= player.segment(left.min(256), &mut tally).frames;
    }
    let played = computing() - begin;

    // One note changed: everything else is taken over.
    set_cell(&mut song, 0, 0, 0, "D-5");
    let begin = Instant::now();
    for _ in 0..20 {
        drop(Plan::compile(&song, Some(&first)));
    }
    let edited = begin.elapsed() / 20;
    player.seek(320.0);
    player.segment(256, &mut tally);
    let second = Arc::new(Plan::compile(&song, Some(&first)));
    let begin = Instant::now();
    let old = player.swap_plan(second);
    let swapped = begin.elapsed();
    drop(old);

    println!("{seconds:.0} s of song, {} events: played in {played:.3} s", tally.0);
    println!("compiled in {compiled:?}, after an edit in {edited:?}, swapped in {swapped:?}");
    assert!(seconds > 300.0 && tally.0 > 500_000 && player.lost() == 0);
    assert!(played < seconds / 30.0, "{played} s for {seconds} s");
    assert!(edited.as_secs_f64() < 0.02 && swapped.as_secs_f64() < 0.02, "{edited:?} {swapped:?}");
}

#[test]
fn clips_that_do_not_play_cost_next_to_nothing() {
    let time = |clips: usize| {
        let mut song = one_column(&[(0, "C-5 H44"), (4, "E-5 D01")]);
        let pattern = song.patterns[0].id;
        let later: Vec<_> = (0..clips).map(|n| (pattern, 1000.0 + n as f64 * 2.0, 2.0, 0)).collect();
        add_lane(&mut song, &later);
        Arc::make_mut(&mut song.lanes[0]).clips[0].length = 900.0;
        let mut player = Player::new(plan(&song), RATE);
        let mut tally = Tally(0);
        player.play();
        // The best of a few: other programs run too.
        (0..5)
            .map(|_| {
                let begin = Instant::now();
                for _ in 0..4000 {
                    player.segment(256, &mut tally);
                }
                begin.elapsed().as_secs_f64()
            })
            .fold(f64::INFINITY, f64::min)
    };
    let (few, many) = (time(1), time(20_000));
    println!("{few:.6} s with one clip more, {many:.6} s with 20000");
    assert!(many < few * 5.0 + 0.001, "{few} {many}");
}
