//! Patterns in a song: chords that change on the beat, loops, stops and pauses.

use super::patterns::{frame, stage, strokes};
use super::*;

/// Chords for four bars: on a guitar three keys, on a bass its root.
fn changes(kind: Kind) -> [&'static [u8]; 4] {
    if kind.is_guitar() { [&[57, 60, 64], &[55, 59, 62], &[53, 57, 60], &[52, 56, 59]] } else { [&[33], &[38], &[31], &[36]] }
}

/// A downbeat to be let ring, and something in between.
fn downbeats(kind: Kind) -> Groove {
    let (long, short) = if kind.is_guitar() { ("strum", "double") } else { ("finger", "mute") };
    let short = if kind == Kind::Wacka { "stab" } else { short };
    let mut g = pattern(kind, Grid::Eighth, &format!("{long} . {short} . {long} . . {short}"));
    g.steps[0].length = 1.9;
    g
}

/// Strokes of the hand so far, as the display counts them.
fn counted(p: &Stage) -> u8 {
    let mut t = Telemetry::default();
    p.p.show(&mut t);
    t.strokes
}

fn classes(keys: &[u8]) -> u16 {
    keys.iter().fold(0, |m, k| m | 1 << (k % 12))
}

#[test]
fn a_chord_that_changes_on_the_beat_is_struck_once_however_early_the_pattern_runs() {
    for kind in Kind::INSTRUMENTS {
        for (feel, human, bpm) in [(-15.0, 0.0, 97.3), (-25.0, 0.0, 120.0), (-25.0, 1.0, 174.0), (0.0, 1.0, 124.0), (0.0, 0.0, 124.0)] {
            // The old notes end before the new ones start, or after them, or are the same again.
            for (what, same, overlap) in [("another", false, false), ("another, over the old one", false, true), ("the same", true, false)] {
                let chords = changes(kind);
                let chord = |bar: usize| if same { chords[0] } else { chords[bar % 4] };
                let mut p = stage(kind, downbeats(kind), &[("groove_feel", feel), ("play_human", human)]);
                p.bpm = bpm;
                p.chord(chord(0));
                for bar in 1..=8 {
                    let on = frame(4.0 * bar as f64, bpm).ceil() as u64;
                    p.until(on - ms(40.0));
                    let before = counted(&p);
                    p.until(on);
                    if overlap {
                        p.chord(chord(bar)).let_go(chord(bar - 1));
                    } else {
                        p.let_go(chord(bar - 1)).chord(chord(bar));
                    }
                    p.seconds(0.06);
                    let why = format!("{kind:?} {what}, bar {bar}, feel {feel}, human {human}, {bpm} bpm");
                    let (mut hits, from) = ([0; MAX_STRINGS], on - ms(40.0));
                    p.strikes_from(from).iter().for_each(|s| hits[s.1 as usize] += 1);
                    assert!(hits.iter().any(|h| *h > 0) && hits.iter().all(|h| *h <= 1), "{why}: strings struck {hits:?}");
                    assert_eq!(counted(&p).wrapping_sub(before), 1, "{why}: strokes of the hand");
                    assert_eq!(classes(&p.sounding()), classes(chord(bar)), "{why}: {:?} ring", p.sounding());
                    // It is still a note, and not one that was let go with the old keys.
                    p.until(on + (0.6 * frame(1.0, bpm)) as u64);
                    assert_eq!(classes(&p.sounding()), classes(chord(bar)), "{why}, later: {:?} ring", p.sounding());
                }
                p.let_go(chord(8)).seconds(1.0).assert_silent("over");
            }
        }
    }
}

#[test]
fn a_dead_stroke_is_not_struck_again_for_a_new_chord() {
    for (kind, name) in [(Kind::Offbeat, "scratch"), (Kind::Wacka, "scratch"), (Kind::Roots, "ghost")] {
        let mut p = stage(kind, pattern(kind, Grid::Eighth, &format!("{name} . . . . . . .")), &[("groove_feel", -20.0)]);
        let chords = changes(kind);
        p.chord(chords[0]);
        for bar in 1..=4 {
            p.beats(4.0 * bar as f64).let_go(chords[bar - 1]).chord(chords[bar % 4]).seconds(0.05);
            assert_eq!(strokes(&p).len(), bar + 1, "{kind:?} bar {bar}");
        }
    }
}

