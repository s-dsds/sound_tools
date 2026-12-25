//! The four instruments: what they are made of and the styles they are played in.

/// Which instrument.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    /// Double bass.
    Upright,
    /// Reggae and ska rhythm guitar.
    Offbeat,
    /// Seventies funk guitar with a wah.
    Wacka,
    /// Roots and dub bass guitar.
    Roots,
}

/// Styles an instrument has, one for each key of an octave.
pub const STYLES: usize = 12;
/// Most strings an instrument has.
pub const MAX_STRINGS: usize = 6;

/// A way of playing a note.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Style {
    /// Stable name for saved patterns.
    pub key: &'static str,
    pub name: &'static str,
    /// One sentence for a tooltip.
    pub hint: &'static str,
}

const fn style(key: &'static str, name: &'static str, hint: &'static str) -> Style {
    Style { key, name, hint }
}

/// Positions in [`Kind::styles`] can be saved by a host (the Style parameter): never reorder.
const UPRIGHT: [Style; STYLES] = [
    style("finger", "Finger", "The side of the finger, deep in the string. Jazz."),
    style("thumb", "Thumb", "Soft and round, no edge at all."),
    style("dig", "Dig", "Pulled hard: the string growls against the fingerboard."),
    style("slap", "Slap", "Pulled off and slapped back, with the click of the hand. Rockabilly."),
    style("ghost", "Ghost", "A dead thump with hardly a pitch."),
    style("mute", "Mute", "Short and dry under the palm."),
    style("harmonic", "Harmonic", "A finger just touching the string: a bell an octave up."),
    style("slide", "Slide", "Slides into the note from below."),
    style("fall", "Fall", "The note, then a long slide down and off."),
    style("rake", "Rake", "Two quick ghosts dragged across the strings into the note."),
    style("bow", "Bow", "Bowed. Velocity is the attack, the wheel can swell it."),
    style("knock", "Knock", "A hand on the wood. The key chooses the spot."),
];
const OFFBEAT: [Style; STYLES] = [
    style("chop", "Chop", "The skank: struck, and choked right away."),
    style("strum", "Strum", "Struck and left ringing."),
    style("scratch", "Scratch", "Across strings that are only touched: chk."),
    style("double", "Double", "Chk-a: a scratch down, and the chop on the way up."),
    style("line", "Line", "Single notes under the palm, doubling the bass."),
    style("pluck", "Pluck", "All strings at once with the fingers, no pick."),
    style("slide", "Slide", "The chord slides in from two frets below."),
    style("rake", "Rake", "Slowly across the strings, one by one."),
    style("choke", "Choke", "The chord under a heavy palm: thick and woody."),
    style("harmonic", "Harmonic", "Bells at the twelfth fret above."),
    style("tremolo", "Tremolo", "As fast as the wrist goes, for as long as it is held."),
    style("splash", "Splash", "The chop, and a kick against the spring tank."),
];
const WACKA: [Style; STYLES] = [
    style("stab", "Stab", "Tight and short, right in the pocket."),
    style("strum", "Strum", "Struck and left ringing."),
    style("scratch", "Scratch", "Across strings that are only touched: chicka."),
    style("chuck", "Chuck", "A scratch with the whole arm: the backbeat."),
    style("hammer", "Hammer", "Lands two frets low and hammers into the chord."),
    style("slide", "Slide", "Slides in from a fret below."),
    style("line", "Line", "Single notes under the palm: chicken picking."),
    style("bend", "Bend", "Pushed up into the note, not quite all the way."),
    style("shake", "Shake", "Rocks between the chord and two frets up."),
    style("rake", "Rake", "Dragged across dead strings into the top note."),
    style("harmonic", "Harmonic", "Bells at the twelfth fret above."),
    style("quack", "Quack", "The foot opens the wah once over the whole note: wow."),
];
const ROOTS: [Style; STYLES] = [
    style("finger", "Finger", "Fingertips over the neck. Warm."),
    style("thumb", "Thumb", "The side of the thumb: all weight, no edge."),
    style("mute", "Mute", "Foam under the strings: short, fat and dry."),
    style("pick", "Pick", "A felt pick, for the early reggae sound."),
    style("ghost", "Ghost", "A dead thump with hardly a pitch."),
    style("stop", "Stop", "Cut short by the left hand."),
    style("slide", "Slide", "Slides into the note from below."),
    style("fall", "Fall", "The note, then a slide down and off."),
    style("hammer", "Hammer", "Hammered on from a tone below."),
    style("harmonic", "Harmonic", "A bell far above the bass."),
    style("octave", "Octave", "With the octave on top."),
    style("drop", "Drop", "Dives into the floor and goes into the echo."),
];

/// The lowest key of the right hand keys (C6); there are twelve.
pub const RIGHT_KEY: u8 = 84;
/// What the right hand keys strike, from [`RIGHT_KEY`] up, when they play strokes: a style and a
/// direction. White keys go down and up through the useful ones.
pub const RIGHT_KEYS: usize = 12;

