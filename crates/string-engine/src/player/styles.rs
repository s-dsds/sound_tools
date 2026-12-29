//! What the styles of `kind.rs` mean for two hands. Only data: tuning a style is changing a line
//! here. The knobs (Place, Attack, Dig, Mute, Chop Length...) say how the player plays; a
//! [`Manner`] says what a style does differently.

use super::action::Tool;
use super::settings::Settings;
use crate::kind::{Kind, RIGHT_KEYS, STYLES};
use crate::patch::{Degree, Part, Stroke};

/// What the right hand does.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Means {
    Pluck(Tool),
    Bow,
    /// On the wood, not on a string.
    Knock,
}

/// What the left hand does while the string is struck.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Grip {
    /// Presses it down.
    Press,
    /// Only lies on it: it dies within so many seconds.
    Dead(f32),
    /// Presses it down, and touches it so many frets further up, just while it is struck.
    Node(f32),
}

/// How the left hand gets to the note. Frets are frets below it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Into {
    Straight,
    /// Struck below and slid up, in Slide Time.
    Slide(f32),
    /// Struck below; the finger comes down on the note `after` so many seconds.
    Hammer { frets: f32, after: f32 },
    /// Struck below and pushed up to the note, `short` semitones less than all the way.
    Push { frets: f32, short: f32 },
    /// Dead strings on the way to it, `gap` seconds apart.
    Rake { strings: u8, gap: f32 },
    /// First a scratch down, the note a sixteenth later on the way up.
    Scratch,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Length {
    /// As long as the key, or the step.
    Held,
    /// Chop Length times this; earlier if the key is let go.
    Chop(f32),
}

/// How the note ends.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Ending {
    /// The finger comes off.
    Lift,
    /// It slides down and off.
    Fall { frets: f32, seconds: f32 },
    /// The same, but `after` so many seconds even while the key is held.
    Dive { frets: f32, after: f32, seconds: f32 },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Again {
    Once,
    /// Struck over and over, down and up.
    Tremolo,
    /// Struck over and over while the hand slides so many frets up and back.
    Shake(f32),
}

/// What goes with the note.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum With {
    Nothing,
    /// The octave above, two strings up.
    Octave,
    /// A kick against the spring tank.
    Splash(f32),
    /// Everything into the echo.
    Throw,
    /// The foot opens the wah and closes it again.
    Quack,
    /// The flat hand on the strings beside it.
    Clack(f32),
}

/// One style.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Manner {
    // The right hand.
    pub means: Means,
    /// Added to Place (0 over the neck, 1 by the bridge), Attack and Mute.
    pub place: f32,
    pub hardness: f32,
    pub palm: f32,
    /// Times what Dig and touch say.
    pub strength: f32,
    /// How far the pull is away from the top: 1 slaps the string back on the fingerboard.
    pub snap: f32,
    /// Times Strum Time.
    pub strum: f32,
    /// Always this way, whatever Direction says.
    pub stroke: Stroke,
    // The left hand.
    pub grip: Grip,
    pub into: Into,
    pub length: Length,
    pub ending: Ending,
    // The rest.
    pub again: Again,
    pub with: With,
    /// On guitars: one note, not the chord.
    pub line: bool,
    /// Goes over all strings, not only those that are chosen for chords.
    pub whole: bool,
    /// A ghost: the Ghosts parameter sets how loud patterns play it.
    pub ghost: bool,
    /// The styles a very soft and a very hard touch turn it into. The hard one must not be quieter:
    /// hosts write notes at full velocity.
    pub soft: Option<u8>,
    pub hard: Option<u8>,
}

