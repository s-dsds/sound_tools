//! The walking bass: four notes to the bar that lead somewhere.
//!
//! A bar starts on the root (now and then in another octave), has a chord note on the third beat
//! and a half step into the next bar's root on the fourth; the second beat joins them by steps.
//! Every bar is worked out by itself from its number, the chord and the seed, so a place in the
//! song always walks the same way however playback got there. The next chord cannot be known; the
//! line leads to the root of this one, and a half step also leads on when the chord then changes.

use super::chords::Chord;
use super::random::Dice;
use crate::patch::Degree;

/// Beats of a bar.
pub const BAR: i64 = 4;

/// What a walk is over.
#[derive(Clone, Copy, Debug)]
pub struct Ground {
    pub chord: Chord,
    /// The key of its root that was asked for.
    pub root: u8,
    /// Lowest and highest key to use.
    pub range: (u8, u8),
    pub seed: u32,
}

impl Ground {
    /// Whether the line may go there: near the root, and not out of the instrument.
    fn may(&self, key: i16) -> bool {
        (i16::from(self.range.0)..=i16::from(self.range.1)).contains(&key) && (key - i16::from(self.root)).abs() <= 17
    }

    /// The root this bar starts on.
    fn start(&self, bar: i64) -> i16 {
        let root = i16::from(self.root);
        let dice = Dice::new(self.seed, bar);
        // Mostly where the key is. Every few bars from the octave: up from a low root, down from
        // a high one, never two bars in a row or the line would sit up there.
        let other = if root + 12 <= 50 { root + 12 } else { root - 12 };
        let away = bar.rem_euclid(2) == 1 && dice.happens(1, 0.4);
        if away && self.may(other) { other } else { root }
    }

    /// Where the third beat of a bar goes, in semitones from its root `start`, on the way to
    /// `next`. Into another octave it goes that way. Otherwise up to the third or the fifth, or
    /// down to the fifth or the seventh: each phrase of four bars has all of them in an order of
    /// its own, or the line would find one nice way and never leave it.
    fn aim(&self, bar: i64, start: i16, next: i16) -> std::ops::RangeInclusive<i16> {
        match next - start {
            1.. => return 6..=11,
            ..=-1 => return -8..=-4,
            0 => {}
        }
        let mut ways = [3..=5, 6..=8, -6..=-4, -3..=-1];
        let dice = Dice::new(self.seed, bar.div_euclid(4) ^ 0x3A1C);
        for i in (1..4).rev() {
            ways.swap(i, dice.below(i as u32, i + 1));
        }
        let way = ways[bar.rem_euclid(4) as usize].clone();
        // Nothing is under the lowest notes.
        if self.may(start + *way.start()) { way } else { 6..=8 }
    }

    fn is_chord(&self, key: i16) -> bool {
        self.chord.has(key.rem_euclid(12) as u8)
    }
    fn in_scale(&self, key: i16) -> bool {
        let above = (key - i16::from(self.root)).rem_euclid(12) as i8;
        self.chord.quality().map_or(self.is_chord(key), |q| q.scale.contains(&(above as u8)))
    }

    /// The four notes of a bar.
    pub fn bar(&self, bar: i64) -> [u8; BAR as usize] {
        let dice = Dice::new(self.seed, bar);
        let (start, next) = (self.start(bar), self.start(bar + 1));
        let aim = self.aim(bar, start, next);
        let mut best = (f32::INFINITY, [start; 4]);
        let mut n = 100;
        let mut taste = |weight: f32| {
            n += 1;
            dice.unit(n) * weight
        };
        // Into the next root from half a step under it or over it.
        for last in [next - 1, next + 1] {
            let lead = taste(1.5) + if last > next { 0.4 } else { 0.0 };
            if !self.may(last) {
                continue;
            }
            for third in start - 9..=start + 14 {
                if !self.is_chord(third) || !self.may(third) || third == start {
                    continue;
                }
                // The octave says little that the root has not said.
                let dull = if (third - start) % 12 == 0 { 1.0 } else { 0.0 };
                let astray = if aim.contains(&(third - start)) { 0.0 } else { 6.0 };
                let middle = lead + dull + astray + leap(last - third) + taste(1.0);
                if middle >= best.0 {
                    continue;
                }
                for second in start.min(third) - 3..=start.max(third) + 3 {
                    let chromatic = !self.in_scale(second);
                    // A note from outside only passes: between its neighbours, half a step from the third.
                    let passes = (second - start).signum() == (third - second).signum() && (third - second).abs() == 1;
                    if !self.may(second) || second == start || second == third || second == last || chromatic && !passes {
                        continue;
                    }
                    let turns = (second - start).signum() != (third - second).signum();
                    let cost = middle
                        + leap(second - start)
                        + leap(third - second)
                        + if chromatic { 0.8 } else { 0.0 }
                        + if turns { 1.5 } else { 0.0 }
                        + taste(1.2);
                    if cost < best.0 {
                        best = (cost, [start, second, third, last]);
                    }
                }
            }
        }
        best.1.map(|k| k.clamp(0, 127) as u8)
    }

