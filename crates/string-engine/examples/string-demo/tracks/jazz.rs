//! 140 bpm, swing, F major: ii V I VI. The bass walks by itself; whoever plays it only holds the
//! chords, each a beat early: the fourth beat then already leads into the next root, which is how
//! walking lines work. Then it takes a chorus by hand, and ends with the bow.

use super::{Shared, Track};
use crate::band::Part;
use crate::desk::Effect;
use crate::drums::{Drummer, Feel, Time, CRASH, KICK, LOW, PEDAL, RIDE, SNARE, SNARE_2};
use string_engine::Kind;

const BPM: f64 = 140.0;
/// Of the bass preset; the ride agrees with it.
const SWING: f64 = 0.62;

fn bar(n: usize) -> f64 {
    4.0 * n as f64
}

/// Chords of the guitar, two bars at a time in swung eighths: X long, x short.
fn comp(part: Part, first: usize, chords: [&str; 2], rhythm: &str) -> Part {
    let words: Vec<String> = rhythm
        .split_whitespace()
        .filter(|w| *w != "|")
        .enumerate()
        .map(|(i, w)| match w {
            "X" => format!("strum:{}*72=1.7", chords[i / 8]),
            "x" => format!("strum:{}*62=0.6", chords[i / 8]),
            _ => ".".into(),
        })
        .collect();
    part.plays_in(bar(first), 0.5, SWING, &words.join(" "))
}