const PLAIN: Manner = Manner {
    means: Means::Pluck(Tool::Finger),
    place: 0.0,
    hardness: 0.0,
    palm: 0.0,
    strength: 1.0,
    snap: 0.0,
    strum: 1.0,
    stroke: Stroke::Auto,
    grip: Grip::Press,
    into: Into::Straight,
    length: Length::Held,
    ending: Ending::Lift,
    again: Again::Once,
    with: With::Nothing,
    line: false,
    whole: false,
    ghost: false,
    soft: None,
    hard: None,
};
const PICKED: Manner = Manner { means: Means::Pluck(Tool::Pick), ..PLAIN };

/// Two ghosts on the way into the note: styles and right hand keys share it.
const BASS_RAKE: Into = Into::Rake { strings: 2, gap: 0.042 };

const UPRIGHT: [Manner; STYLES] = {
    // The finger pulls across and a little out: the string brushes the board.
    const FINGER: Manner = Manner { snap: 0.25, soft: Some(4), hard: Some(2), ..PLAIN };
    [
        FINGER,
        // Thumb: over the neck, all flesh.
        Manner { means: Means::Pluck(Tool::Thumb), place: -0.25, hardness: -0.1, strength: 0.85, snap: 0.05, soft: Some(4), ..PLAIN },
        // Dig: the finger hooks under the string.
        Manner { hardness: 0.15, strength: 1.75, snap: 0.4, soft: Some(4), ..PLAIN },
        // Slap: straight out and back on the board, the palm lands beside it.
        Manner { hardness: 0.2, strength: 1.8, snap: 0.85, with: With::Clack(0.55), soft: Some(4), ..PLAIN },
        // Ghost.
        Manner { strength: 1.2, place: 0.3, hardness: 0.15, snap: 0.15, grip: Grip::Dead(0.06), ghost: true, ..PLAIN },
        // Mute: the edge of the hand on the bridge, the thumb plays.
        Manner { means: Means::Pluck(Tool::Thumb), place: 0.1, palm: 0.6, strength: 1.5, ..PLAIN },
        // Harmonic: nearer to the bridge, where they speak.
        Manner { place: 0.35, strength: 1.3, grip: Grip::Node(12.0), ..PLAIN },
        // Slide.
        Manner { snap: 0.3, strength: 1.05, into: Into::Slide(2.0), ..PLAIN },
        // Fall: nearly an octave down the string.
        Manner { snap: 0.35, strength: 1.1, ending: Ending::Fall { frets: 10.0, seconds: 0.45 }, ..PLAIN },
        // Rake.
        Manner { snap: 0.35, strength: 1.1, into: BASS_RAKE, ..PLAIN },
        // Bow.
        Manner { means: Means::Bow, ..PLAIN },
        // Knock.
        Manner { means: Means::Knock, ..PLAIN },
    ]
};

const OFFBEAT: [Manner; STYLES] = [
    // Chop: struck, and the grip goes soft right away.
    Manner { length: Length::Chop(1.0), soft: Some(2), ..PICKED },
    // Strum.
    Manner { strum: 1.6, soft: Some(2), ..PICKED },
    // Scratch.
    Manner { strength: 1.0, strum: 0.8, grip: Grip::Dead(0.022), ghost: true, ..PICKED },
    // Double: chk-a.
    Manner { into: Into::Scratch, length: Length::Chop(0.9), stroke: Stroke::Up, soft: Some(2), ..PICKED },
    // Line: under the palm, by the bridge.
    Manner { place: 0.1, palm: 0.2, strength: 1.7, line: true, ..PICKED },
    // Pluck: thumb and three fingers close at once.
    Manner { means: Means::Pluck(Tool::Finger), hardness: -0.35, place: -0.15, strength: 1.15, strum: 0.05, ..PLAIN },
    // Slide.
    Manner { into: Into::Slide(2.0), ..PICKED },
    // Rake: the pick falls from string to string.
    Manner { strum: 9.0, stroke: Stroke::Down, ..PICKED },
    // Choke: heavy palm.
    Manner { palm: 0.33, strength: 1.5, ..PICKED },
    // Harmonic.
    Manner { place: 0.15, strength: 1.05, grip: Grip::Node(12.0), ..PICKED },
    // Tremolo.
    Manner { strength: 0.7, strum: 0.7, again: Again::Tremolo, ..PICKED },
    // Splash.
    Manner { strength: 1.05, length: Length::Chop(1.0), with: With::Splash(0.8), ..PICKED },
];

