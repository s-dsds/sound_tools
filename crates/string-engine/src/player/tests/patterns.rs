//! Patterns, from the player's side: what is struck, when, on which notes.

use super::*;

/// On stage with one pattern that runs with the song from beat 0.
pub(super) fn stage(kind: Kind, groove: Groove, values: &[(&str, f32)]) -> Stage {
    let patch = values.iter().fold(plain(kind).groove(0, groove).with("groove_on", 1.0), |p, (key, v)| p.with(key, *v));
    let mut stage = Stage::new(&patch);
    stage.song = Some(0.0);
    stage
}

fn degrees(degrees: &[Degree]) -> Groove {
    let mut g = Groove::empty();
    g.grid = Grid::Eighth;
    g.len = degrees.len() as u8;
    for (step, degree) in g.steps.iter_mut().zip(degrees) {
        *step = Step { on: true, degree: *degree, ..Step::OFF };
    }
    g
}

pub(super) fn frame(beat: f64, bpm: f64) -> f64 {
    beat * 60.0 / bpm * RATE
}

/// The first strike of every stroke. Strings of one follow each other in a few ms.
pub(super) fn strokes(p: &Stage) -> Vec<u64> {
    let mut all: Vec<u64> = p.strikes().iter().map(|s| s.0).collect();
    all.dedup_by(|b, a| *b - *a < ms(20.0));
    all
}

#[test]
fn every_style_falls_on_the_frame_of_its_step() {
    for kind in Kind::INSTRUMENTS {
        for i in 0..STYLES as u8 {
            let name = kind.styles()[i as usize].key;
            if matches!(name, "tremolo" | "shake") {
                continue;
            }
            let g = pattern(kind, Grid::Sixteenth, &format!("{name} . . . . . . ."));
            let mut p = stage(kind, g, &[("play_slide", 80.0)]);
            p.bpm = 97.0;
            p.on(40, 0.78).beats(10.0);
            let shot = |(t, a): &(u64, Action)| match a {
                Action::Bow { force, .. } if *force > 0.0 => Some(*t),
                Action::Strike { .. } | Action::Knock { .. } => Some(*t),
                _ => None,
            };
            let all: Vec<u64> = p.out.iter().filter_map(shot).collect();
            for beat in [2.0, 4.0, 6.0, 8.0] {
                let on = frame(beat, 97.0);
                let hit = match name {
                    // Something else is on the beat: the end of a slide.
                    "slide" => p.moves().iter().any(|m| {
                        let Landing::Slide(seconds) = m.2 else { return false };
                        (m.0 as f64 + f64::from(seconds) * RATE - on).abs() < ms(2.0) as f64
                    }),
                    _ => all.iter().any(|t| (*t as f64 - on).abs() <= 1.0),
                };
                assert!(hit, "{kind:?} {name} at beat {beat} ({on}): {all:?}");
            }
            p.off(40).seconds(2.0).assert_silent(name);
        }
    }
}

#[test]
fn feel_moves_everything_both_ways_and_swing_every_second_step() {
    let g = pattern(Kind::Roots, Grid::Sixteenth, "finger finger finger finger");
    for (feel, swing) in [(-25.0, 0.0), (18.0, 0.0), (0.0, 1.0), (-25.0, 1.0)] {
        let mut p = stage(Kind::Roots, g, &[("groove_feel", feel), ("groove_swing", swing)]);
        p.until(100).on(33, 0.78).beats(4.1);
        let all = strokes(&p);
        for (i, t) in all[1..].iter().enumerate() {
            let step = i + 1;
            let late = if step % 2 == 1 { f64::from(swing) / 3.0 } else { 0.0 };
            let at = frame(0.25 * (step as f64 + late), 120.0) + f64::from(feel) * 0.001 * RATE;
            assert!((*t as f64 - at).abs() <= 1.0, "feel {feel} swing {swing} step {step}: {t}, not {at}");
        }
    }
}