#[test]
fn a_loop_whose_chord_changes_where_it_starts_over_has_one_downbeat() {
    let kind = Kind::Wacka;
    let mut p = stage(kind, downbeats(kind), &[("groove_feel", -20.0)]);
    let [first, last, ..] = changes(kind);
    let lap = frame(4.0, 120.0) as u64;
    p.chord(first);
    for i in 1..=4u64 {
        // Half a lap on the other chord. The song goes back and the first one comes, all at once.
        p.until(i * lap - lap / 2 + 100).let_go(first).chord(last).until(i * lap);
        p.song = Some(-(i as f64) * 4.0);
        p.let_go(last).chord(first).seconds(0.06);
        let hits = strokes(&p).iter().filter(|t| **t > i * lap - ms(40.0)).count();
        assert_eq!(hits, 1, "lap {i}: {:?}", strokes(&p));
        assert_eq!(classes(&p.sounding()), classes(first), "lap {i}");
    }
}

#[test]
fn a_loop_shorter_than_the_pattern_has_one_downbeat_too() {
    let kind = Kind::Roots;
    // Two bars of sixteenths, and a loop of one.
    let mut words = ["."; 32];
    (words[0], words[16]) = ("finger", "finger");
    for feel in [0.0, -20.0] {
        let mut p = stage(kind, pattern(kind, Grid::Sixteenth, &words.join(" ")), &[("groove_feel", feel)]);
        p.on(33, 0.78);
        for i in 1..=4 {
            p.until(i * 96_000);
            p.song = Some(-(i as f64) * 4.0);
        }
        p.seconds(0.1);
        assert_eq!(strokes(&p).len(), 5, "feel {feel}: {:?}", strokes(&p));
    }
}

#[test]
fn nobody_is_early_who_does_not_run_ahead() {
    let g = pattern(Kind::Roots, Grid::Sixteenth, "finger");
    for feel in [0.0, 2.0] {
        let mut p = stage(Kind::Roots, g, &[("groove_feel", feel), ("play_human", 1.0)]);
        p.on(33, 0.78).beats(16.0);
        let off: Vec<f64> = strokes(&p).iter().enumerate().map(|(i, t)| (*t as f64 - 6000.0 * i as f64) / 48.0).collect();
        assert_eq!(off.len(), 64);
        assert!(off.iter().all(|ms| (0.0..=6.1 + feel as f64).contains(ms)), "feel {feel}: {off:.1?}");
        assert!(off.iter().any(|ms| *ms > 1.0), "but still nobody is a machine");
    }
}

#[test]
fn a_song_that_stops_leaves_a_phrase_where_it_is() {
    // Started by its key, the pattern never followed the song: its end is no reason to jump.
    let g = pattern(Kind::Roots, Grid::Eighth, "finger . . . ghost . . .");
    let play = |stop: bool| {
        let mut p = stage(Kind::Roots, g, &[("groove_sync", 1.0)]);
        p.song = Some(3.3);
        p.until(1000).on(33, 0.78).seconds(1.1);
        if stop {
            p.song = None;
        }
        p.seconds(4.0);
        strokes(&p)
    };
    let all = play(true);
    assert_eq!(all, play(false));
    assert!(all.len() >= 5 && all.iter().all(|t| (t - 1000) % 48_000 <= 1), "{all:?}");
}

#[test]
fn a_double_is_as_long_in_a_pattern_as_from_a_key() {
    let kind = Kind::Offbeat;
    // How long the chord after the scratch rings, in ms.
    let rings = |p: &Stage| {
        let strike = p.notes().first().copied().unwrap().0;
        let ends = |e: &&(u64, Action)| e.0 > strike && matches!(e.1, Action::Damp { .. });
        (p.out.iter().find(ends).unwrap().0 - strike) as f64 / 48.0
    };
    let mut live = Stage::with(kind, &[("play_style", f32::from(style(kind, "double")))]);
    live.chord(&[57, 60, 64]).seconds(1.0);
    let mut song = stage(kind, pattern(kind, Grid::Sixteenth, ". . . . double . . . . . . . . . . ."), &[]);
    song.chord(&[57, 60, 64]).beats(3.0);
    let (live, song) = (rings(&live), rings(&song));
    assert!(live > 55.0 && (live - song).abs() < 8.0, "{song:.0} ms, from a key {live:.0}");
}