const WACKA: [Manner; STYLES] = [
    // Stab.
    Manner { length: Length::Chop(1.0), soft: Some(2), ..PICKED },
    // Strum.
    Manner { strum: 1.5, soft: Some(2), ..PICKED },
    // Scratch: chicka.
    Manner { strength: 1.0, strum: 0.8, grip: Grip::Dead(0.025), ghost: true, ..PICKED },
    // Chuck: the whole arm, all strings.
    Manner { strength: 1.45, strum: 1.1, place: 0.05, grip: Grip::Dead(0.03), whole: true, stroke: Stroke::Down, ..PICKED },
    // Hammer: the ninth chord of every James Brown record.
    Manner { into: Into::Hammer { frets: 2.0, after: 0.075 }, soft: Some(2), ..PICKED },
    // Slide.
    Manner { into: Into::Slide(1.0), soft: Some(2), ..PICKED },
    // Line: chicken picking.
    Manner { place: 0.12, palm: 0.12, hardness: 0.1, strength: 1.7, line: true, ..PICKED },
    // Bend: a quarter tone is left to be desired.
    Manner { into: Into::Push { frets: 2.0, short: 0.25 }, strength: 1.1, ..PICKED },
    // Shake.
    Manner { strength: 0.57, strum: 0.8, again: Again::Shake(2.0), ..PICKED },
    // Rake.
    Manner { strength: 1.15, line: true, into: Into::Rake { strings: 5, gap: 0.014 }, stroke: Stroke::Down, ..PICKED },
    // Harmonic.
    Manner { place: 0.2, strength: 0.9, grip: Grip::Node(12.0), ..PICKED },
    // Quack.
    Manner { with: With::Quack, soft: Some(2), ..PICKED },
];

const ROOTS: [Manner; STYLES] = [
    // Finger. A very hard touch only digs in: roots basses have nothing to snap.
    Manner { snap: 0.1, soft: Some(4), ..PLAIN },
    // Thumb: by the neck, the palm resting a little.
    Manner { means: Means::Pluck(Tool::Thumb), place: -0.15, hardness: -0.08, palm: 0.12, soft: Some(4), ..PLAIN },
    // Mute: foam.
    Manner { means: Means::Pluck(Tool::Thumb), palm: 0.6, strength: 1.1, soft: Some(4), ..PLAIN },
    // Pick: felt.
    Manner { means: Means::Pluck(Tool::Felt), place: 0.2, hardness: 0.2, soft: Some(4), ..PLAIN },
    // Ghost.
    Manner { strength: 1.95, place: 0.3, hardness: 0.2, grip: Grip::Dead(0.06), ghost: true, ..PLAIN },
    // Stop: short, but long enough to have a bottom.
    Manner { snap: 0.1, length: Length::Chop(1.8), soft: Some(4), ..PLAIN },
    // Slide.
    Manner { snap: 0.1, into: Into::Slide(3.0), ..PLAIN },
    // Fall.
    Manner { snap: 0.1, ending: Ending::Fall { frets: 9.0, seconds: 0.35 }, ..PLAIN },
    // Hammer.
    Manner { snap: 0.1, into: Into::Hammer { frets: 2.0, after: 0.085 }, ..PLAIN },
    // Harmonic: over the fifth fret, two octaves up.
    Manner { place: 0.4, hardness: 0.3, strength: 1.3, grip: Grip::Node(12.0), ..PLAIN },
    // Octave: thumb and finger.
    Manner { snap: 0.15, with: With::Octave, soft: Some(4), ..PLAIN },
    // Drop.
    Manner { strength: 1.2, ending: Ending::Dive { frets: 12.0, after: 0.12, seconds: 0.7 }, with: With::Throw, ..PLAIN },
];