#[test]
fn a_key_a_little_late_still_gets_its_step_and_one_much_too_late_waits() {
    for kind in Kind::INSTRUMENTS {
        let name = if kind.is_guitar() { "strum" } else { "finger" };
        let g = pattern(kind, Grid::Sixteenth, &format!("{name} . . . . . . ."));
        for (late, plays) in [(1.0, true), (40.0, true), (90.0, false)] {
            let mut p = stage(kind, g, &[]);
            p.beats(2.0).seconds(late * 0.001).on(40, 0.78);
            let pressed = p.now;
            p.seconds(0.2);
            let first = strokes(&p).first().copied();
            assert_eq!(first, plays.then_some(pressed), "{kind:?}: {late} ms late");
            p.beats(4.1);
            assert!(strokes(&p).last().unwrap().abs_diff(frame(4.0, 120.0) as u64) <= 1);
        }
    }
}

#[test]
fn a_chord_that_changes_on_the_beat_is_struck_once_with_all_its_notes() {
    let g = pattern(Kind::Offbeat, Grid::Eighth, "strum .");
    // The keys come one after the other around the step: before it, on both sides, after it.
    for early in [-20.0, -9.0, -4.0, 0.0, 6.0] {
        let mut p = stage(Kind::Offbeat, g, &[]);
        p.chord(&[57, 60, 64]).beats(3.5).let_go(&[57, 60, 64]);
        let start = (frame(4.0, 120.0) + early * 0.001 * RATE) as u64;
        for (i, k) in [55, 59, 62].into_iter().enumerate() {
            p.until(start + i as u64 * ms(6.0)).on(k, 0.78);
        }
        p.beats(4.3);
        let classes = p.sounding().iter().fold(0u16, |m, k| m | 1 << (k % 12));
        assert_eq!(classes, 1 << 7 | 1 << 11 | 1 << 2, "G when {early} ms from the beat: {:?}", p.sounding());
        let mut hits = [0; MAX_STRINGS];
        p.strikes_from(frame(3.8, 120.0) as u64).iter().for_each(|s| hits[s.1 as usize] += 1);
        assert!(hits.iter().all(|h| *h <= 1), "{early}: {hits:?}");
    }
}

#[test]
fn a_loop_of_the_song_plays_every_step_once() {
    let g = pattern(Kind::Roots, Grid::Sixteenth, "finger . ghost . finger finger . .");
    for feel in [-30.0, 0.0, 30.0] {
        let mut p = stage(Kind::Roots, g, &[("groove_feel", feel)]);
        // Two beats around and around. The host cuts its blocks at the end of the loop.
        p.until(100).on(33, 0.78);
        let lap = frame(2.0, 120.0) as u64;
        for i in 1..=6 {
            p.until(i * lap);
            p.song = Some(-(i as f64) * 2.0);
        }
        let count = p.strikes().iter().filter(|s| s.0 > lap / 2 && s.0 <= 5 * lap + lap / 2).count();
        assert_eq!(count, 5 * 4, "feel {feel}: {:?}", strokes(&p));
        p.off(33).seconds(1.0).assert_silent("looped");
    }
}

#[test]
fn a_jump_or_a_new_tempo_is_followed_at_once() {
    let g = pattern(Kind::Offbeat, Grid::Eighth, ". chop");
    let mut p = stage(Kind::Offbeat, g, &[]);
    p.on(57, 0.78).beats(2.0);
    let jump = p.now;
    p.song = Some(7.3 - jump as f64 / RATE * 2.0);
    p.seconds(0.5);
    let on = jump as f64 + frame(0.2, 120.0);
    assert!(strokes(&p).iter().any(|t| (*t as f64 - on).abs() <= 1.0), "7.5 is the next offbeat: {:?} {on}", strokes(&p));
    // Slower from here on.
    let (from, beat) = (p.now, p.song.unwrap() + p.now as f64 / RATE * 2.0);
    p.bpm = 60.0;
    p.song = Some(beat - from as f64 / RATE);
    p.seconds(2.5);
    let next = (beat - 0.5).ceil() + 0.5;
    for i in 0..2 {
        let on = from as f64 + (next + f64::from(i) - beat) * RATE;
        assert!(strokes(&p).iter().any(|t| (*t as f64 - on).abs() <= 1.0), "{:?} {on}", strokes(&p));
    }
}

