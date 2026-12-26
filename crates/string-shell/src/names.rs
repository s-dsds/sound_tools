//! What the keys beside the instrument's own do: an octave of styles under it, an octave for the
//! right hand above it. For the host's piano roll and the keyboard on screen.

use string_engine::kind::{RIGHT_KEY, RIGHT_KEYS, STYLES};
use string_engine::Kind;

/// What the right hand keys do ([`string_engine::params::play::RIGHT`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RightKeys {
    Off,
    Strokes,
    Patterns,
}

impl RightKeys {
    /// From the parameter's value.
    pub fn from_value(value: f64) -> Self {
        match value as i64 {
            1 => Self::Strokes,
            2 => Self::Patterns,
            _ => Self::Off,
        }
    }
}

/// A key with a job: what a piano roll calls it, what fits on the key, and what it does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Job {
    pub name: &'static str,
    /// Three letters or so.
    pub short: &'static str,
    pub hint: &'static str,
}

const fn job(name: &'static str, short: &'static str, hint: &'static str) -> Job {
    Job { name, short, hint }
}

const GUITAR: [Job; RIGHT_KEYS] = [
    job("Down stroke", "\u{2193}", "A stroke down across the chord your left hand holds."),
    job("Root note", "1", "Just the root of the chord."),
    job("Up stroke", "\u{2191}", "A stroke up, lighter and thinner."),
    job("Low strings", "lo", "Down across the low strings only."),
    job("Scratch down", "x\u{2193}", "Across strings that are only touched."),
    job("Scratch up", "x\u{2191}", "The same on the way up."),
    job("High strings", "hi", "Only the high strings."),
    job("Hard stroke", "big", "The whole arm, left ringing."),
    job("Rake", "rk", "Slowly across the strings, one by one."),
    job("Short chop", "cut", "Struck and choked at once."),
    job("Tremolo", "tr", "As fast as the wrist goes, while it is held."),
    job("Stop strings", "\u{25a0}", "A hand on all strings."),
];
const BASS: [Job; RIGHT_KEYS] = [
    job("Root", "1", "The root of what your left hand holds."),
    job("Half step below", "b1", "Half a step under the root, on the way to it."),
    job("Fifth", "5", "The fifth."),
    job("Third", "3", "The third of the chord."),
    job("Octave", "8", "The octave."),
    job("Ghost note", "x", "A dead thump."),
    job("Rake to root", "rk", "Two dead strings, then the root."),
    job("Low seventh", "b7", "The seventh under the root."),
    job("Slide to root", "sl", "Slides into the root."),
    job("Short root", "cut", "The root, muted and short."),
    job("Roll", "rl", "The root over and over, while it is held."),
    job("Stop strings", "\u{25a0}", "A hand on all strings."),
];
const PATTERN: Job = job("", "", "Plays this pattern from the next step on.");
const NOTHING: Option<Job> = None;
const PATTERNS: [Option<Job>; RIGHT_KEYS] = {
    const fn p(name: &'static str, short: &'static str) -> Option<Job> {
        Some(Job { name, short, ..PATTERN })
    }
    [
        p("Pattern A", "A"), p("Pattern B", "B"), p("Pattern C", "C"), p("Pattern D", "D"),
        p("Pattern E", "E"), p("Pattern F", "F"), p("Pattern G", "G"), p("Pattern H", "H"),
        NOTHING, NOTHING, NOTHING, Some(job("Stop pattern", "\u{25a0}", "Stops the pattern.")),
    ]
};

/// What right hand key `n` (counted from [`RIGHT_KEY`]) does, if anything.
pub fn right_key(kind: Kind, set: RightKeys, n: usize) -> Option<Job> {
    match set {
        RightKeys::Off => None,
        RightKeys::Strokes if kind.is_guitar() => GUITAR.get(n).copied(),
        RightKeys::Strokes => BASS.get(n).copied(),
        RightKeys::Patterns => PATTERNS.get(n).copied().flatten(),
    }
}

/// The style whose key this is.
pub fn style_key(kind: Kind, key: u8) -> Option<usize> {
    key.checked_sub(kind.style_key()).map(usize::from).filter(|n| *n < STYLES)
}

/// The right hand key this is, counted from the lowest, if those are switched on.
pub fn right_key_at(set: RightKeys, key: u8) -> Option<usize> {
    key.checked_sub(RIGHT_KEY).map(usize::from).filter(|n| *n < RIGHT_KEYS && set != RightKeys::Off)
}

/// Key and name number `n` of those the host is told.
pub fn named_key(kind: Kind, set: RightKeys, n: usize) -> Option<(u8, &'static str)> {
    if kind.is_effect() {
        return None;
    }
    let styles = kind.styles().iter().enumerate().map(|(i, s)| (kind.style_key() + i as u8, s.name));
    let right = (0..RIGHT_KEYS).filter_map(|i| Some((RIGHT_KEY + i as u8, right_key(kind, set, i)?.name)));
    styles.chain(right).nth(n)
}

/// How many keys have names.
pub fn named_keys(kind: Kind, set: RightKeys) -> usize {
    if kind.is_effect() {
        return 0;
    }
    STYLES + (0..RIGHT_KEYS).filter(|i| right_key(kind, set, *i).is_some()).count()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_named_key_has_one_name_and_they_go_up() {
        for kind in Kind::INSTRUMENTS {
            for (set, count) in [(RightKeys::Off, 12), (RightKeys::Strokes, 24), (RightKeys::Patterns, 21)] {
                assert_eq!(named_keys(kind, set), count);
                let keys: Vec<_> = (0..count).map(|n| named_key(kind, set, n).unwrap()).collect();
                assert!(keys.windows(2).all(|w| w[0].0 < w[1].0), "{keys:?}");
                assert!(keys.iter().all(|(_, name)| !name.is_empty()));
                assert_eq!(named_key(kind, set, count), None);
            }
        }
        assert_eq!((named_keys(Kind::Dubwise, RightKeys::Strokes), named_key(Kind::Dubwise, RightKeys::Strokes, 0)), (0, None));
        assert_eq!(named_key(Kind::Upright, RightKeys::Strokes, 0), Some((12, "Finger")));
        assert_eq!(named_key(Kind::Offbeat, RightKeys::Strokes, 14), Some((86, "Up stroke")));
        assert_eq!(named_key(Kind::Roots, RightKeys::Strokes, 14), Some((86, "Fifth")));
        assert_eq!(named_key(Kind::Roots, RightKeys::Patterns, 20), Some((95, "Stop pattern")));
    }

    #[test]
    fn keys_know_their_zone() {
        assert_eq!((style_key(Kind::Roots, 12), style_key(Kind::Roots, 24), style_key(Kind::Roots, 3)), (Some(0), None, None));
        assert_eq!((right_key_at(RightKeys::Strokes, 95), right_key_at(RightKeys::Strokes, 96)), (Some(11), None));
        assert_eq!(right_key_at(RightKeys::Off, 90), None);
        assert_eq!(
            [0.0, 1.0, 2.0, 7.0].map(RightKeys::from_value),
            [RightKeys::Off, RightKeys::Strokes, RightKeys::Patterns, RightKeys::Off],
        );
    }
}