/// The strings of an electric bass under a thumb that is thrown and a finger that pops: the same styles by the same
/// names, played by the other hand.
const ROOTS_SLAP: [Manner; STYLES] = {
    // At the end of the neck. A hard touch pops.
    const THUMB: Manner = Manner { means: Means::Pluck(Tool::Slap), place: -0.3, strength: 0.42, soft: Some(4), ..PLAIN };
    const DEAD: Manner = Manner { strength: 0.55, grip: Grip::Dead(0.045), ..THUMB };
    [
        Manner { hard: Some(5), ..THUMB },
        Manner { palm: 0.12, ..THUMB },
        Manner { soft: None, ..DEAD },
        // The thumb on its way back up catches the string with its nail.
        Manner { means: Means::Pluck(Tool::Pick), place: -0.15, hardness: 0.2, strength: 0.6, snap: 0.3, soft: Some(4), ..PLAIN },
        Manner { ghost: true, soft: None, ..DEAD },
        // Pop.
        Manner { means: Means::Pluck(Tool::Pop), strength: 0.42, snap: 0.9, length: Length::Chop(1.6), soft: Some(4), ..PLAIN },
        Manner { soft: None, into: Into::Slide(3.0), ..THUMB },
        Manner { soft: None, ending: Ending::Fall { frets: 9.0, seconds: 0.35 }, ..THUMB },
        Manner { soft: None, into: Into::Hammer { frets: 2.0, after: 0.085 }, ..THUMB },
        Manner { soft: None, strength: 0.6, grip: Grip::Node(12.0), ..THUMB },
        // The thumb on the note, the pop on its octave.
        Manner { with: With::Octave, ..THUMB },
        Manner { soft: None, ending: Ending::Dive { frets: 12.0, after: 0.12, seconds: 0.7 }, with: With::Throw, ..THUMB },
    ]
};
/// The style Pick of Roots with a hard pick.
static PLASTIC: Manner = Manner { means: Means::Pluck(Tool::Pick), ..ROOTS[PICK as usize] };
const PICK: u8 = 3;
static SLAP: [Manner; STYLES] = ROOTS_SLAP;
static SLAP_RIGHT: [Option<RightKey>; RIGHT_KEYS] = bass(&ROOTS_SLAP, 6);

impl Settings {
    /// What a style means for the right hand that is chosen.
    pub fn manner(&self, kind: Kind, style: u8) -> &'static Manner {
        by_hand(kind, style, self.slap, self.plastic)
    }

    /// What a style becomes under a touch: softer than the first of `borders`, or harder than the second.
    pub fn touched(&self, kind: Kind, style: u8, velocity: f32) -> u8 {
        turned(self.manner(kind, style), style, velocity, self.borders)
    }

    /// As [`right`], for the hand that is chosen.
    pub fn right_key(&self, kind: Kind, i: u8) -> Option<&'static RightKey> {
        if self.slap { SLAP_RIGHT[usize::from(i).min(RIGHT_KEYS - 1)].as_ref() } else { right(kind, i) }
    }
}

/// The styles of an instrument, in the order of [`Kind::styles`].
pub static MANNERS: [[Manner; STYLES]; Kind::INSTRUMENTS.len()] = [UPRIGHT, OFFBEAT, WACKA, ROOTS];

pub fn manner(kind: Kind, style: u8) -> &'static Manner {
    &MANNERS[kind as usize][(style as usize).min(STYLES - 1)]
}

/// The same for the right hand that is chosen on Roots: one that slaps, or one that holds a hard pick.
pub fn by_hand(kind: Kind, style: u8, slap: bool, plastic: bool) -> &'static Manner {
    match (kind, style) {
        (Kind::Roots, _) if slap => &SLAP[usize::from(style).min(STYLES - 1)],
        (Kind::Roots, PICK) if plastic => &PLASTIC,
        _ => manner(kind, style),
    }
}

