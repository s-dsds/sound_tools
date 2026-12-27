//! What the mock shows. Nothing of it is played.

/// A track: name, then what is in its pattern as "row note instrument volume effect".
pub const TRACKS: [(&str, &[&str]); 6] = [
    ("Kick", &[
        "00 C-4 01 7F ---", "03 C-4 01 50 ---", "0A C-4 01 7F E02", "0D C-4 01 38 ---", "10 C-4 01 7F ---", "16 C-4 01 70 ---",
        "1A C-4 01 7F ---", "20 C-4 01 7F ---", "23 C-4 01 50 ---", "2A C-4 01 7F ---",
    ]),
    ("Break", &[
        "00 C-4 03 60 900", "02 D-4 03 60 ---", "04 E-4 03 7F ---", "06 F-4 03 40 ---", "07 F-4 03 58 R03", "09 E-4 03 48 ---",
        "0A C-4 03 60 ---", "0C E-4 03 7F ---", "0E A-4 03 54 ---", "0F A-4 03 40 B01", "10 C-4 03 60 900", "12 D-4 03 60 ---",
        "14 E-4 03 7F ---", "15 G#4 03 70 R06", "18 G-4 03 5C ---", "1A E-4 03 60 ---", "1C E-4 03 7F ---", "1E OFF -- -- ---",
        "20 C-4 03 60 900", "22 D-4 03 60 ---", "24 E-4 03 7F ---", "26 F-4 03 40 ---", "29 E-4 03 48 ---",
    ]),
    ("Growl", &[
        "00 F-1 0A 70 M20", "04 --- -- -- M48", "06 F-1 0A 50 ---", "08 G#1 0A 70 M7F", "0C --- -- -- M30", "0E OFF -- -- ---",
        "10 D#1 0A 70 G08", "14 --- -- -- M60", "18 F-1 0A 70 ---", "1C F-2 0A 60 G20", "20 F-1 0A 70 M20", "24 --- -- -- M48",
        "28 G#1 0A 70 M7F",
    ]),
    ("Pad", &["00 F-3 0C 40 ---", "0C G#3 0C 38 ---", "18 D#3 0C 40 V08", "20 C-3 0C 40 ---"]),
    ("Stab", &["02 C-5 0D 50 S20", "0B D#5 0D 48 S20", "12 C-5 0D 50 S20", "1B A#4 0D 60 S40", "22 C-5 0D 50 S20"]),
    ("Control", &[
        "00 --- -- -- X10", "04 --- -- -- X28", "08 --- -- -- X40", "0C --- -- -- X60", "10 --- -- -- X7F", "18 --- -- -- X30",
    ]),
];

pub const ORDER: [(u8, &str); 14] = [
    (0x00, "Intro"), (0x00, "Intro"), (0x01, "Pads"), (0x01, "Pads"), (0x0A, "Break chop"), (0x0A, "Break chop"), (0x0B, "Break fill"),
    (0x0C, "Drop"), (0x0C, "Drop"), (0x0D, "Drop B"), (0x0C, "Drop"), (0x0E, "Fill"), (0x02, "Break"), (0x0F, "Outro"),
];

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    Audio,
    Notes,
    Control,
}

/// A machine: name, what it is, and the middle of its box in steps of the grid it stands on.
pub const MACHINES: [(&str, &str, i32, i32); 11] = [
    ("Keys", "MIDI in", 1, 0), ("Pattern", "tracks 1-6", 3, 0), ("LFO", "0.25 Hz", 5, 0), ("Kick", "Drum synth", 0, 2),
    ("Break", "Sampler", 2, 2), ("Growl", "Wavetable", 4, 2), ("Pad", "Strings", 6, 2), ("Crusher", "12 bit", 2, 4),
    ("Dub echo", "Tape", 6, 4), ("Glue", "Compressor", 2, 6), ("Master", "-1.2 dB", 4, 6),
];

/// From one machine to another, and how loud it is there, from 0 to 1.
pub const CABLES: [(usize, usize, Kind, f32); 13] = [
    (0, 1, Kind::Notes, 0.3), (1, 3, Kind::Notes, 0.7), (1, 4, Kind::Notes, 0.9), (1, 5, Kind::Notes, 0.5), (1, 6, Kind::Notes, 0.2),
    (2, 6, Kind::Control, 0.6), (3, 9, Kind::Audio, 0.8), (4, 7, Kind::Audio, 0.7), (7, 9, Kind::Audio, 0.65), (5, 10, Kind::Audio, 0.55),
    (6, 8, Kind::Audio, 0.35), (8, 10, Kind::Audio, 0.3), (9, 10, Kind::Audio, 0.75),
];

/// Where the slices of the sample begin, from 0 to 1.
pub const SLICES: [f64; 11] = [0.0, 0.082, 0.166, 0.249, 0.334, 0.374, 0.459, 0.584, 0.667, 0.75, 0.875];

/// The sample from 0 to 1: the highest value near a place. A hit at every slice, with noise.
pub fn wave(at: f64) -> (f64, f64) {
    let hit = SLICES.iter().rposition(|start| *start <= at).unwrap_or(0);
    let loud = [0.95, 0.5, 0.88, 0.42, 0.46, 0.8, 0.6, 0.92, 0.38, 0.9, 0.55][hit];
    let since = at - SLICES[hit];
    let shape = loud * (-since * 24.0).exp() + 0.06;
    let noise = |seed: f64| ((at * 15731.0 + seed).sin() * 43758.5453).fract().abs();
    (shape * (0.55 + 0.45 * noise(1.0)), -shape * (0.5 + 0.5 * noise(7.0)))
}

/// The points of the envelope: time and value from 0 to 1.
pub const ENVELOPE: [(f64, f64); 6] = [(0.0, 0.0), (0.06, 1.0), (0.22, 0.58), (0.52, 0.66), (0.74, 0.28), (1.0, 0.0)];
