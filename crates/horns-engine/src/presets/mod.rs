//! The factory patches, and a short phrase for each that shows what it is for.
//!
//! `level(...)` at the end of each is measured, not guessed: `horns-render --measure` prints how
//! far a patch playing its phrase is from the common loudness, and `tests/presets.rs` holds them
//! all to it.

mod modern;

use crate::params::Articulation::{self, *};
use crate::patch::Patch;
use crate::render::RenderNote;
use std::sync::LazyLock;

/// A phrase: notes, their tempo and how many beats it lasts.
#[derive(Clone, Debug, PartialEq)]
pub struct Phrase {
    pub notes: Vec<RenderNote>,
    pub bpm: f64,
    pub beats: f64,
}

impl Phrase {
    /// The whole phrase and time for the last note to end.
    pub fn seconds(&self) -> f64 {
        self.beats * 60.0 / self.bpm + 0.6
    }
}

/// Beat, length, key and velocity of a note, and how it is played (None: as the patch says).
type Note = (f64, f64, u8, f32, Option<Articulation>);

fn phrase(bpm: f64, beats: f64, notes: &[Note]) -> Phrase {
    let note = |&(beat, beats, key, velocity, how): &Note| RenderNote { beat, beats, key, velocity, how };
    Phrase { notes: notes.iter().map(note).collect(), bpm, beats }
}

type Preset = (Patch, Phrase);

static ALL: LazyLock<Vec<Preset>> = LazyLock::new(|| {
    let init = (Patch::init(), tune());
    [vec![init], ska(), rocksteady(), dub(), funk(), leads(), pads(), slides(), singles(), modern::solo(), modern::section()].concat()
});
static PATCHES: LazyLock<Vec<Patch>> = LazyLock::new(|| ALL.iter().map(|p| p.0.clone()).collect());

/// Every factory patch, the init patch first. Built on first use, not for the audio thread.
pub fn factory_patches() -> &'static [Patch] {
    &PATCHES
}

/// A phrase that suits factory patch `index`; a plain tune for a number there is no patch for.
pub fn factory_phrase(index: usize) -> Phrase {
    ALL.get(index).map_or_else(tune, |p| p.1.clone())
}

const PLAYERS: [&str; 3] = ["trumpet", "trombone", "sax"];

impl Patch {
    /// The same setting for every player.
    fn each(self, key: &str, value: f32) -> Self {
        PLAYERS.iter().fold(self, |p, who| p.with(&format!("{who}_{key}"), value))
    }
    /// Only these play; one alone stands in the middle and is not loose with anybody.
    fn only(self, who: &[&str]) -> Self {
        let p = PLAYERS.iter().fold(self, |p, w| p.with(&format!("{w}_on"), f32::from(u8::from(who.contains(w)))));
        match who {
            [one] => p.with(&format!("{one}_pan"), 0.0).with("looseness", 0.2),
            _ => p,
        }
    }
    fn how(self, how: Articulation) -> Self {
        self.pick("articulation", Articulation::NAMES[how as usize])
    }
    fn voices(self, voicing: &str) -> Self {
        self.pick("voicing", voicing)
    }
    fn solo(self) -> Self {
        self.pick("mode", "Solo")
    }
    fn muted(self, who: &str, mute: &str) -> Self {
        self.pick(&format!("{who}_mute"), mute)
    }
    fn level(self, db: f32) -> Self {
        self.with("volume", db)
    }
}

fn new(name: &str, category: &str) -> Patch {
    Patch::named(name, category)
}

// ---- phrases ----------------------------------------------------------------------------------

fn tune() -> Phrase {
    phrase(110.0, 8.0, &[
        (0.0, 0.9, 60, 0.7, None), (1.0, 0.45, 64, 0.7, None), (1.5, 0.45, 65, 0.7, None), (2.0, 1.8, 67, 0.8, None),
        (4.0, 0.9, 69, 0.8, None), (5.0, 0.45, 67, 0.7, None), (5.5, 0.45, 64, 0.65, None), (6.0, 1.9, 62, 0.7, None),
    ])
}