    /// The note of a beat, counted from the start of the song.
    pub fn note(&self, beat: i64) -> u8 {
        self.bar(beat.div_euclid(BAR))[beat.rem_euclid(BAR) as usize]
    }

    /// The same after `before`, which another chord may have led to: a line does not stand still. Only
    /// if there is no other way it does.
    pub fn note_after(&self, beat: i64, before: u8) -> u8 {
        let key = self.note(beat);
        if key != before {
            return key;
        }
        let (bar, place) = (beat.div_euclid(BAR), beat.rem_euclid(BAR));
        let (here, then) = (i16::from(before), i16::from(self.note(beat + 1)));
        let far = |to: i16| (to - here).abs();
        let near = |keys: std::ops::RangeInclusive<i16>| {
            let fits = |k: &i16| self.is_chord(*k) && self.may(*k) && *k != here && *k != then;
            keys.filter(fits).min_by_key(|k| (far(*k) + leap(then - k).ceil() as i16, *k))
        };
        let other = match place {
            // The root again, an octave away.
            0 => [here + 12, here - 12].into_iter().filter(|k| self.may(*k)).min_by_key(|k| (k - i16::from(self.root)).abs()),
            // The other way into the next one.
            3 => Some(2 * self.start(bar + 1) - here).filter(|k| self.may(*k)),
            _ => None,
        };
        other.or_else(|| near(here - 7..=here + 7)).map_or(key, |k| k.clamp(0, 127) as u8)
    }
}

/// The beat of a place in a pattern. A hair early still is on it.
pub fn beat_of(place: f64) -> i64 {
    (place + 1e-6).floor() as i64
}

/// What it costs to go so far: steps are free, thirds nearly, and far is work.
fn leap(by: i16) -> f32 {
    match by.abs() {
        0 => 4.0,
        1 | 2 => 0.0,
        3 | 4 => 0.7,
        5 => 1.4,
        6 | 7 => 2.4,
        n => 2.4 + f32::from(n - 7),
    }
}