pub fn track() -> Track {
    const GM7: &str = "F3+Bb3+D4";
    const C9: &str = "E3+Bb3+D4";
    const FMAJ7: &str = "E3+A3+C4";
    const D7: &str = "F#3+C4+Eb4";

    let changes = "C2+E2+G2+Bb2:4 F1+A1+C2+E2:4 D2+F#2+A2+C3:4 G1+Bb1+D2+F2:4";
    let bass = Part::new("upright: Walking Home", Kind::Upright, "Walking Home", BPM).take("deep")
        .mix(-17.0, 0.0)
        .pattern(0.0, "In two")
        .pattern(bar(4), "Four on the floor")
        .pattern(bar(8), "Skips")
        .pattern(bar(14), "Four on the floor")
        // The first chord is three beats long, so all others come a beat early.
        .holds(0.0, &format!("G1+Bb1+D2+F2:3 {changes} {changes} {changes} C2+E2+G2+Bb2:4 F1+A1+C2+E2:4 D2+F#2+A2+C3:4.8"))
        .pattern(bar(16), "")
        .plays_in(
            bar(16),
            0.5,
            SWING,
            ". D3*74~ F3*78~ G3*82=1.6 . Bb3*84 . G3*72 | A3*84=2.6 . . G3*74 E3*78 . C3*74 D3*70 |
             E3*76~ F3*82=1.6 . A3*78 . slide:C4*84=1.8 . A3*74 | F#3*80=1.7 . A3*74 . C4*80 A3*70 F#3*74 Eb3*76 |
             D3*82=1.8 . ghost:D3*55 G2*76 Bb2*74~ C3*70~ D3*80=1.6 . | . E3*80 . C3*74 Bb2*78=1.6 . G2*74 E2*72",
        )
        // Bells: open strings and what is over them, touched in the middle.
        .plays_in(
            bar(22),
            0.5,
            SWING,
            "harmonic:A2*82=1.9 . harmonic:C3*76=1.9 . harmonic:E3*82=3.8 . . . |
             harmonic:F#2*80=1.9 . harmonic:A2*76=1.9 . harmonic:D3*82=3.8 . . .",
        )
        .plays_in(bar(24), 0.5, SWING, "rake:G2*84=1.8 . F2*76=1.8 . D2*78=1.8 . Bb1*76 G1*72")
        .plays_in(bar(25), 0.5, 0.0, "bow:C2*70=3.9 . . . bow:E2*72=3.9 . . .")
        .plays_in(bar(26), 0.5, 0.0, "bow:F1*76=19")
        // Up here a bass is not as loud, and now it is what is listened to.
        .fade(&[
            (bar(16) - 0.5, 0.0), (bar(16), 2.5), (bar(21) + 3.5, 2.5), (bar(22), 3.0), (bar(23) + 3.5, 3.0), (bar(24), 0.0),
            (bar(25) - 0.2, 0.0), (bar(25), -2.0), (bar(27), -2.0), (bar(28) + 1.0, -14.0),
        ])
        .turn("wheel", &[(bar(26) + 1.0, 0.0), (bar(27), 0.35), (bar(28), 0.45), (bar(28) + 1.5, 0.2)])
        .sends(-4.0);

    let mut guitar = Part::new("offbeat: Sixty-Four", Kind::Offbeat, "Sixty-Four", BPM).take("bright")
        .mix(-24.5, -0.3)
        // It steps back when the bass has something to say.
        .fade(&[(bar(15), 0.0), (bar(16), -2.0), (bar(24), -2.0), (bar(25), 0.0)]);
    for first in [0, 4] {
        guitar = comp(guitar, first, [GM7, C9], "X . . x . . . . | . . . . . . . x");
        guitar = comp(guitar, first + 2, [FMAJ7, D7], ". . . X . . . . | X . . x . . x .");
    }
    guitar = comp(guitar, 8, [GM7, C9], ". . . x . . X . | . . . x . . . .");
    guitar = comp(guitar, 10, [FMAJ7, D7], "X . . x . . . . | . . x . . X . .");
    guitar = comp(guitar, 12, [GM7, C9], ". . . X . . . . | . x . . . . X .");
    guitar = comp(guitar, 14, [FMAJ7, D7], "X . . x . . . x | . . . x . . X .");
    // Under the solo once a bar at most.
    guitar = comp(guitar, 16, [GM7, C9], "X . . . . . . . | . . . . . . x .");
    guitar = comp(guitar, 18, [FMAJ7, D7], ". . . . . . . . | X . . . . . . .");
    guitar = comp(guitar, 20, [GM7, C9], ". . . . . . . x | . . x . . . . .");
    let guitar = guitar
        .plays_in(bar(25), 0.5, 0.0, &format!("rake:{C9}*66=3.8 . . . . . . ."))
        .plays_in(bar(26), 0.5, 0.0, "rake:E3+A3+C4+G4*70=17")
        .sends(5.0);

    // Two and four are where the ride leans, and where the foot closes the hat.
    let t = Time { steps: 2, swing: SWING, accents: &[0.5, 0.25, 0.68, 0.36] };
    let kit = Drummer::new("Walking Brushes", Feel::SWINGING, -20.5)
        .on(RIDE, &[
            t.bars(4, 8, "h- hh h- hh"),
            t.bars(8, 14, "h- hh h- hh | h- hh h- h- | hh h- h- hh"),
            t.bars(14, 15, "h- hh h- hh"),
            t.bars(24, 25, "h- hh h- --"),
        ])
        .on(PEDAL, &[t.bars(0, 25, "-- x- -- x-")])
        // One hand draws circles on the snare all the way; the other taps when it is not at the ride.
        .on(SNARE_2, &[
            t.bars(0, 4, "x- x- x- x-"),
            t.bars(4, 14, "o- x- o- x-"),
            t.bars(14, 15, "o- x- o- --"),
            t.bars(16, 22, "x- x- x- x-"),
            t.bars(22, 25, "o- o- o- o-"),
        ])
        .on(SNARE, &[
            t.bars(0, 4, ".- o. .- o. | .- o. .o o."),
            t.bars(4, 8, "-- -- -- -o | -- -- -. --"),
            t.bars(8, 14, "-- -. -- -- | -o -- -- -. | -- -- -o --"),
            t.bars(15, 16, "x- -o xo xx"),
            t.bars(16, 22, ".- o. .- o. | .- oo .- o."),
            t.bars(24, 25, "-- -- -- xx"),
        ])
        .on(LOW, &[t.bars(15, 16, "-- x- -- --")])
        .fills(&[(bar(15), bar(16))])
        // Felt more than heard, but for a word now and then.
        .on(KICK, &[t.bars(0, 4, ".- -- .- --"), t.bars(4, 15, ".- .- .- .- | .- .- .- .o"), t.bars(16, 22, ".- -- .- --")])
        .hits(KICK, &[(bar(26), 0.4)])
        .hits(CRASH, &[(bar(8), 0.35), (bar(26), 0.35)])
        .sends(0.0);

    let mut names = Vec::new();
    for chorus in 0..6 {
        for (i, name) in ["Gm7", "C7", "Fmaj7", "D7"].into_iter().enumerate() {
            names.push((bar(4 * chorus + i), name));
        }
    }
    names.extend([(bar(24), "Gm7"), (bar(25), "C7"), (bar(26), "Fmaj9")]);
    Track {
        name: "jazz-walk",
        about: "one hand holds chords and the bass walks: in two, in four, with skips; then a chorus by hand (hammers, a slide, \
                bells) and the bow at the end",
        bpm: BPM,
        loud: -16.0,
        from: 0.0,
        to: bar(28) + 1.5,
        tail: 1.6,
        sections: vec![
            (0.0, "in two"), (bar(4), "in four"), (bar(8), "skips"), (bar(16), "solo"), (bar(22), "bells"),
            (bar(24), "bow"),
        ],
        chords: names,
        kit,
        parts: vec![bass, guitar],
        // Three people in one small room.
        shared: Shared::Send(Effect::new("Small Room", BPM)),
    }
}
