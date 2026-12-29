//! Every parameter of the section, as one flat table.
//!
//! First what the whole section does, then the same block for each of the three players. A
//! parameter's index is [`section`]`(offset)` or [`player`]`(who, offset)`. Indices may change
//! between versions; ids and keys may not. New parameters go at the END of their block.

use dsp_kit::spec::{Shape, Spec};
use std::sync::LazyLock;

const fn pct(key: &'static str, name: &'static str, default: f32, hint: &'static str) -> Spec {
    Spec { key, name, min: 0.0, max: 1.0, default, shape: Shape::Percent, hint }
}
const fn bi(key: &'static str, name: &'static str, default: f32, hint: &'static str) -> Spec {
    Spec { key, name, min: -1.0, max: 1.0, default, shape: Shape::Percent, hint }
}
const fn on(key: &'static str, name: &'static str, default: bool, hint: &'static str) -> Spec {
    Spec { key, name, min: 0.0, max: 1.0, default: default as u8 as f32, shape: Shape::Toggle, hint }
}
const fn pick(key: &'static str, name: &'static str, labels: &'static [&'static str], default: usize, hint: &'static str) -> Spec {
    Spec { key, name, min: 0.0, max: (labels.len() - 1) as f32, default: default as f32, shape: Shape::Choice(labels), hint }
}
const fn steps(key: &'static str, name: &'static str, min: f32, max: f32, default: f32, hint: &'static str) -> Spec {
    Spec { key, name, min, max, default, shape: Shape::Steps, hint }
}
const fn lin(key: &'static str, name: &'static str, (min, max, default): (f32, f32, f32), unit: &'static str, hint: &'static str) -> Spec {
    Spec { key, name, min, max, default, shape: Shape::Linear { decimals: 1, unit }, hint }
}
const fn log(key: &'static str, name: &'static str, (min, max, default): (f32, f32, f32), decimals: u8, unit: &'static str, hint: &'static str) -> Spec {
    Spec { key, name, min, max, default, shape: Shape::Log { decimals, unit }, hint }
}

/// Offsets inside a block, in table order.
macro_rules! offsets {
    ($($name:ident),+ $(,)?) => { offsets!(@ 0usize; $($name),+); };
    (@ $n:expr; $name:ident $(, $rest:ident)*) => { pub const $name: usize = $n; offsets!(@ $n + 1; $($rest),*); };
    (@ $n:expr;) => { pub const COUNT: usize = $n; };
}

/// How the next notes are played. Read when a note starts, so a pattern sets it per note.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Articulation {
    /// Tongued, held, let go.
    #[default]
    Plain,
    /// Stopped short by the tongue, however long the key is held.
    Stab,
    /// Hit hard, then back at once.
    Accent,
    /// Let go by falling: pitch and breath drop away.
    Fall,
    /// Let go by a rise.
    Doit,
    /// Bent up into the note from below.
    Scoop,
    /// A fast lip trill between two notes.
    Shake,
    /// Flutter in the brass, a voice sung along in the saxophone.
    Growl,
    /// Hit, dropped to a whisper and blown up again.
    Swell,
}