/// The key of a step of a line: `root` and the degree, moved by octaves into the range.
pub fn key_of(chord: &Chord, root: u8, degree: Degree, shift: i8, range: (u8, u8)) -> u8 {
    let mut key = i16::from(root) + i16::from(chord.degree(degree)) + i16::from(shift);
    while key < i16::from(range.0) {
        key += 12;
    }
    while key > i16::from(range.1) {
        key -= 12;
    }
    key.clamp(0, 127) as u8
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::player::chords;

    fn ground(root: u8, quality: u8, seed: u32) -> Ground {
        Ground { chord: Chord::new(root, quality), root, range: (28, 55), seed }
    }

    #[test]
    fn a_walk_has_chord_notes_on_strong_beats_small_steps_and_leads_home() {
        for quality in 0..chords::ALL.len() as u8 {
            for root in 28..48u8 {
                for seed in 1..4 {
                    let g = ground(root, quality, seed);
                    let mut line = Vec::new();
                    for bar in -4..28 {
                        let notes = g.bar(bar);
                        let name = format!("{}{} bar {bar}: {notes:?}", chords::note_name(root), chords::ALL[quality as usize].suffix);
                        assert_eq!(notes[0] % 12, root % 12, "{name}: the root on one");
                        assert!(g.is_chord(notes[2].into()), "{name}: a chord note on three");
                        assert_eq!(g.bar(bar + 1)[0].abs_diff(notes[3]), 1, "{name}: half a step into the next bar");
                        assert!(notes.iter().all(|n| (28..=55).contains(n)), "{name}: on the instrument");
                        line.extend(notes);
                    }
                    let leaps: Vec<u8> = line.windows(2).map(|w| w[0].abs_diff(w[1])).collect();
                    let steps = leaps.iter().filter(|l| **l <= 4).count();
                    assert!(leaps.iter().all(|l| (1..=12).contains(l)), "{line:?}: no note twice, no wild jump");
                    // A bare fifth has nothing but leaps to offer on strong beats.
                    let most = if quality == chords::FIVE { 5 } else { 6 };
                    assert!(steps * 10 >= leaps.len() * most, "{line:?}: mostly steps and thirds, {steps} of {}", leaps.len());
                }
            }
        }
    }

    #[test]
    fn a_walk_is_the_same_every_time_and_not_the_same_every_bar() {
        let g = ground(33, 3, 1);
        let line: Vec<_> = (0..16).map(|b| g.bar(b)).collect();
        assert_eq!(line, (0..16).map(|b| g.bar(b)).collect::<Vec<_>>());
        let kinds: std::collections::BTreeSet<_> = line.iter().collect();
        assert!(kinds.len() >= 8, "{kinds:?}");
        assert_ne!(line, (0..16).map(|b| ground(33, 3, 2).bar(b)).collect::<Vec<_>>());
        for beat in 0..64 {
            assert_eq!(g.note(beat_of(beat as f64 - 1e-9)), line[beat / 4][beat % 4]);
        }
    }

    #[test]
    fn a_line_does_not_stand_still_when_the_chord_changes_under_it() {
        let mut changed = 0;
        for quality in 0..chords::ALL.len() as u8 {
            for (from, to) in (28..48u8).flat_map(|from| (28..48u8).map(move |to| (from, to))) {
                let (old, new) = (ground(from, quality, 1), ground(to, 2, 1));
                for beat in 0..16 {
                    let before = old.note(beat);
                    let key = new.note_after(beat + 1, before);
                    let name = format!("{from} to {to} at {beat}: {before} then {key}");
                    assert_ne!(key, before, "{name}");
                    assert!((28..=55).contains(&key), "{name}: on the instrument");
                    if key == new.note(beat + 1) {
                        continue;
                    }
                    changed += 1;
                    assert_ne!(key, new.note(beat + 2), "{name}: and not on the next one either");
                    match (beat + 1) % 4 {
                        0 => assert!(key % 12 == to % 12, "{name}: the root on one, in another octave"),
                        3 => assert!(key.abs_diff(new.note(beat + 2)) == 1 || new.is_chord(key.into()), "{name}: leads on"),
                        _ => assert!(new.is_chord(key.into()), "{name}"),
                    }
                }
            }
        }
        assert!(changed > 100, "{changed}");
    }

    #[test]
    fn steps_of_a_line_stay_on_the_instrument() {
        let c = Chord::new(4, 3);
        assert_eq!(key_of(&c, 40, Degree::Third, 0, (28, 55)), 43);
        assert_eq!(key_of(&c, 28, Degree::LowFifth, 0, (28, 55)), 35, "no lower fifth there, so the upper one");
        assert_eq!(key_of(&c, 52, Degree::Tenth, 0, (28, 55)), 55);
    }

    #[test]
    #[ignore = "prints lines to look at"]
    fn print_walks() {
        let name = |k: u8| format!("{}{}", chords::note_name(k), k / 12 - 1);
        for (root, quality) in [(33, 3), (38, 2), (36, 4), (41, 0), (28, 1)] {
            let g = ground(root, quality, 1);
            println!("{}{}", chords::note_name(root), chords::ALL[quality as usize].suffix);
            for four in 0..3 {
                let bars: Vec<_> = (0..4).map(|b| g.bar(four * 4 + b).map(name).join(" ")).collect();
                println!("  | {} |", bars.join(" | "));
            }
        }
    }
}
