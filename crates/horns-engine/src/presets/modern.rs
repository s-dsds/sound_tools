//! The clean sounds: breath without hiss, the open saxophones, soloists who shape their line and
//! sections of people who stand apart.

use super::{new, phrase, stabs, Note, Phrase, Preset};
use crate::params::Articulation::{self, *};
use crate::patch::Patch;

/// Everything of the clean player: the open saxophone of a size, and breath.
fn clean(name: &str, category: &str, sax: &str, air: f32) -> Patch {
    new(name, category).pick("breath_tone", "Clean").pick("sax_reed", "Open").pick("sax_size", sax).with("air", air)
}

/// The saxophone alone in the middle; the silent trumpet steps aside, so that the window can show both.
fn sax(name: &str, category: &str, size: &str, air: f32) -> Patch {
    clean(name, category, size, air).only(&["sax"]).solo().with("trumpet_pan", -0.35)
}

pub(super) fn solo() -> Vec<Preset> {
    let c = "Clean Solo";
    vec![
        (sax("Evening Alto", c, "Alto", 0.35).with("phrasing", 0.8).with("sax_vib_depth", 24.0).with("sax_vib_rate", 5.4)
            .with("sax_vib_delay", 380.0).with("sax_loud", 0.8).with("sax_soft", 0.2).with("sax_tongue", 0.4).with("slur", 32.0).level(-12.0), evening(64)),
        (sax("Smoky Tenor", c, "Tenor", 0.6).with("phrasing", 0.7).with("sax_vib_depth", 30.0).with("sax_vib_rate", 4.9)
            .with("sax_vib_delay", 300.0).with("sax_loud", 0.62).with("sax_soft", 0.1).with("sax_tongue", 0.22).with("sax_bright", -0.2)
            .with("sax_release", 110.0).with("slur", 40.0).level(-2.5), evening(56)),
        (sax("Shouting Tenor", c, "Tenor", 0.3).with("phrasing", 0.6).with("sax_vib_depth", 26.0).with("sax_vib_delay", 280.0)
            .with("sax_loud", 1.0).with("sax_soft", 0.35).with("sax_curve", 0.2).with("sax_tongue", 0.75).with("sax_growl", 0.55).level(-13.1), shout(58)),
        (clean("Lyric Trumpet", c, "Tenor", 0.3).only(&["trumpet"]).solo().with("phrasing", 0.7).with("trumpet_vib_depth", 18.0)
            .with("trumpet_vib_rate", 5.2).with("trumpet_vib_delay", 420.0).with("trumpet_loud", 0.72).with("trumpet_soft", 0.18)
            .with("trumpet_tongue", 0.4).with("trumpet_release", 80.0).level(-5.0), evening(67)),
        (clean("Plain Trombone", c, "Tenor", 0.3).only(&["trombone"]).solo().with("phrasing", 0.5).with("trombone_vib_depth", 14.0)
            .with("trombone_loud", 0.75).with("trombone_tongue", 0.45).with("slide", 60.0).level(-5.1), evening(52)),
    ]
}

pub(super) fn section() -> Vec<Preset> {
    let c = "Clean Section";
    vec![
        (clean("Tight Hits", c, "Tenor", 0.25).voices("Seventh").how(Stab).with("stab", 95.0).with("section_spread", 0.45).with("looseness", 0.25)
            .each("tongue", 0.85).each("bright", 0.1).each("curve", 0.3).level(-14.0), funk_hits(60)),
        (clean("Riff Unison", c, "Tenor", 0.25).voices("Octaves").with("section_spread", 0.4).each("tongue", 0.7).each("release", 40.0)
            .each("curve", 0.2).each("vib_depth", 10.0).level(-12.0), march(70)),
        (clean("Upbeat Stabs", c, "Tenor", 0.25).voices("Octaves").how(Stab).with("stab", 70.0).with("section_spread", 0.3).with("looseness", 0.25)
            .each("tongue", 0.85).each("curve", 0.3).level(-12.0), stabs(70)),
        (clean("Hits and Falls Clean", c, "Tenor", 0.25).voices("Seventh").how(Fall).with("section_spread", 0.5).with("looseness", 0.25)
            .each("tongue", 0.85).each("curve", 0.3).each("fall", 9.0).each("fall_time", 420.0).level(-13.6), falls(60)),
        (clean("Evening Brass", c, "Alto", 0.35).voices("Divide").with("section_spread", 0.35).each("loud", 0.6).each("tongue", 0.3)
            .each("bright", -0.15).each("release", 130.0).each("vib_delay", 700.0).with("swell_time", 1500.0).with("swell_dip", 0.5).level(-4.0), swells()),
        (clean("Low Pair", c, "Baritone", 0.25).only(&["trombone", "sax"]).with("trombone_pan", 0.35).with("sax_pan", -0.35).with("sax_octave", -1.0)
            .with("seat", 3.0).with("section_spread", 0.4).each("tongue", 0.75).each("release", 40.0).each("curve", 0.2).level(-9.5), march(55)),
    ]
}