impl Articulation {
    pub const ALL: [Articulation; 9] = {
        use Articulation::*;
        [Plain, Stab, Accent, Fall, Doit, Scoop, Shake, Growl, Swell]
    };
    pub const NAMES: [&'static str; 9] = ["Plain", "Stab", "Accent", "Fall", "Doit", "Scoop", "Shake", "Growl", "Swell"];

    pub fn from_value(v: f32) -> Self {
        Self::ALL.get(v.max(0.0).round() as usize).copied().unwrap_or_default()
    }
}

pub mod sect {
    use super::*;
    offsets!(
        ARTICULATION, VOICING, MODE, BREATH, HAND, LOOSENESS, SPREAD, STAB, SWELL_TIME, SWELL_DIP, SLUR, SLIDE, VIBRATO, BEND, TUNE, AIR, VOLUME,
        BREATH_TONE, REED, SIZE, SEAT, SECTION_SPREAD, PHRASING
    );
    /// What the three play for one key; see `crate::voicing`.
    pub const VOICINGS: [&str; 10] =
        ["Unison", "Octaves", "Fifths", "Major", "Minor", "Seventh", "Minor Seventh", "Ninth", "Sixth", "Divide"];
    pub const MODES: [&str; 2] = ["Chords", "Solo"];
    pub const BREATH_TONES: [&str; 2] = ["As before", "Clean"];
    pub const REEDS: [&str; 2] = ["As before", "Open"];
    pub const SIZES: [&str; 3] = ["Tenor", "Alto", "Baritone"];
    pub const SPECS: [Spec; COUNT] = [
        pick("articulation", "Articulation", &Articulation::NAMES, 0, "How the next notes are played. Set it before a note, as often as you like."),
        pick("voicing", "Voicing", &VOICINGS, 0, "What the players make of one key. The key is the top note, for Seventh to Sixth the root. Divide deals a chord out, one key each."),
        pick("mode", "Mode", &MODES, 0, "Chords: every key its own note. Solo: a key pressed while another is held is slurred."),
        pct("breath", "Breath", 1.0, "How hard everybody blows, on top of the velocity. Turn it up through a note for a crescendo."),
        pct("hand", "Hand", 0.35, "Opens the hand or plunger before the bell, for players with the Hand mute: the wah."),
        pct("looseness", "Looseness", 0.35, "How far the players differ in time, tuning and force. 0 %: one machine."),
        pct("spread", "Spread", 1.0, "How far apart they stand."),
        log("stab", "Stab Length", (30.0, 600.0, 110.0), 0, "ms", "How long a stab sounds."),
        log("swell_time", "Swell Time", (100.0, 6000.0, 1100.0), 0, "ms", "How long the crescendo of a swell takes."),
        pct("swell_dip", "Swell Dip", 0.75, "How far a swell drops after its attack."),
        log("slur", "Slur", (5.0, 300.0, 28.0), 0, "ms", "Time of the change between slurred notes."),
        log("slide", "Slide", (20.0, 800.0, 90.0), 0, "ms", "Time the trombone's slide takes between slurred notes."),
        pct("vibrato", "Vibrato", 0.0, "Extra vibrato at once, as from the modulation wheel."),
        steps("bend", "Bend Range", 0.0, 12.0, 2.0, "Semitones of the pitch wheel."),
        lin("tune", "Tune", (-100.0, 100.0, 0.0), "ct", "Cents up or down."),
        pct("air", "Air", 0.35, "Breath and key noise."),
        Spec { key: "volume", name: "Volume", min: -60.0, max: 12.0, default: -9.0, shape: Shape::Linear { decimals: 1, unit: "dB" }, hint: "Loudness. All the way down is silence." },
        pick("breath_tone", "Breath Tone", &BREATH_TONES, 0, "Clean: breath that follows the tone instead of hiss, and lips and players without jitter. As before: as in the first sounds. Counts from the next note."),
        pick("sax_reed", "Saxophone Reed", &REEDS, 0, "Open: a saxophone that gets brighter the harder it is blown. As before: the covered one of the first sounds. Counts from the next note."),
        pick("sax_size", "Saxophone Size", &SIZES, 0, "Which saxophone. Only with the reed Open. Counts from the next note."),
        steps("seat", "Seat", 0.0, 7.0, 0.0, "Who plays. Give a second section another seat, and it is other people."),
        pct("section_spread", "Section Spread", 0.0, "How far the players of a section part: tuning, starts, vibrato and falls, on top of Looseness."),
        pct("phrasing", "Phrasing", 0.0, "In Solo: what a soloist does untold. Long notes swell, vibrato grows, some notes are scooped, short ones tongued by turns."),
    ];
}

pub mod play {
    use super::*;
    offsets!(
        ON, LEVEL, PAN, OCTAVE, MUTE, SOFT, LOUD, CURVE, BRIGHT, TONGUE, RELEASE, VIB_DEPTH, VIB_RATE, VIB_DELAY, SCOOP, SCOOP_TIME, FALL,
        FALL_TIME, DOIT, DOIT_TIME, SHAKE, SHAKE_RATE, GROWL, GROWL_RATE
    );
    pub const MUTES: [&str; 4] = ["Open", "Straight", "Cup", "Hand"];
    pub const SPECS: [Spec; COUNT] = [
        on("on", "On", true, "Whether this player is here."),
        lin("level", "Level", (-24.0, 12.0, 0.0), "dB", "Loudness."),
        bi("pan", "Position", 0.0, "Where on the stage."),
        steps("octave", "Octave", -2.0, 2.0, 0.0, "Octaves up or down. Notes the instrument does not have are moved by octaves too."),
        pick("mute", "Mute", &MUTES, 0, "What sits in or before the bell. Hand is moved by Hand."),
        pct("soft", "Softest", 0.12, "Breath of the lowest velocity."),
        pct("loud", "Loudest", 0.85, "Breath of the highest velocity. Near the top the brass blares."),
        bi("curve", "Dynamics", 0.0, "Bends the way from soft to loud: to the right the middle velocities are blown harder."),
        bi("bright", "Brightness", 0.0, "Embouchure and angle of the bell: covered to the left, straight at you to the right."),
        pct("tongue", "Tongue", 0.5, "How hard notes are tongued."),
        log("release", "Release", (15.0, 600.0, 55.0), 0, "ms", "Time the breath takes to stop."),
        lin("vib_depth", "Vibrato Depth", (0.0, 100.0, 14.0), "ct", "Cents of the vibrato on held notes."),
        lin("vib_rate", "Vibrato Rate", (3.0, 8.0, 5.3), "Hz", "Speed of the vibrato."),
        log("vib_delay", "Vibrato Delay", (30.0, 3000.0, 450.0), 0, "ms", "How long a note stands still before the vibrato comes in."),
        lin("scoop", "Scoop Depth", (0.2, 7.0, 2.0), "st", "Semitones below the note a scoop starts."),
        log("scoop_time", "Scoop Time", (30.0, 600.0, 130.0), 0, "ms", "Time a scoop takes."),
        lin("fall", "Fall Depth", (1.0, 24.0, 9.0), "st", "Semitones a fall drops."),
        log("fall_time", "Fall Time", (80.0, 2500.0, 420.0), 0, "ms", "Time a fall takes."),
        lin("doit", "Doit Height", (1.0, 14.0, 6.0), "st", "Semitones a doit rises."),
        log("doit_time", "Doit Time", (80.0, 1500.0, 300.0), 0, "ms", "Time a doit takes."),
        lin("shake", "Shake Width", (0.5, 5.0, 2.5), "st", "Semitones between the two notes of a shake."),
        lin("shake_rate", "Shake Rate", (3.0, 10.0, 6.2), "Hz", "Speed of a shake."),
        pct("growl", "Growl Depth", 0.6, "Strength of the growl."),
        log("growl_rate", "Growl Rate", (15.0, 160.0, 26.0), 0, "Hz", "Speed of the flutter, or pitch of the voice in the saxophone."),
    ];
}

/// The players, in table order.
pub const PLAYERS: usize = 3;
pub const PLAYER_NAMES: [&str; PLAYERS] = ["Trumpet", "Trombone", "Saxophone"];
const PLAYER_KEYS: [&str; PLAYERS] = ["trumpet", "trombone", "sax"];
pub const TRUMPET: usize = 0;
pub const TROMBONE: usize = 1;
pub const SAX: usize = 2;

/// Number of parameters.
pub const PARAMS: usize = sect::COUNT + PLAYERS * play::COUNT;
/// Host ids: the section from 1000, the players from 2000, 3000 and 4000.
const IDS: u32 = 1000;

/// Index of a parameter of the section.
pub const fn section(offset: usize) -> usize {
    offset
}

/// Index of a parameter of player `who` (0..3).
pub const fn player(who: usize, offset: usize) -> usize {
    sect::COUNT + who * play::COUNT + offset
}

/// One row of the table.
#[derive(Debug)]
pub struct Param {
    /// Stable host id.
    pub id: u32,
    /// Stable saved-state key: "voicing", "trumpet_fall".
    pub key: String,
    /// Full name for the host: "Voicing", "Trumpet Fall Depth".
    pub name: String,
    pub spec: Spec,
    /// The player it belongs to; None for the section.
    pub player: Option<usize>,
}

static TABLE: LazyLock<Vec<Param>> = LazyLock::new(|| {
    let mut table = Vec::with_capacity(PARAMS);
    for (offset, spec) in sect::SPECS.iter().enumerate() {
        let (key, name) = (spec.key.to_owned(), spec.name.to_owned());
        table.push(Param { id: IDS + offset as u32, key, name, spec: *spec, player: None });
    }
    for who in 0..PLAYERS {
        for (offset, spec) in play::SPECS.iter().enumerate() {
            let mut spec = *spec;
            match (who, offset) {
                (TRUMPET, play::PAN) => spec.default = 0.0,
                (TROMBONE, play::PAN) => spec.default = 0.45,
                (SAX, play::PAN) => spec.default = -0.45,
                // A voice sung along, not a fluttering tongue.
                (SAX, play::GROWL_RATE) => spec.default = 92.0,
                (SAX, play::VIB_DEPTH) => spec.default = 20.0,
                (TROMBONE, play::VIB_RATE) => spec.default = 4.9,
                _ => {}
            }
            table.push(Param {
                id: IDS * (who as u32 + 2) + offset as u32,
                key: format!("{}_{}", PLAYER_KEYS[who], spec.key),
                name: format!("{} {}", PLAYER_NAMES[who], spec.name),
                spec,
                player: Some(who),
            });
        }
    }
    table
});

/// Every parameter. Built on first use, not for the audio thread.
pub fn table() -> &'static [Param] {
    &TABLE
}

