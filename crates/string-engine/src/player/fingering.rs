//! Where on the neck a single note is played: the string and fret nearest to the hand.

use super::voicing::Shape;
use crate::kind::{Kind, MAX_STRINGS};

/// Where the left hand is and what it can reach.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hand {
    /// The fret under the first finger, at least 1.
    pub position: i8,
    /// The last note: string and fret.
    pub last: Option<(u8, i8)>,
}

/// What the note is for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wish {
    /// Where the hand likes to be (Neck Position).
    pub neck: i8,
    /// Frets needed below the note: a slide or a hammer has to come from somewhere.
    pub below: i8,
    /// Strings needed above it (an octave, a rake).
    pub above: u8,
    /// Strings that are taken, one bit each.
    pub taken: u8,
}

impl Wish {
    pub const fn plain(neck: i8) -> Self {
        Self { neck, below: 0, above: 0, taken: 0 }
    }
}

/// Frets the hand covers without moving, less one: a whole tone on a double bass (first, second
/// and fourth finger), one finger a fret on the others.
pub const fn span(kind: Kind) -> i8 {
    match kind {
        Kind::Upright => 2,
        _ => 3,
    }
}

/// Cost of...
mod cost {
    /// moving the hand at all, and each fret of it
    pub const SHIFT: f32 = 0.5;
    pub const FRET: f32 = 0.5;
    /// each fret away from where the hand likes to be
    pub const NECK: f32 = 0.24;
    /// each string crossed
    pub const CROSS: f32 = 0.12;
    /// an open string: a little, as it says the same less well; more when the hand is up the neck
    pub const OPEN: f32 = 0.3;
    pub const OPEN_UP: f32 = 0.35;
    /// each fret over the seventh, for each string under the highest: thick strings high up are dull
    pub const DULL: f32 = 0.09;
    /// something the style needs and cannot have there
    pub const MISSING: f32 = 6.0;
}

impl Hand {
    pub fn new(neck: i8) -> Self {
        Self { position: neck.max(1), last: None }
    }

    /// Best string and fret for `key`; None if no free string has it.
    pub fn find(&self, kind: Kind, key: u8, wish: Wish) -> Option<(u8, i8)> {
        let tuning = kind.tuning();
        let mut best: Option<(f32, u8, i8)> = None;
        for (s, open) in tuning.iter().enumerate() {
            let fret = key as i8 - *open as i8;
            // Only the lowest string can be let down, for what is under it.
            let there = fret >= 0 || s == 0;
            if !there || fret > kind.frets() as i8 || wish.taken & 1 << s != 0 {
                continue;
            }
            let strings_above = (tuning.len() - 1 - s) as u8;
            let mut cost = self.shift(kind, fret) * cost::FRET;
            if cost > 0.0 {
                cost += cost::SHIFT;
            }
            if fret <= 0 {
                cost += cost::OPEN + cost::OPEN_UP * f32::from(wish.neck.max(self.position - 3).max(0));
            } else {
                // Inside the reach of a hand that is where it likes to be, all frets are the same.
                let home = wish.neck.max(1);
                let away = (home - fret).max(fret - home - span(kind)).max(0);
                cost += f32::from(away) * cost::NECK;
                cost += f32::from((fret - 7).max(0)) * f32::from(strings_above) * cost::DULL;
            }
            if let Some((string, _)) = self.last {
                cost += f32::from(string.abs_diff(s as u8)) * cost::CROSS;
            }
            if fret <= wish.below && wish.below > 0 {
                cost += cost::MISSING - f32::from(fret.max(0));
            }
            if strings_above < wish.above {
                cost += cost::MISSING;
            }
            if best.is_none_or(|b| cost < b.0) {
                best = Some((cost, s as u8, fret));
            }
        }
        best.map(|(_, s, f)| (s, f))
    }

    /// Frets the hand has to move to reach this one.
    pub fn shift(&self, kind: Kind, fret: i8) -> f32 {
        if fret <= 0 {
            return 0.0;
        }
        f32::from((self.position - fret).max(fret - self.position - span(kind)).max(0))
    }

    /// The hand has played this note, and is where that takes it.
    pub fn moved(&mut self, kind: Kind, string: u8, fret: i8) {
        self.last = Some((string, fret));
        let far = self.shift(kind, fret);
        if far > 0.0 {
            self.position = match fret {
                // Going down, the first finger takes the note; a little up, the last one does.
                f if f < self.position => f,
                f if far <= 2.0 => f - span(kind),
                f => around(kind, f),
            };
        }
    }

    /// The note just played is the root of a line that goes on: the hand gets comfortable over it.
    pub fn settle(&mut self, kind: Kind) {
        if let Some((_, fret @ 1..)) = self.last {
            self.position = around(kind, fret);
        }
    }

    /// The hand holds a chord.
    pub fn holds(&mut self, shape: &Shape) {
        self.position = shape.position().max(1);
        self.last = shape.played().last().map(|(s, f)| (s as u8, f));
    }
}

