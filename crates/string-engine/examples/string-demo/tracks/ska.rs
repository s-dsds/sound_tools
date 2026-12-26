//! 153 bpm, Bb: one finger skanks, one hand holds roots and the double bass walks. The second time
//! round a guitar takes the tune where the horns would be.

use super::{Shared, Track};
use crate::band::Part;
use crate::desk::Effect;
use crate::drums::{Drummer, Feel, Time, CLOSED, CRASH, FLOOR, HIGH, KICK, MID, OPEN, RIDE, SNARE, STICK};
use string_engine::Kind;

const BPM: f64 = 153.0;

fn bar(n: usize) -> f64 {
    4.0 * n as f64
}

pub fn track() -> Track {
    let bass = Part::new("upright: Walking Home", Kind::Upright, "Walking Home", BPM).take("deep")
        .mix(-17.5, 0.0)
        // All chords of the song are major ones with a seventh.
        .set("bass_chord", 2.0)
        .pattern(0.0, "Four on the floor")
        // A beat early, so that the fourth beat leads into the next root.
        .holds(bar(2), "Bb1:3 G1:4 C2:4 F1:4 Bb1:4 G1:4 C2:4 F1:4 Bb1:4 G1:4 C2:4 F1:4 Bb1:4 G1:4 C2:4 F1:4.8")
        .pattern(bar(18), "")
        .plays_in(bar(18), 0.5, 0.0, "dig:Bb1*90=2");

    let skank = Part::new("offbeat: Two-Tone Runner", Kind::Offbeat, "Two-Tone Runner", BPM).take("bright")
        .mix(-19.5, -0.25)
        .pattern(0.0, "Runner")
        .pattern(bar(8), "Up the stairs")
        .pattern(bar(10), "Muted downs")
        .pattern(bar(14), "Stop time")
        .pattern(bar(16), "Muted downs")
        // The stairs climb to the chord that is held, so the next one is held from their foot on.
        .holds(bar(2), "Bb3:4 G3:4 C4:4 F3:4 Bb3:4 G3:4 C4:2 F3:4 Bb3:6 G3:4 C4:4 F3:4 Bb3:4 G3:4 C4:4 F3:4")
        .pattern(bar(18), "")
        .plays_in(bar(18), 0.5, 0.0, "Bb3*90=0.8")
        .sends(-2.0);

    let tune = Part::new("offbeat: Treasure Picker", Kind::Offbeat, "Treasure Picker", BPM).take("bright")
        .mix(-19.0, 0.25)
        .plays_in(
            bar(9),
            0.5,
            0.1,
            ". . . . . . F4*76 A4*78 |
             Bb4*82~ C5*74~ D5*84=1.8 . Bb4*76 . F5*86=1.7 . | F5*78 . D5*80 B4*84=1.8 . G4*74 B4*76 D5*78 |
             E5*84=1.8 . C5*76~ D5*74 Bb4*82=1.8 . G4*76 . | A4*78 C5*76~ Eb5*84 . D5*78 C5*76 A4*78 F4*74 |
             slide:D5*86=1.8 . Bb4*78 . D5*82 Bb4*74 F4*76 . | G4*76 B4*76~ D5*80 F5*86=1.8 . D5*76 B4*78 . |
             E5*84 . Eb5*80~ D5*74 C5*82 . Bb4*76 G4*74 | A4*80 Bb4*74 B4*76 C5*82 Eb5*84 . F5*88=1.7 .",
        )
        .plays_in(bar(18), 0.5, 0.0, "Bb4*88=1")
        .sends(-2.0);

    // The hat and later the ride are loud where the skank is.
    let t = Time { steps: 4, swing: 0.0, accents: &[0.42, 0.15, 0.78, 0.18] };
    let kit = Drummer::new("Two-Tone", Feel::DRIVING, -16.3)
        .on(
            KICK,
            &[
                t.bars(2, 14, "---- X--- ---- X--- | ---- X--- ---- X-x-"),
                t.bars(14, 16, "X--- ---- ---- --X- | X--- ---- --X- --X-"),
                t.bars(16, 18, "X--- X--- X--- X---"),
            ],
        )
        .hits(KICK, &[(bar(2), 0.9), (bar(10), 0.9), (bar(18), 1.0)])
        .on(STICK, &[t.bars(2, 4, "---- X--- ---- X--- | ---- X--- ---- X--.")])
        .on(
            SNARE,
            &[
                // A press roll, and off.
                t.bars(1, 2, "---- ---- BBBB X-X-"),
                t.bars(4, 5, "---- X--- ---- X--."),
                t.bars(5, 6, "---- X--- ---- X-xX"),
                t.bars(6, 9, "---- X--- ---- X--- | ---- X--- ---. X-.."),
                t.bars(9, 10, "---- X--- X-x- ----"),
                t.bars(10, 14, "---- X--- ---- X--- | ---- X-.- --.- X-.o"),
                t.bars(14, 16, "X--- ---- ---- --X- | X--- ---- --X- --X-"),
                t.bars(16, 17, "---- X--- --.- X--."),
                t.bars(17, 18, "---- X--- BBBB X-X-"),
            ],
        )
        .hits(SNARE, &[(bar(18), 1.0)])
        .on(HIGH, &[t.bars(9, 10, "---- ---- -x-x ----")])
        .on(MID, &[t.bars(9, 10, "---- ---- ---- X-x-")])
        .on(FLOOR, &[t.bars(9, 10, "---- ---- ---- -x-X")])
        .fills(&[
            (bar(1) + 2.0, bar(2)),
            (bar(5) + 3.0, bar(6)),
            (bar(9) + 2.0, bar(10)),
            (bar(14), bar(16)),
            (bar(17) + 2.0, bar(18)),
        ])
        .on(
            CLOSED,
            &[t.bars(2, 4, "h-h- h-h- h-h- h-h-"), t.bars(4, 10, "h-h- h-h- h-h- h-h- | h-h- h-h- h-h- h---")],
        )
        .on(OPEN, &[t.bars(4, 10, "---- ---- ---- ---- | ---- ---- ---- --x-")])
        .on(RIDE, &[t.bars(10, 14, "h-h- h-h- h-h- h-h-"), t.bars(16, 18, "h-h- h-h- h-h- h-h-")])
        .hits(CRASH, &[(bar(2), 0.75), (bar(10), 0.8), (bar(16), 0.8), (bar(18), 0.9)])
        // The end of a roll drips into the springs.
        .throws(&[(bar(2) - 0.6, bar(2) - 0.05), (bar(9) + 2.9, bar(10) - 0.05), (bar(17) + 2.9, bar(18) - 0.05)], -4.0);

    let mut chords = vec![(0.0, "")];
    for chorus in 0..4 {
        for (i, name) in ["Bb7", "G7", "C7", "F7"].into_iter().enumerate() {
            chords.push((bar(2 + 4 * chorus + i), name));
        }
    }
    chords.push((bar(18), "Bb7"));
    Track {
        name: "ska",
        about: "up on every and: one finger skanks, the double bass walks, and a guitar takes the tune; two bars of stops",
        bpm: BPM,
        loud: -15.5,
        from: bar(1) + 2.0,
        to: bar(18),
        tail: 2.4,
        sections: vec![
            (bar(1) + 2.0, "roll"), (bar(2), "skank"), (bar(10), "tune"), (bar(14), "stops"), (bar(16), "out"),
            (bar(18), "end"),
        ],
        chords,
        kit,
        parts: vec![bass, skank, tune],
        // Springs, and hardly any echo: an amplifier of the time, for both guitars.
        shared: Shared::Send(Effect::new("Roots Skank", BPM)),
    }
}