/// The dead note of an instrument.
pub const fn ghost(kind: Kind) -> u8 {
    match kind {
        Kind::Upright | Kind::Roots => 4,
        _ => 2,
    }
}

/// What a style becomes under a touch: softer than the first of `borders`, or harder than the second.
pub fn touched(kind: Kind, style: u8, velocity: f32, borders: (f32, f32)) -> u8 {
    turned(manner(kind, style), style, velocity, borders)
}

fn turned(m: &Manner, style: u8, velocity: f32, borders: (f32, f32)) -> u8 {
    match velocity {
        v if v < borders.0 => m.soft.unwrap_or(style),
        v if v > borders.1 => m.hard.unwrap_or(style),
        _ => style,
    }
}

/// What a right hand key strikes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RightKey {
    /// For the list of notes of a host.
    pub name: &'static str,
    pub part: Part,
    /// On basses, and for [`Part::Note`].
    pub degree: Degree,
    pub stroke: Stroke,
    /// Always this style, or None: the one in play.
    pub manner: Option<Manner>,
    /// Which style that is on the display.
    pub style: Option<u8>,
}

const fn strike(name: &'static str, part: Part, stroke: Stroke) -> Option<RightKey> {
    Some(RightKey { name, part, degree: Degree::Root, stroke, manner: None, style: None })
}
const fn strike_as(name: &'static str, stroke: Stroke, style: u8, manner: Manner) -> Option<RightKey> {
    Some(RightKey { name, part: Part::All, degree: Degree::Root, stroke, manner: Some(manner), style: Some(style) })
}
const fn note(name: &'static str, degree: Degree) -> Option<RightKey> {
    Some(RightKey { name, part: Part::Note, degree, stroke: Stroke::Auto, manner: None, style: None })
}

const fn guitar(styles: &[Manner; STYLES], rake: u8, tremolo: Manner) -> [Option<RightKey>; RIGHT_KEYS] {
    let short = Manner { length: Length::Chop(0.5), ..styles[0] };
    let ring = Manner { strength: 1.3, ..styles[1] };
    [
        strike("Down", Part::All, Stroke::Down),
        Some(RightKey { name: "Root Note", part: Part::Note, degree: Degree::Root, stroke: Stroke::Down, manner: None, style: None }),
        strike("Up", Part::All, Stroke::Up),
        strike("Low Strings", Part::Low, Stroke::Down),
        strike_as("Scratch Down", Stroke::Down, 2, styles[2]),
        strike_as("Scratch Up", Stroke::Up, 2, styles[2]),
        strike("High Strings", Part::High, Stroke::Up),
        strike_as("Let Ring", Stroke::Down, 1, ring),
        strike_as("Rake", Stroke::Down, rake, styles[rake as usize]),
        strike_as("Short", Stroke::Auto, 0, short),
        strike_as("Tremolo", Stroke::Down, 1, tremolo),
        None,
    ]
}
const fn bass(styles: &[Manner; STYLES], slide: u8) -> [Option<RightKey>; RIGHT_KEYS] {
    let rake = Manner { into: BASS_RAKE, ..styles[0] };
    let short = Manner { means: Means::Pluck(Tool::Thumb), palm: 0.55, length: Length::Chop(1.3), soft: None, hard: None, ..styles[0] };
    let roll = Manner { strength: 0.85, again: Again::Tremolo, soft: None, hard: None, ..styles[0] };
    [
        note("Root", Degree::Root),
        note("Half Step Below", Degree::Below),
        note("Fifth", Degree::Fifth),
        note("Third", Degree::Third),
        note("Octave", Degree::Octave),
        strike_as("Ghost", Stroke::Auto, 4, styles[4]),
        strike_as("Rake", Stroke::Auto, 0, rake),
        note("Low Seventh", Degree::LowSeventh),
        strike_as("Slide In", Stroke::Auto, slide, styles[slide as usize]),
        strike_as("Short", Stroke::Auto, 5, short),
        strike_as("Roll", Stroke::Auto, 0, roll),
        None,
    ]
}