/// Where the hand is best when it plays a root at `fret`. On a neck with frets the second finger
/// takes it: that leaves thirds, fifths and octaves of both kinds under the hand. On a double bass
/// the first finger does, and the fourth has fifth and octave.
fn around(kind: Kind, fret: i8) -> i8 {
    if span(kind) > 2 { (fret - 1).max(1) } else { fret }
}

/// The fret on `string` for a key, if it is on it.
pub fn on_string(kind: Kind, string: u8, key: u8) -> Option<i8> {
    let open = *kind.tuning().get(string as usize)?;
    let fret = key as i8 - open as i8;
    ((fret >= 0 || string == 0) && fret <= kind.frets() as i8).then_some(fret)
}

const _: () = assert!(MAX_STRINGS <= 8, "strings fit in the bits of a byte");

#[cfg(test)]
mod tests {
    use super::*;

    fn play(kind: Kind, neck: i8, keys: &[u8]) -> Vec<(u8, i8)> {
        let mut hand = Hand::new(neck);
        let mut one = |key: &u8| {
            let (s, f) = hand.find(kind, *key, Wish::plain(neck)).unwrap();
            hand.moved(kind, s, f);
            (s, f)
        };
        keys.iter().map(&mut one).collect()
    }

    #[test]
    fn every_key_of_every_instrument_has_a_place() {
        for kind in Kind::INSTRUMENTS {
            let (low, high) = kind.range();
            for neck in 0..=12 {
                for key in low..=high {
                    let (s, f) = play(kind, neck, &[key])[0];
                    assert_eq!(kind.tuning()[s as usize] as i8 + f, key as i8);
                    assert!(f >= 0 || s == 0 && f >= -4, "{kind:?} {key}: {s} {f}");
                    assert_eq!(on_string(kind, s, key), Some(f));
                }
            }
        }
    }

    #[test]
    fn a_scale_by_the_nut_uses_open_strings_and_higher_up_it_does_not() {
        // F major from the low F, in half position, as every bass method starts.
        let scale = [29, 31, 33, 34, 36, 38, 40, 41];
        assert_eq!(play(Kind::Upright, 0, &scale), [(0, 1), (0, 3), (1, 0), (1, 1), (1, 3), (2, 0), (2, 2), (2, 3)]);
        // A minor at the fifth fret: one finger a fret, no string rings by itself.
        let roots = play(Kind::Roots, 5, &[33, 36, 38, 40, 43, 45]);
        assert_eq!(roots, [(0, 5), (0, 8), (1, 5), (1, 7), (2, 5), (2, 7)]);
    }

    #[test]
    fn root_fifth_octave_fall_under_one_hand() {
        for kind in [Kind::Upright, Kind::Roots] {
            for root in 29..40u8 {
                for neck in [0, 3, 5] {
                    let mut hand = Hand::new(neck);
                    // As patterns do it: they know there is an octave to come.
                    let root_of_pattern = Wish { above: 2, ..Wish::plain(neck) };
                    let line = [0, 7, 12, 7, 0].map(|up| {
                        let (s, f) = hand.find(kind, root + up, if up == 0 { root_of_pattern } else { Wish::plain(neck) }).unwrap();
                        hand.moved(kind, s, f);
                        if up == 0 {
                            hand.settle(kind);
                        }
                        (s, f)
                    });
                    let frets: Vec<i8> = line.iter().map(|n| n.1).collect();
                    if frets.contains(&0) {
                        // Over an open string the hand is free to go where it wants.
                        continue;
                    }
                    let wide = frets.iter().max().unwrap() - frets.iter().min().unwrap();
                    let steps = frets.windows(2).map(|f| (f[0] - f[1]).abs()).max().unwrap();
                    // A hand on a double bass covers less and moves more, but never far at once.
                    assert!(wide <= 3 || kind == Kind::Upright && steps <= 5, "{kind:?} {root} at {neck}: {line:?}");
                    assert!(line[0] == line[4] || kind == Kind::Upright, "{line:?}: back where it came from");
                }
            }
        }
    }

    #[test]
    fn slides_get_room_below_and_octaves_a_string_above() {
        let hand = Hand::new(0);
        // A at the second fret of the G string has no slide in it; the D string does.
        let slide = Wish { below: 2, ..Wish::plain(0) };
        assert_eq!(hand.find(Kind::Roots, 45, slide), Some((2, 7)));
        assert_eq!(hand.find(Kind::Roots, 45, Wish::plain(0)), Some((3, 2)));
        let octave = Wish { above: 2, ..Wish::plain(0) };
        assert_eq!(hand.find(Kind::Roots, 40, octave), Some((1, 7)));
        // The lowest F has nothing below it but a fret. It is played all the same.
        assert_eq!(hand.find(Kind::Roots, 29, slide), Some((0, 1)));
    }

    #[test]
    fn a_taken_string_is_left_alone() {
        let hand = Hand::new(3);
        let first = hand.find(Kind::Upright, 38, Wish::plain(3)).unwrap();
        let second = hand.find(Kind::Upright, 38, Wish { taken: 1 << first.0, ..Wish::plain(3) }).unwrap();
        assert_ne!(first.0, second.0);
        assert_eq!(hand.find(Kind::Upright, 38, Wish { taken: 0xF, ..Wish::plain(3) }), None);
    }
}