#[test]
fn degrees_are_those_of_the_chord_that_is_held() {
    use Degree::*;
    let g = degrees(&[Root, Third, Fifth, Seventh, Octave, LowFifth, LowSeventh, Below]);
    let play = |keys: &[u8]| {
        let mut p = stage(Kind::Upright, g, &[]);
        p.chord(keys).beats(3.9);
        p.keys()
    };
    assert_eq!(play(&[36, 39, 43, 46]), [36, 39, 43, 46, 48, 31, 34, 35], "Cm7");
    assert_eq!(play(&[36, 40, 43, 47]), [36, 40, 43, 47, 48, 31, 35, 35], "C major seven");
    // The Chord of Lone Notes is a minor seventh when the instrument is new.
    assert_eq!(play(&[36]), [36, 39, 43, 46, 48, 31, 34, 35]);
}

#[test]
fn a_new_root_counts_from_the_next_step_and_old_keys_come_back() {
    let g = pattern(Kind::Roots, Grid::Eighth, "finger");
    let mut p = stage(Kind::Roots, g, &[]);
    p.on(33, 0.78).beats(0.9).on(31, 0.78).beats(1.9);
    assert_eq!(p.keys(), [33, 33, 31, 31], "the A is still held");
    p.off(31).beats(2.9);
    assert_eq!(p.keys()[4..], [33, 33]);
    p.off(33).beats(6.0);
    assert_eq!(p.keys().len(), 6);
    p.assert_silent("nothing held");
}

#[test]
fn one_key_is_a_chord_for_a_pattern_on_a_guitar() {
    let g = pattern(Kind::Offbeat, Grid::Eighth, ". strum");
    let mut p = stage(Kind::Offbeat, g, &[("chord_quality", 1.0)]);
    p.on(57, 0.78).beats(0.9);
    let classes = p.sounding().iter().fold(0u16, |m, k| m | 1 << (k % 12));
    assert_eq!(classes, 1 << 9 | 1 | 1 << 4, "Am: {:?}", p.sounding());
}

#[test]
fn parts_strokes_and_shifts_of_steps_are_played() {
    use crate::patch::Part;
    let kind = Kind::Wacka;
    let mut g = pattern(kind, Grid::Eighth, "strum strum strum strum line strum");
    g.steps[1].part = Part::High;
    g.steps[2].part = Part::Low;
    g.steps[3].shift = 1;
    (g.steps[4].part, g.steps[4].degree) = (Part::Note, Degree::Fifth);
    g.steps[5].stroke = Stroke::Up;
    let mut p = stage(kind, g, &[("chord_keys", 1.0), ("chord_direction", 2.0)]);
    let mut heard = Vec::new();
    p.on(52, 0.78);
    for i in 0..6 {
        let from = p.now;
        p.beats(0.5 * f64::from(i) + 0.45);
        heard.push(p.notes().iter().filter(|n| n.0 >= from).map(|n| n.1).collect::<Vec<_>>());
    }
    let [all, high, low, shifted, note, up] = &heard[..] else { unreachable!() };
    assert_eq!([low.clone(), high.clone()].concat(), *all, "two halves");
    assert_eq!(*shifted, all.iter().map(|k| k + 1).collect::<Vec<_>>());
    assert_eq!(note.iter().map(|k| k % 12).collect::<Vec<_>>(), [11], "the B of an E chord, alone");
    assert!(up.first() > up.last());
}

#[test]
fn ghosts_have_a_level_of_their_own() {
    let g = pattern(Kind::Roots, Grid::Eighth, "finger ghost");
    let ghost = |ghosts: f32| {
        let mut p = stage(Kind::Roots, g, &[("groove_ghosts", ghosts)]);
        p.on(33, 0.78).beats(0.9);
        p.strikes().get(1).map_or(0.0, |s| s.2.strength)
    };
    assert_eq!(ghost(0.0), 0.0);
    assert!(ghost(0.1) > 0.0 && ghost(0.1) < 0.7 * ghost(0.3) && ghost(0.3) < ghost(0.8));
}