static RIGHT: [[Option<RightKey>; RIGHT_KEYS]; Kind::INSTRUMENTS.len()] = [
    bass(&UPRIGHT, 7),
    guitar(&OFFBEAT, 7, OFFBEAT[10]),
    // Its own rake is a line; on a chord the pick falls through all of it.
    guitar(&WACKA, 9, Manner { strength: 0.8, strum: 0.7, again: Again::Tremolo, ..PICKED }),
    bass(&ROOTS, 6),
];

/// What the right hand key `i` (0..12 from C6) strikes; None: it stops all strings.
pub fn right(kind: Kind, i: u8) -> Option<&'static RightKey> {
    RIGHT[kind as usize][(i as usize).min(RIGHT_KEYS - 1)].as_ref()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all() -> impl Iterator<Item = (Kind, &'static str, &'static Manner)> {
        Kind::INSTRUMENTS.into_iter().flat_map(|k| (0..STYLES).map(move |i| (k, k.styles()[i].key, manner(k, i as u8))))
    }

    #[test]
    fn the_tables_are_in_the_order_of_the_names() {
        for (kind, name, m) in all() {
            let who = format!("{kind:?} {name}");
            assert_eq!(matches!(m.grip, Grip::Dead(_)), matches!(name, "ghost" | "scratch" | "chuck"), "{who}");
            assert_eq!(m.ghost, matches!(name, "ghost" | "scratch"), "{who}");
            assert_eq!(matches!(m.grip, Grip::Node(_)), name == "harmonic", "{who}");
            assert_eq!(matches!(m.into, Into::Slide(_)), name == "slide", "{who}");
            assert_eq!(matches!(m.into, Into::Hammer { .. }), name == "hammer", "{who}");
            assert_eq!(matches!(m.into, Into::Push { .. }), name == "bend", "{who}");
            assert_eq!(matches!(m.into, Into::Scratch), name == "double", "{who}");
            assert_eq!(matches!(m.into, Into::Rake { .. }), name == "rake" && kind != Kind::Offbeat, "{who}");
            assert_eq!(matches!(m.ending, Ending::Fall { .. }), name == "fall", "{who}");
            assert_eq!(matches!(m.ending, Ending::Dive { .. }), name == "drop", "{who}");
            assert_eq!(matches!(m.length, Length::Chop(_)), matches!(name, "chop" | "stab" | "stop" | "double" | "splash"), "{who}");
            assert_eq!(matches!(m.again, Again::Tremolo), name == "tremolo", "{who}");
            assert_eq!(matches!(m.again, Again::Shake(_)), name == "shake", "{who}");
            assert_eq!((m.means == Means::Bow, m.means == Means::Knock), (name == "bow", name == "knock"), "{who}");
            let with = match name {
                "octave" => matches!(m.with, With::Octave),
                "splash" => matches!(m.with, With::Splash(_)),
                "drop" => matches!(m.with, With::Throw),
                "quack" => matches!(m.with, With::Quack),
                "slap" => matches!(m.with, With::Clack(_)),
                _ => m.with == With::Nothing,
            };
            assert!(with, "{who}");
        }
    }

    #[test]
    fn numbers_make_sense() {
        for (kind, name, m) in all() {
            let who = format!("{kind:?} {name}");
            assert!(m.place.abs() <= 0.5 && m.hardness.abs() <= 0.5 && (0.0..=1.0).contains(&m.palm), "{who}");
            assert!((0.3..=2.0).contains(&m.strength) && (0.0..=1.0).contains(&m.snap) && m.strum > 0.0, "{who}");
            assert!(!m.line || kind.is_guitar(), "{who}");
            // A touch leads to another style that stays what it is under the same touch.
            for other in [m.soft, m.hard].into_iter().flatten() {
                assert!((other as usize) < STYLES, "{who}");
                let soft = |style: u8| touched(kind, style, 0.1, (0.2, 0.9));
                assert_eq!(soft(soft(other)), soft(other), "{who}");
            }
        }
    }

    #[test]
    fn a_very_soft_touch_is_a_ghost_and_a_very_hard_one_digs() {
        let name = |k: Kind, style: &str, v: f32| k.styles()[touched(k, k.style_named(style).unwrap() as u8, v, (0.225, 0.94)) as usize].key;
        assert_eq!([0.1, 0.5, 1.0].map(|v| name(Kind::Upright, "finger", v)), ["ghost", "finger", "dig"]);
        assert_eq!([0.1, 0.5, 1.0].map(|v| name(Kind::Wacka, "stab", v)), ["scratch", "stab", "stab"]);
        assert_eq!([0.1, 0.5, 1.0].map(|v| name(Kind::Offbeat, "chop", v)), ["scratch", "chop", "chop"]);
        assert_eq!([0.1, 0.5, 1.0].map(|v| name(Kind::Roots, "finger", v)), ["ghost", "finger", "finger"]);
        // Who bows softly wants to bow softly.
        assert_eq!(name(Kind::Upright, "bow", 0.1), "bow");
        // At the ends of the two knobs nothing is a ghost, or an accent.
        assert_eq!([0.0, 1.0].map(|v| touched(Kind::Upright, 0, v, (0.0, 1.0))), [0, 0]);
    }

    #[test]
    fn the_hand_that_slaps_knows_the_same_styles() {
        let slapped = |i: usize| by_hand(Kind::Roots, i as u8, true, false);
        for (i, style) in Kind::Roots.styles().iter().enumerate() {
            let (m, own) = (slapped(i), manner(Kind::Roots, i as u8));
            assert_eq!((m.into, m.ending, m.with, m.ghost), (own.into, own.ending, own.with, own.ghost), "{}", style.key);
            assert_eq!(matches!(m.grip, Grip::Dead(_)), matches!(style.key, "ghost" | "mute"), "{}", style.key);
            assert_eq!(matches!(m.grip, Grip::Node(_)), style.key == "harmonic");
            assert_eq!(matches!(m.length, Length::Chop(_)), style.key == "stop");
            let tool = match style.key {
                "pick" => Tool::Pick,
                "stop" => Tool::Pop,
                _ => Tool::Slap,
            };
            assert_eq!(m.means, Means::Pluck(tool), "{}", style.key);
            for other in [m.soft, m.hard].into_iter().flatten() {
                assert!(!slapped(other.into()).soft.is_some_and(|s| slapped(s.into()).soft.is_some()), "{}", style.key);
            }
        }
        // On nothing else, and only the one style for a hard pick.
        for kind in Kind::INSTRUMENTS {
            for i in 0..STYLES as u8 {
                assert_eq!(by_hand(kind, i, true, true) == manner(kind, i), kind != Kind::Roots, "{kind:?} {i}");
                assert_eq!(by_hand(kind, i, false, true) == manner(kind, i), (kind, i) != (Kind::Roots, PICK), "{kind:?} {i}");
            }
        }
        assert_eq!(Kind::Roots.styles()[usize::from(PICK)].key, "pick");
    }

    #[test]
    fn right_hand_keys_are_as_designed() {
        for kind in Kind::INSTRUMENTS {
            let names: Vec<_> = (0..12).map(|i| right(kind, i).map(|r| r.name)).collect();
            assert!(names[..11].iter().all(Option::is_some) && names[11].is_none(), "the B stops the strings");
        }
        assert_eq!(right(Kind::Roots, 2).map(|r| r.degree), Some(Degree::Fifth));
        assert_eq!(right(Kind::Wacka, 5).map(|r| (r.stroke, r.style)), Some((Stroke::Up, Some(2))));
    }
}