fn at(root: u8, step: i8) -> u8 {
    root.saturating_add_signed(step)
}

/// A slow line in major with room for the vibrato.
fn evening(root: u8) -> Phrase {
    let n = |beat, len, step, v| (beat, len, at(root, step), v, None);
    phrase(92.0, 16.0, &[
        n(0.5, 0.45, 0, 0.55), n(1.0, 0.55, 4, 0.6), n(1.5, 2.3, 7, 0.8), n(4.0, 0.55, 9, 0.7), n(4.5, 0.55, 7, 0.6), n(5.0, 2.4, 4, 0.7),
        n(8.0, 0.55, 2, 0.6), n(8.5, 0.55, 4, 0.65), n(9.0, 2.6, 12, 0.95), n(12.0, 0.8, 11, 0.75), n(12.75, 0.8, 7, 0.65), n(13.5, 2.3, 9, 0.7),
    ])
}

/// Short words and long cries; the highest is growled.
fn shout(root: u8) -> Phrase {
    let n = |beat, len, step, v| (beat, len, at(root, step), v, None);
    let growled: Note = (9.0, 2.2, at(root, 12), 1.0, Some(Growl));
    phrase(116.0, 16.0, &[
        n(0.0, 0.3, 0, 0.8), n(0.5, 0.3, 0, 0.75), n(1.0, 0.55, 3, 0.85), n(1.5, 1.9, 5, 0.95), n(4.0, 0.3, 7, 0.85), n(4.5, 0.55, 10, 0.9),
        n(5.0, 0.55, 7, 0.8), n(5.5, 1.8, 5, 0.9), n(8.0, 0.55, 7, 0.9), n(8.5, 0.55, 10, 0.95), growled, n(12.0, 0.4, 10, 0.85),
        n(12.5, 0.55, 7, 0.8), n(13.0, 0.55, 3, 0.8), n(13.5, 2.0, 0, 0.9),
    ])
}

/// Hits of a funk band: on the one, and pushed ahead of the beat.
fn funk_hits(root: u8) -> Phrase {
    let n = |beat, step, v| (beat, 0.25, at(root, step), v, None);
    phrase(104.0, 16.0, &[
        n(0.0, 0, 1.0), n(2.75, 0, 0.8), n(3.5, 0, 0.9), n(4.0, 0, 0.95), n(5.75, 0, 0.75), n(6.5, 3, 0.95), n(8.0, 0, 1.0), n(10.75, 0, 0.8),
        n(11.5, -2, 0.9), n(12.0, 0, 0.95), n(13.5, 0, 0.8), n(14.0, 1, 0.9), n(14.75, 2, 1.0),
    ])
}

/// The same with long ones that fall.
fn falls(root: u8) -> Phrase {
    let s = |beat, step, v| (beat, 0.2, at(root, step), v, Some(Stab));
    let l = |beat, len, step, v| (beat, len, at(root, step), v, None);
    phrase(104.0, 16.0, &[
        s(0.0, 0, 0.95), s(0.75, 0, 0.8), l(1.5, 0.7, 0, 0.95), s(4.0, 0, 0.9), l(6.5, 0.8, 3, 1.0), s(8.0, 0, 0.95), s(8.75, 0, 0.8),
        l(9.5, 0.9, 0, 0.95), s(12.0, -2, 0.9), l(13.5, 1.1, 0, 1.0),
    ])
}

/// A tune in minor for the whole band, straight ahead.
fn march(root: u8) -> Phrase {
    let n = |beat, len, step, v| (beat, len, at(root, step), v, None);
    phrase(146.0, 16.0, &[
        n(0.0, 0.8, 0, 0.9), n(1.0, 0.4, -2, 0.75), n(1.5, 0.9, 0, 0.9), n(2.5, 0.4, 3, 0.8), n(3.0, 0.8, 2, 0.85), n(4.0, 0.4, 0, 0.8),
        n(4.5, 0.4, -2, 0.75), n(5.0, 2.4, -5, 0.9), n(8.0, 0.8, 0, 0.9), n(9.0, 0.4, 2, 0.75), n(9.5, 0.9, 3, 0.95), n(10.5, 0.4, 5, 0.85),
        n(11.0, 0.8, 3, 0.85), n(12.0, 0.4, 2, 0.8), n(12.5, 0.4, -2, 0.75), n(13.0, 2.4, 0, 0.95),
    ])
}

/// Soft chords, the second of each pair swelling.
fn swells() -> Phrase {
    let chord = |beat: f64, len: f64, keys: [u8; 3], how: Articulation| keys.map(|key| (beat, len, key, 0.65, Some(how)));
    phrase(92.0, 16.0, &[
        chord(0.0, 3.6, [57, 60, 64], Plain), chord(4.0, 3.6, [55, 60, 64], Swell), chord(8.0, 3.6, [57, 62, 65], Plain),
        chord(12.0, 3.6, [55, 59, 62], Swell),
    ].concat())
}