/// Index of the parameter saved as `key`.
pub fn index_of(key: &str) -> Option<usize> {
    table().iter().position(|p| p.key == key)
}

/// A value for every parameter, by index in the table.
pub type Values = [f32; PARAMS];

pub fn defaults() -> Values {
    std::array::from_fn(|i| table()[i].spec.default)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_table_is_whole_and_nothing_in_it_is_named_twice() {
        assert_eq!(table().len(), PARAMS);
        let mut ids: Vec<_> = table().iter().map(|p| p.id).collect();
        let mut keys: Vec<_> = table().iter().map(|p| p.key.as_str()).collect();
        ids.sort_unstable();
        keys.sort_unstable();
        assert!(ids.windows(2).all(|w| w[0] != w[1]) && keys.windows(2).all(|w| w[0] != w[1]));
        for p in table() {
            let s = &p.spec;
            assert!(s.min < s.max && s.default == s.sanitize(s.default) && !s.hint.is_empty(), "{}", p.key);
        }
    }

    /// Saved projects and host automation depend on these.
    #[test]
    fn indices_ids_and_keys_belong_together() {
        let row = |i: usize| (table()[i].id, table()[i].key.as_str());
        assert_eq!(row(section(sect::ARTICULATION)), (1000, "articulation"));
        assert_eq!(row(section(sect::VOLUME)), (1016, "volume"));
        assert_eq!(row(section(sect::BREATH_TONE)), (1017, "breath_tone"));
        assert_eq!(row(section(sect::PHRASING)), (1022, "phrasing"));
        assert_eq!(row(player(TRUMPET, play::ON)), (2000, "trumpet_on"));
        assert_eq!(row(player(TROMBONE, play::MUTE)), (3004, "trombone_mute"));
        assert_eq!(row(player(SAX, play::GROWL_RATE)), (4023, "sax_growl_rate"));
        assert_eq!(index_of("sax_fall"), Some(player(SAX, play::FALL)));
        assert_eq!(index_of("sax_fell"), None);
    }

    #[test]
    fn articulations_are_the_choices_of_their_parameter() {
        for (i, a) in Articulation::ALL.into_iter().enumerate() {
            assert_eq!((a as usize, Articulation::from_value(i as f32)), (i, a));
        }
        assert_eq!(Articulation::from_value(99.0), Articulation::Plain);
    }
}