/// Short answers on and between the beats.
fn stabs(top: u8) -> Phrase {
    let n = |beat, step: i8, v| (beat, 0.3, top.saturating_add_signed(step), v, None);
    phrase(152.0, 8.0, &[
        n(0.0, 0, 0.95), n(0.5, 0, 0.75), n(1.5, 3, 0.9), n(2.5, 0, 0.8), n(3.0, -2, 0.9), n(4.0, 0, 0.95), n(4.5, 0, 0.75),
        n(5.5, 5, 0.95), n(6.0, 3, 0.8), n(6.5, 0, 0.9), n(7.5, -2, 0.85),
    ])
}

/// A melody in minor for the whole band.
fn riff(root: u8) -> Phrase {
    let n = |beat, len, step: u8, v| (beat, len, root + step, v, None);
    phrase(148.0, 16.0, &[
        n(0.0, 0.45, 0, 0.8), n(0.5, 0.45, 3, 0.8), n(1.0, 0.9, 7, 0.95), n(2.0, 0.45, 5, 0.75), n(2.5, 0.45, 3, 0.75), n(3.0, 0.9, 5, 0.9),
        n(4.0, 0.45, 0, 0.8), n(4.5, 0.45, 3, 0.8), n(5.0, 2.6, 0, 0.9), n(8.0, 0.45, 7, 0.85), n(8.5, 0.45, 7, 0.75), n(9.0, 0.9, 10, 0.95),
        n(10.0, 0.45, 8, 0.8), n(10.5, 0.45, 7, 0.75), n(11.0, 0.9, 5, 0.85), n(12.0, 0.9, 3, 0.8), n(13.0, 2.7, 0, 0.9),
    ])
}

/// A slow song.
fn ballad(root: u8) -> Phrase {
    let n = |beat, len, step: u8, v| (beat, len, root + step, v, None);
    phrase(84.0, 16.0, &[
        n(0.0, 1.4, 7, 0.7), n(1.5, 0.45, 5, 0.55), n(2.0, 1.9, 4, 0.65), n(4.0, 1.0, 5, 0.6), n(5.0, 0.95, 7, 0.65), n(6.0, 1.9, 9, 0.75),
        n(8.0, 1.4, 12, 0.85), n(9.5, 0.45, 9, 0.6), n(10.0, 1.9, 7, 0.7), n(12.0, 0.95, 5, 0.6), n(13.0, 0.9, 2, 0.55), n(14.0, 1.9, 0, 0.65),
    ])
}

/// Few notes and much room between them.
fn sparse(root: u8, bpm: f64) -> Phrase {
    let n = |beat, len, step: u8, v| (beat, len, root + step, v, None);
    phrase(bpm, 16.0, &[
        n(0.5, 0.4, 7, 0.7), n(1.0, 1.7, 10, 0.75), n(4.5, 0.4, 7, 0.65), n(5.0, 0.45, 5, 0.6), n(5.5, 1.8, 3, 0.7), n(8.5, 0.4, 12, 0.8),
        n(9.0, 2.3, 10, 0.75), n(12.5, 0.4, 5, 0.6), n(13.0, 2.2, 0, 0.7),
    ])
}

/// Hits on the one and in the gaps, the long ones played as `end`.
fn hits(root: u8, end: Articulation) -> Phrase {
    let s = |beat, step: i8, v| (beat, 0.2, root.saturating_add_signed(step), v, Some(Stab));
    let l = |beat, len, step: i8, v| (beat, len, root.saturating_add_signed(step), v, Some(end));
    phrase(108.0, 16.0, &[
        s(0.0, 0, 0.95), s(0.75, 0, 0.8), l(1.5, 0.6, 0, 0.95), s(3.5, -2, 0.85), s(4.0, 0, 0.95), l(6.5, 0.7, 3, 1.0), s(8.0, 0, 0.95),
        s(8.75, 0, 0.8), s(9.5, 3, 0.9), l(10.0, 0.9, 5, 0.95), s(12.0, 0, 0.9), s(12.75, -2, 0.85), l(13.5, 1.2, 0, 1.0),
    ])
}