#[test]
fn right_hand_keys_pick_patterns() {
    let kind = Kind::Offbeat;
    let patch = plain(kind).with("play_right_keys", 2.0);
    let patch = patch.groove(0, pattern(kind, Grid::Eighth, "strum .")).groove(2, pattern(kind, Grid::Eighth, ". scratch"));
    let mut p = Stage::new(&patch);
    p.song = Some(0.0);
    p.on(86, 1.0).off(86).on(57, 0.78).beats(1.9);
    assert!(p.keys().is_empty() && strokes(&p).len() == 2, "C only scratches");
    p.on(84, 1.0).off(84).beats(3.9);
    assert!(!p.keys().is_empty() && strokes(&p).len() == 4);
    p.on(95, 1.0).off(95).beats(6.0);
    assert_eq!(strokes(&p).len(), 4, "stopped");
    p.off(57).seconds(0.5).assert_silent("patterns");
}

#[test]
fn without_a_song_a_phrase_starts_with_its_key_and_keeps_its_pulse_through_chord_changes() {
    let g = pattern(Kind::Offbeat, Grid::Eighth, "strum scratch");
    let mut p = stage(Kind::Offbeat, g, &[]);
    p.song = None;
    p.until(12_345).on(57, 0.78).seconds(0.9).off(57).seconds(0.03).on(55, 0.78).seconds(0.5);
    let all = strokes(&p);
    // The key that came late for a step had it at once; else all are half a beat apart.
    assert_eq!(all[0], 12_345);
    let on: Vec<_> = all.iter().filter(|t| (*t - 12_345) % 12_000 <= 1).collect();
    assert_eq!(on.len(), 6, "{all:?}");
    // After a real pause it starts over.
    p.off(55).seconds(2.0123).on(57, 0.78);
    let start = p.now;
    p.seconds(0.1);
    assert_eq!(p.strikes_from(start)[0].0, start);
}

#[test]
fn a_walk_is_four_to_the_bar_and_the_same_every_time() {
    let walk = |from: f64| {
        let mut g = Groove::empty();
        (g.grid, g.len) = (Grid::Eighth, 2);
        g.steps[0] = Step { on: true, degree: Degree::Walk, length: 1.9, ..Step::OFF };
        let mut p = stage(Kind::Upright, g, &[]);
        p.song = Some(from);
        p.on(33, 0.78).beats(15.9);
        p.notes()
    };
    let line = walk(0.0);
    assert_eq!(line.len(), 16);
    assert!(line.windows(2).all(|w| (w[1].0 - w[0].0).abs_diff(24_000) <= 1));
    assert!(line.windows(2).all(|w| w[1].1.abs_diff(w[0].1) <= 7 && w[1].1 != w[0].1), "{line:?}");
    assert_eq!(line[0].1 % 12, 9, "the root is on the one");
    assert_eq!(line, walk(0.0));
    let keys = |l: &[(u64, u8)]| l.iter().map(|n| n.1).collect::<Vec<_>>();
    assert_eq!(keys(&walk(8.0))[..8], keys(&line)[8..], "a place in the song sounds the same however one gets there");
}

#[test]
fn a_walk_goes_on_when_the_chord_changes() {
    let mut g = Groove::empty();
    (g.grid, g.len) = (Grid::Eighth, 2);
    g.steps[0] = Step { on: true, degree: Degree::Walk, length: 1.9, ..Step::OFF };
    for (from, to) in (34..40).flat_map(|from| (31..38).map(move |to| (from, to))) {
        for beat in [2.0, 3.0, 4.0] {
            let mut p = stage(Kind::Upright, g, &[]);
            // The new chord comes a little late, on a step that was struck already.
            p.on(from, 0.78).beats(beat + 0.02).off(from).on(to, 0.78).beats(beat + 4.9);
            // What was put right on the beat of the change is one note, struck again or not.
            let mut all = p.notes();
            all.extend(p.moves().iter().map(|m| (m.0, m.1)));
            all.sort_by_key(|n| n.0);
            let mut line: Vec<(i64, u8)> = Vec::new();
            for (t, key) in all {
                let at = (t as f64 / 24_000.0 + 0.2) as i64;
                line.retain(|(beat, _)| *beat != at);
                line.push((at, key));
            }
            assert!(line.windows(2).all(|w| w[0].1 != w[1].1), "{from} to {to} on {beat}: {line:?}");
        }
    }
}