impl Kind {
    pub const ALL: [Kind; 4] = [Kind::Upright, Kind::Offbeat, Kind::Wacka, Kind::Roots];

    pub const fn name(self) -> &'static str {
        match self {
            Kind::Upright => "Upright",
            Kind::Offbeat => "Offbeat",
            Kind::Wacka => "Wacka",
            Kind::Roots => "Roots",
        }
    }
    /// Stable name: plugin id, file extension, folder.
    pub const fn key(self) -> &'static str {
        match self {
            Kind::Upright => "upright",
            Kind::Offbeat => "offbeat",
            Kind::Wacka => "wacka",
            Kind::Roots => "roots",
        }
    }
    pub const fn is_guitar(self) -> bool {
        matches!(self, Kind::Offbeat | Kind::Wacka)
    }

    pub const fn styles(self) -> &'static [Style; STYLES] {
        match self {
            Kind::Upright => &UPRIGHT,
            Kind::Offbeat => &OFFBEAT,
            Kind::Wacka => &WACKA,
            Kind::Roots => &ROOTS,
        }
    }
    pub fn style_named(self, key: &str) -> Option<usize> {
        self.styles().iter().position(|s| s.key == key)
    }
    pub const fn style_names(self) -> &'static [&'static str; STYLES] {
        const fn names(styles: &[Style; STYLES]) -> [&'static str; STYLES] {
            let mut out = [""; STYLES];
            let mut i = 0;
            while i < STYLES {
                out[i] = styles[i].name;
                i += 1;
            }
            out
        }
        const NAMES: [[&str; STYLES]; 4] = [names(&UPRIGHT), names(&OFFBEAT), names(&WACKA), names(&ROOTS)];
        &NAMES[self as usize]
    }

    /// Lists only grow at their end.
    pub const fn string_names(self) -> &'static [&'static str] {
        match self {
            Kind::Upright => &["Steel", "Gut", "Nylon"],
            Kind::Offbeat | Kind::Wacka => &["Nickel", "Flatwound", "Steel"],
            Kind::Roots => &["Flatwound", "Nickel", "Tapewound", "Steel"],
        }
    }
    pub const fn pickup_names(self) -> &'static [&'static str] {
        match self {
            Kind::Upright => &["Bridge"],
            Kind::Offbeat | Kind::Wacka => &["Neck", "Neck + Middle", "Middle", "Middle + Bridge", "Bridge", "Humbucker"],
            Kind::Roots => &["Split", "Neck", "Neck + Bridge", "Bridge", "Hollow body"],
        }
    }

    /// Keys of the open strings, lowest first.
    pub const fn tuning(self) -> &'static [u8] {
        match self {
            Kind::Upright | Kind::Roots => &[28, 33, 38, 43],
            Kind::Offbeat | Kind::Wacka => &[40, 45, 50, 55, 59, 64],
        }
    }
    /// Lowest and highest key it plays. The basses go below their open E: the string is let down,
    /// as with a detuner or a C extension.
    pub const fn range(self) -> (u8, u8) {
        match self {
            Kind::Upright => (24, 72),
            // Up to the last of its 20 frets.
            Kind::Roots => (24, 63),
            Kind::Offbeat | Kind::Wacka => (36, 83),
        }
    }
    /// The key of the first style; the twelve follow it. An octave just under the instrument.
    pub const fn style_key(self) -> u8 {
        match self {
            Kind::Upright | Kind::Roots => 12,
            Kind::Offbeat | Kind::Wacka => 24,
        }
    }
    /// Length of the open strings in metres.
    pub const fn scale_length(self) -> f64 {
        match self {
            Kind::Upright => 1.05,
            Kind::Offbeat => 0.628,
            Kind::Wacka => 0.648,
            Kind::Roots => 0.864,
        }
    }
    pub const fn frets(self) -> u8 {
        match self {
            // No frets; this is how far the fingerboard goes.
            Kind::Upright => 31,
            Kind::Offbeat | Kind::Wacka => 21,
            Kind::Roots => 20,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn keys_do_not_get_in_each_others_way() {
        for kind in Kind::ALL {
            let (low, high) = kind.range();
            assert!(kind.style_key() as usize + STYLES <= low as usize, "{kind:?}: styles are under the instrument");
            assert!(high < RIGHT_KEY, "{kind:?}: the right hand is above it");
            assert!(kind.tuning().len() <= MAX_STRINGS);
            assert!(kind.tuning().windows(2).all(|w| w[0] < w[1]));
        }
    }

    #[test]
    fn styles_can_be_told_apart() {
        for kind in Kind::ALL {
            let keys: HashSet<_> = kind.styles().iter().map(|s| s.key).collect();
            assert_eq!(keys.len(), STYLES);
            for (i, s) in kind.styles().iter().enumerate() {
                assert_eq!((kind.style_named(s.key), kind.style_names()[i]), (Some(i), s.name));
            }
        }
    }
}