/// A quick line with slurs, for one voice.
fn solo_line(root: u8) -> Phrase {
    let n = |beat, len, step: u8, v| (beat, len, root + step, v, None);
    phrase(112.0, 16.0, &[
        n(0.0, 0.3, 0, 0.75), n(0.5, 0.55, 3, 0.8), n(1.0, 0.55, 5, 0.8), n(1.5, 1.9, 7, 0.95), n(4.0, 0.3, 10, 0.85), n(4.5, 0.55, 7, 0.75),
        n(5.0, 0.55, 5, 0.75), n(5.5, 0.4, 3, 0.7), n(6.0, 1.7, 5, 0.9), n(8.0, 0.55, 12, 0.95), n(8.5, 0.55, 10, 0.85), n(9.0, 2.4, 12, 1.0),
        n(12.0, 0.4, 10, 0.8), n(12.5, 0.55, 7, 0.75), n(13.0, 0.55, 5, 0.75), n(13.5, 2.2, 0, 0.85),
    ])
}

/// Chords of three keys, held.
fn chords(bpm: f64) -> Phrase {
    let chord = |beat: f64, keys: [u8; 3]| keys.map(|key| (beat, 3.9, key, 0.6, None));
    phrase(bpm, 16.0, &[chord(0.0, [60, 63, 67]), chord(4.0, [60, 65, 68]), chord(8.0, [58, 62, 67]), chord(12.0, [60, 63, 67])].concat())
}

/// One line over a chord for voicings that make their own.
fn held(keys: [u8; 4], bpm: f64) -> Phrase {
    phrase(bpm, 16.0, &std::array::from_fn::<Note, 4, _>(|i| (4.0 * i as f64, 3.8, keys[i], 0.65, None)))
}

// ---- patches ----------------------------------------------------------------------------------

fn ska() -> Vec<Preset> {
    let c = "Ska";
    vec![
        (new("Offbeat Stabs", c).voices("Octaves").how(Stab).with("stab", 85.0).each("tongue", 0.8).each("bright", 0.25).each("curve", 0.3)
            .with("looseness", 0.25).level(-9.2), stabs(69)),
        (new("Major Stabs", c).voices("Major").how(Stab).with("stab", 95.0).each("tongue", 0.75).each("bright", 0.2).each("curve", 0.3)
            .with("looseness", 0.25).level(-9.8), stabs(72)),
        (new("Minor Stabs", c).voices("Minor").how(Stab).with("stab", 95.0).each("tongue", 0.75).each("bright", 0.15).each("curve", 0.3)
            .with("looseness", 0.25).level(-9.4), stabs(72)),
        (new("Marching Riff", c).voices("Octaves").each("tongue", 0.7).each("release", 35.0).each("curve", 0.2).each("vib_depth", 9.0)
            .level(-10.1), riff(62)),
        (new("Unison Shout", c).each("tongue", 0.8).each("loud", 0.95).each("bright", 0.3).each("release", 35.0).with("looseness", 0.45)
            .level(-13.9), riff(60)),
        (new("Punchy Accents", c).voices("Fifths").how(Accent).each("tongue", 0.85).each("release", 40.0).each("bright", 0.15)
            .level(-8.1), riff(64)),
    ]
}

fn rocksteady() -> Vec<Preset> {
    let c = "Rocksteady";
    vec![
        (new("Trombone Melody", c).only(&["trombone"]).solo().with("trombone_bright", -0.15).with("trombone_loud", 0.7).with("trombone_tongue", 0.35)
            .with("trombone_vib_depth", 24.0).with("trombone_vib_delay", 380.0).with("slide", 75.0).level(-1.3), ballad(55)),
        (new("Easy Section", c).voices("Major").each("loud", 0.65).each("tongue", 0.4).each("bright", -0.2).each("release", 90.0)
            .level(-3.5), ballad(67)),
        (new("Trumpet over Trombone", c).only(&["trumpet", "trombone"]).voices("Octaves").with("trumpet_pan", -0.3).with("trombone_pan", 0.3)
            .each("loud", 0.72).each("vib_depth", 16.0).each("tongue", 0.4).level(-4.6), ballad(64)),
        (new("Mellow Tenor", c).only(&["sax"]).solo().with("sax_bright", -0.3).with("sax_loud", 0.62).with("sax_tongue", 0.3).with("sax_vib_depth", 28.0)
            .with("air", 0.55).level(3.0), ballad(55)),
    ]
}