#[test]
fn the_foot_follows_the_line_of_the_pattern() {
    let kind = Kind::Wacka;
    let mut g = pattern(kind, Grid::Eighth, "scratch . scratch .");
    for (step, wah) in g.steps.iter_mut().zip([0.0, 1.0, 0.25, 0.75]) {
        step.wah = wah;
    }
    let mut p = stage(kind, g, &[("wah_motion", 4.0), ("wah_depth", 1.0), ("wah_foot", 30.0)]);
    p.until(10).on(57, 0.78).beats(3.9);
    let foot = |(t, a): &(u64, Action)| if let Action::Foot { to, .. } = a { Some((*t, *to)) } else { None };
    let feet: Vec<_> = p.out.iter().filter_map(foot).filter(|f| f.0 > 100).collect();
    assert_eq!(feet.iter().map(|f| f.1).collect::<Vec<_>>(), [1.0, 0.25, 0.75, 0.0, 1.0, 0.25, 0.75]);
    assert!(feet.iter().enumerate().all(|(i, f)| f.0.abs_diff((i as u64 + 1) * 12_000) <= 1), "also on steps that rest");
}

/// From a frame on: the strings struck as notes, and those of them that were struck dead after that, in ms.
fn notes_and_scratched_over(p: &Stage, from: u64) -> (Vec<u8>, Vec<(u8, u64)>) {
    let (mut stopped, mut notes, mut over) = ([false; MAX_STRINGS], Vec::new(), Vec::new());
    for (t, a) in &p.out {
        match *a {
            Action::Stop { string, .. } => stopped[string as usize] = true,
            Action::Damp { string, .. } => stopped[string as usize] = false,
            Action::Strike { string, .. } if *t >= from => match (stopped[string as usize], notes.contains(&string)) {
                (true, false) => notes.push(string),
                (false, true) => over.push((string, (*t - from) / ms(1.0))),
                _ => {}
            },
            _ => {}
        }
    }
    notes.sort_unstable();
    (notes, over)
}

/// A double on beat 1 and nothing else.
fn double(bpm: f64, values: &[(&str, f32)]) -> Stage {
    let mut p = stage(Kind::Offbeat, pattern(Kind::Offbeat, Grid::Sixteenth, ". . . . double . . . . . . . . . . ."), values);
    p.bpm = bpm;
    p
}

#[test]
fn a_key_that_comes_late_in_a_double_does_not_bring_its_scratch_down_on_the_chord() {
    // The scratch is over and the chord is about to come up, as another key makes it another chord.
    let mut p = double(240.0, &[("chord_strum", 60.0), ("groove_feel", -30.0)]);
    let on = frame(1.0, 240.0) as u64 - ms(30.0);
    p.on(57, 0.78).until(on + ms(50.0)).on(62, 0.78).seconds(0.2);
    let (notes, over) = notes_and_scratched_over(&p, on);
    assert!(notes.len() == 2 && over.is_empty(), "strings {notes:?} play the chord, struck dead after that: {over:?}");
}

#[test]
fn a_double_is_first_a_scratch_and_then_a_chord_whenever_its_keys_come() {
    let mut joined = 0;
    for bpm in [90.0, 170.0, 240.0, 300.0] {
        for (strum, feel) in [1.0, 9.0, 60.0, 200.0].into_iter().flat_map(|s| [-40.0, -25.0, 0.0, 20.0].map(|f| (s, f))) {
            for late in (0..100).step_by(3) {
                let mut p = double(bpm, &[("chord_strum", strum), ("groove_feel", feel)]);
                let on = (frame(1.0, bpm) + f64::from(feel) * 48.0) as u64;
                p.chord(&[57, 60, 64]).until(on + ms(f64::from(late)));
                let strokes = p.p.strokes;
                p.let_go(&[57, 60, 64]).chord(&[58, 62, 65]);
                if p.p.strokes != strokes {
                    // So late that it is a stroke of its own.
                    continue;
                }
                joined += 1;
                p.seconds(0.4);
                let (notes, over) = notes_and_scratched_over(&p, on);
                let who = format!("{bpm} a minute, strum {strum} ms, feel {feel} ms, keys {late} ms late");
                assert!(notes.len() >= 3 && over.is_empty(), "{who}: {notes:?}, dead after that {over:?}");
            }
        }
    }
    assert!(joined > 1000, "{joined}");
}
