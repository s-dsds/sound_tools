//! Colours: one per drum model and one for samples, so a pad's colour says what it plays, and a
//! palette for pads the user colours by hand.

use crate::doc::{LayerDoc, PadDoc, SourceDoc, COLORS};
use drum_synth::Model;
use ui_kit::Color;

/// The palette for pads coloured by hand: palette index `n` (1..=16) is entry `n − 1`.
pub const PALETTE: [(&str, u32); COLORS as usize] = [
    ("Red", 0xff5468),
    ("Orange", 0xff7a3d),
    ("Amber", 0xffa83d),
    ("Yellow", 0xf2d64b),
    ("Lime", 0xb5e05a),
    ("Green", 0x5fd47a),
    ("Teal", 0x35d6c2),
    ("Cyan", 0x4fd2f0),
    ("Sky", 0x5fb0ff),
    ("Blue", 0x5b7cff),
    ("Indigo", 0x8a7bff),
    ("Violet", 0xb07cff),
    ("Magenta", 0xe06ad8),
    ("Pink", 0xff6fa8),
    ("Sand", 0xd8b98c),
    ("Grey", 0x9aa3b5),
];

/// Text on a lit surface.
pub const INK: Color = Color::hex(0x14161b);

/// The colour of samples.
pub const SAMPLE: Color = Color::hex(0x5fb0ff);

/// Whether text reads better dark ([`INK`]) than light on `background`: past the brightness
/// where black and white text stand out from it equally.
pub fn wants_ink(background: Color) -> bool {
    let linear = |c: u8| {
        let c = f32::from(c) / 255.0;
        if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
    };
    let luminance = 0.2126 * linear(background.0) + 0.7152 * linear(background.1) + 0.0722 * linear(background.2);
    luminance > 0.18
}

/// The colour of a drum model.
pub fn model_color(model: Model) -> Color {
    Color::hex(match model {
        Model::Kick => 0xff7a3d,
        Model::Snare => 0xffc94a,
        Model::Tom => 0xb07cff,
        Model::Hat => 0x35d6c2,
        Model::Cymbal => 0x8fd95b,
        Model::Clap => 0xff6fa8,
        Model::Perc => 0xe0a26a,
        // The played drums wear the same colours, a little warmer.
        Model::PlayedKick => 0xff6a33,
        Model::PlayedSnare => 0xffbe3a,
        Model::PlayedTom => 0xba78ff,
        Model::PlayedHat => 0x3ad0b0,
        Model::PlayedCymbal => 0xa2d650,
        Model::Stick => 0xe89a58,
        Model::HandDrum => 0xd98a5a,
        // The club ones a little colder.
        Model::ClubKick => 0xff7f5c,
        Model::ClubSnare => 0xf7d264,
        Model::ClubHat => 0x3fd0e0,
        Model::ClubRide => 0x86dc86,
        Model::ClubClap => 0xf57cc0,
    })
}

/// The colour of what a layer plays.
pub fn layer_color(layer: &LayerDoc) -> Color {
    match &layer.source {
        SourceDoc::Synth(sound) => model_color(sound.model),
        SourceDoc::Sample { .. } => SAMPLE,
    }
}

/// Palette entry `n` (1..=16); None for 0 (automatic) and anything out of the palette.
pub fn palette(n: u8) -> Option<Color> {
    let i = usize::from(n.checked_sub(1)?);
    PALETTE.get(i).map(|(_, rgb)| Color::hex(*rgb))
}

/// The colour a pad is drawn in: its own if it has one, otherwise the colour of what its first
/// unmuted layer plays (of any layer if all are muted). None for an empty pad without its own.
pub fn pad_color(pad: &PadDoc) -> Option<Color> {
    if let Some(own) = palette(pad.color) {
        return Some(own);
    }
    let mut layers = pad.layers.iter().flatten();
    let first = pad.layers.iter().flatten().find(|l| !l.mute).or_else(|| layers.next())?;
    Some(layer_color(first))
}

#[cfg(test)]
mod tests {
    use super::*;
    use drum_synth::Sound;

    #[test]
    fn every_model_and_samples_have_a_colour_of_their_own() {
        let mut seen: Vec<Color> = Model::ALL.iter().map(|m| model_color(*m)).collect();
        seen.push(SAMPLE);
        for (n, a) in seen.iter().enumerate() {
            assert!(!seen[n + 1..].contains(a), "{a:?} twice");
        }
        assert_eq!(palette(0), None);
        assert_eq!(palette(1), Some(Color::hex(0xff5468)));
        assert_eq!(palette(16), Some(Color::hex(0x9aa3b5)));
        assert_eq!(palette(17), None);
    }

    #[test]
    fn text_turns_dark_only_on_bright_colours() {
        assert!(wants_ink(Color::hex(0xffffff)));
        assert!(wants_ink(model_color(Model::Snare)));
        assert!(wants_ink(model_color(Model::Hat)));
        assert!(!wants_ink(Color::hex(0x1c1f26)));
        assert!(!wants_ink(Color::hex(0x1c1f26).mix(model_color(Model::Tom), 0.3)), "a pad just starting to light");
        assert!(!wants_ink(Color::hex(0x000000)));
    }

    #[test]
    fn a_pad_takes_its_own_colour_or_that_of_its_first_sounding_layer() {
        let mut pad = PadDoc::new();
        assert_eq!(pad_color(&pad), None, "empty and automatic");
        pad.layers[2] = Some(LayerDoc::file("/a/break.wav"));
        assert_eq!(pad_color(&pad), Some(SAMPLE));
        pad.layers[1] = Some(LayerDoc::synth(Sound::new(Model::Snare)));
        assert_eq!(pad_color(&pad), Some(model_color(Model::Snare)), "the first slot that plays");
        pad.layers[1].as_mut().unwrap().mute = true;
        assert_eq!(pad_color(&pad), Some(SAMPLE), "muted layers give way");
        pad.layers[2].as_mut().unwrap().mute = true;
        assert_eq!(pad_color(&pad), Some(model_color(Model::Snare)), "all muted: the first");
        pad.color = 7;
        assert_eq!(pad_color(&pad), Some(Color::hex(0x35d6c2)), "its own colour wins");
        pad.layers = [const { None }; pads_engine::LAYERS];
        assert_eq!(pad_color(&pad), Some(Color::hex(0x35d6c2)), "even when empty");
    }
}