fn dub() -> Vec<Preset> {
    let c = "Dub";
    vec![
        (new("Cup Mute Trumpet", c).only(&["trumpet"]).solo().muted("trumpet", "Cup").with("trumpet_loud", 0.68).with("trumpet_tongue", 0.35)
            .with("trumpet_vib_depth", 20.0).with("air", 0.5).level(2.8), sparse(64, 76.0)),
        (new("Faraway Trombone", c).only(&["trombone"]).solo().muted("trombone", "Cup").with("trombone_loud", 0.7).with("trombone_tongue", 0.3)
            .with("trombone_vib_depth", 26.0).with("slide", 140.0).level(2.3), sparse(52, 74.0)),
        (new("Minor Shot", c).voices("Minor").how(Stab).with("stab", 140.0).each("tongue", 0.6).each("bright", -0.15).each("loud", 0.8)
            .level(-4.2), sparse(64, 76.0)),
        (new("Straight Mute Stabs", c).voices("Fifths").how(Stab).with("stab", 80.0).muted("trumpet", "Straight").muted("trombone", "Straight")
            .each("tongue", 0.7).level(-7.6), stabs(69)),
        (new("Talking Trombone", c).only(&["trombone"]).solo().muted("trombone", "Hand").with("hand", 0.55).with("trombone_loud", 0.8)
            .with("slide", 110.0).level(0.7), sparse(50, 78.0)),
        (new("Dread Octaves", c).voices("Octaves").each("bright", -0.35).each("loud", 0.72).each("vib_depth", 22.0).each("vib_delay", 250.0)
            .with("looseness", 0.55).level(-5.0), sparse(62, 74.0)),
    ]
}

fn funk() -> Vec<Preset> {
    let c = "Funk";
    vec![
        (new("Hits with Falls", c).voices("Seventh").how(Fall).each("tongue", 0.85).each("bright", 0.3).each("curve", 0.35).each("fall", 10.0)
            .each("fall_time", 380.0).with("looseness", 0.25).level(-11.5), hits(62, Fall)),
        (new("Ninth Stabs", c).voices("Ninth").how(Stab).with("stab", 90.0).each("tongue", 0.9).each("bright", 0.3).each("curve", 0.35)
            .with("looseness", 0.2).level(-11.4), hits(58, Stab)),
        (new("Long Fall Offs", c).voices("Octaves").how(Fall).each("tongue", 0.8).each("bright", 0.25).each("fall", 17.0).each("fall_time", 950.0)
            .level(-11.7), hits(70, Fall)),
        (new("Doit Hits", c).voices("Seventh").how(Doit).each("tongue", 0.85).each("bright", 0.25).each("doit", 5.0).each("doit_time", 260.0)
            .level(-11.6), hits(60, Doit)),
        (new("Shaking Section", c).voices("Octaves").how(Shake).each("tongue", 0.8).each("bright", 0.3).each("loud", 0.95).level(-13.1),
            hits(69, Shake)),
        (new("Swell and Cut", c).voices("Sixth").how(Swell).with("swell_time", 750.0).each("bright", 0.25).each("release", 30.0).level(-10.4),
            held([58, 60, 58, 63], 108.0)),
        (new("Unison Line", c).each("tongue", 0.8).each("release", 30.0).each("bright", 0.25).each("vib_depth", 6.0).each("curve", 0.25)
            .level(-12.9), solo_line(58)),
    ]
}

fn leads() -> Vec<Preset> {
    let c = "Lead";
    vec![
        (new("Tenor Lead", c).only(&["sax"]).solo().with("sax_bright", 0.2).with("sax_loud", 0.95).with("sax_vib_depth", 26.0).with("sax_vib_delay", 320.0)
            .with("sax_scoop", 1.2).level(-7.4), solo_line(58)),
        (new("Growling Tenor", c).only(&["sax"]).solo().how(Growl).with("sax_growl", 0.8).with("sax_bright", 0.35).with("sax_loud", 1.0)
            .with("sax_soft", 0.35).with("sax_vib_depth", 30.0).level(-7.5), solo_line(56)),
        (new("Blaring Trumpet", c).only(&["trumpet"]).solo().with("trumpet_loud", 1.0).with("trumpet_soft", 0.45).with("trumpet_bright", 0.35)
            .with("trumpet_tongue", 0.75).with("trumpet_vib_depth", 28.0).level(-11.4), solo_line(67)),
        (new("Wah Trumpet", c).only(&["trumpet"]).solo().muted("trumpet", "Hand").with("hand", 0.3).with("trumpet_loud", 0.9).with("trumpet_vib_depth", 24.0)
            .level(-3.9), solo_line(65)),
        (new("Flutter Trombone", c).only(&["trombone"]).solo().how(Growl).with("trombone_growl", 0.7).with("trombone_loud", 0.95).with("slide", 70.0)
            .level(-3.1), solo_line(48)),
    ]
}

fn pads() -> Vec<Preset> {
    let c = "Pads";
    let soft = |p: Patch| p.each("tongue", 0.05).each("release", 320.0).each("loud", 0.5).each("bright", -0.35).each("vib_delay", 900.0).with("looseness", 0.8);
    vec![
        (soft(new("Soft Section", c)).voices("Divide").level(-0.7), chords(80.0)),
        (soft(new("Slow Crescendo", c)).voices("Minor").how(Swell).with("swell_time", 2600.0).with("swell_dip", 0.5).each("loud", 0.62).level(-2.2),
            held([72, 70, 67, 72], 84.0)),
        (soft(new("Trombone Choir", c)).only(&["trombone"]).with("looseness", 0.8).level(-2.3), chords(76.0)),
        (soft(new("Muted Choir", c)).voices("Divide").muted("trumpet", "Cup").muted("trombone", "Cup").each("loud", 0.6).level(0.0), chords(80.0)),
    ]
}

fn slides() -> Vec<Preset> {
    let c = "Slides";
    vec![
        (new("Trombone Slide", c).only(&["trombone"]).solo().with("slide", 260.0).with("trombone_tongue", 0.45).with("trombone_loud", 0.85)
            .with("trombone_vib_depth", 20.0).level(-6.8), solo_line(50)),
        (new("Scooped Section", c).voices("Octaves").how(Scoop).each("scoop", 2.5).each("scoop_time", 170.0).level(-10.3), riff(64)),
        (new("Lazy Scoop Tenor", c).only(&["sax"]).solo().how(Scoop).with("sax_scoop", 1.6).with("sax_scoop_time", 220.0).with("sax_vib_depth", 30.0)
            .with("sax_loud", 0.75).level(0.4), ballad(56)),
    ]
}

fn singles() -> Vec<Preset> {
    let c = "Single";
    vec![
        (new("Trumpet", c).only(&["trumpet"]).level(-3.7), tune()),
        (new("Trombone", c).only(&["trombone"]).with("slide", 45.0).level(-4.2), Phrase { notes: lower(tune().notes, 12), ..tune() }),
        (new("Tenor Saxophone", c).only(&["sax"]).level(-1.9), Phrase { notes: lower(tune().notes, 5), ..tune() }),
        (new("Dealt Chords", c).voices("Divide").each("tongue", 0.6).level(-6.3), chords(120.0)),
    ]
}

fn lower(notes: Vec<RenderNote>, by: u8) -> Vec<RenderNote> {
    notes.into_iter().map(|n| RenderNote { key: n.key - by, ..n }).collect()
}
