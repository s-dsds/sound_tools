//! 104 bpm, E9: the wah comes first, alone, then a double bass made of ghosts, then a second guitar
//! that plays one note at a time through an envelope filter. A bridge on A9 with a clean third one.

use super::{Track, RIDE};
use crate::band::Part;
use crate::drums::{Kit, Time};
use string_engine::Kind;

const BPM: f64 = 104.0;

fn bar(n: usize) -> f64 {
    4.0 * n as f64
}

pub fn track() -> Track {
    let wah = Part::new("wacka: Wacka Chicka", Kind::Wacka, "Wacka Chicka", BPM)
        .mix(-19.5, -0.3)
        // Alone it may be nearer.
        .fade(&[(bar(2) - 0.2, 4.0), (bar(2), 0.0)])
        .pattern(0.0, "Just chicka")
        .pattern(bar(2), "Wacka chicka")
        .pattern(bar(8), "Talk to me")
        .pattern(bar(10), "Backbeat")
        .pattern(bar(13), "Slide into one")
        .pattern(bar(14), "Hold on")
        .pattern(bar(16), "Wacka chicka")
        .pattern(bar(18), "Talk to me")
        .pattern(bar(19), "Slide into one")
        // The slide goes up to the chord that is held: from its foot on that is the next one.
        .holds(0.0, "E3:40 A3:14 E3:26")
        .pattern(bar(20) - 0.05, "")
        .plays(bar(20), "E3*90=1");

    let bass = Part::new("upright: Dead Thumbs", Kind::Upright, "Dead Thumbs", BPM)
        .mix(-18.0, 0.0)
        .set("bass_chord", 2.0)
        // Two notes to say that it is there, and in.
        .pattern(0.0, "")
        .plays(bar(1), ". . . . . . . . . . . . D2*80 . D#2*84 ghost:E2*60")
        .pattern(bar(2), "Dead thumbs")
        .pattern(bar(10), "On the one")
        .pattern(bar(13), "Tumble")
        .pattern(bar(14), "Bones")
        .pattern(bar(16), "Dead thumbs")
        .pattern(bar(19), "Tumble")
        .holds(bar(2), "E1:32 A1:15 E1:24.9")
        .pattern(bar(20) - 0.05, "")
        .plays(bar(20), "dig:E1*92=4");

    let duck = Part::new("wacka: Duck Line", Kind::Wacka, "Duck Line", BPM)
        .mix(-20.0, 0.3)
        .pattern(0.0, "Pond")
        .pattern(bar(16), "Waddle")
        .holds(bar(6), "E2:16")
        .holds(bar(16), "E2:15.9");

    let clean = Part::new("wacka: Hit on One", Kind::Wacka, "Hit on One", BPM)
        .mix(-21.5, 0.35)
        .pattern(0.0, "The one")
        .holds(bar(10), "A3:11.9");

    let t = Time { steps: 4, swing: 0.2 };
    let kick = "X--x --x- -x-- ---- | X--- --x- -xx- ----";
    let snare = "---- X--. -.-- X--. | ---- X--. -.-. X-.-";
    let kit = Kit::new(-20.5)
        .room(0.15, 0.35, 0.14)
        .crunch(0.2)
        .pad(
            "Kick",
            0.8,
            0.0,
            &[("tune", 4.0), ("decay", 0.17), ("punch", 0.6)],
            &[
                t.bars(2, 13, kick),
                t.bars(13, 14, "X--- --x- x--- x---"),
                t.bars(14, 16, "X--- ---- -x-- ----"),
                t.bars(16, 20, kick),
                vec![(bar(20), 1.0)],
            ],
        )
        .pad(
            "Tight snare",
            0.6,
            0.03,
            &[],
            &[
                t.bars(1, 2, "---- ---- ---- .oxX"),
                t.bars(2, 9, snare),
                t.bars(9, 10, "---- X--. -.-- X.xx"),
                t.bars(10, 13, snare),
                t.bars(13, 14, "---- X--x --x- xxXX"),
                t.bars(14, 16, "---- X--- ---- X---"),
                t.bars(16, 19, snare),
                t.bars(19, 20, "---- X--. x-.x XxXX"),
                vec![(bar(20), 1.0)],
            ],
        )
        .pad("Closed hat", 0.24, -0.2, &[], &[t.bars(1, 10, "x.o. x.o. x.o. x.o."), t.bars(14, 20, "x.o. x.o. x.o. x.o.")])
        .pad("Ride", 0.22, 0.25, RIDE, &[t.bars(10, 14, "x-o- x-o- x-o- x-o-")])
        .choked(0.95)
        .pad(
            "Open hat",
            0.18,
            -0.2,
            &[("decay", 0.05)],
            &[t.bars(3, 10, "---- ---- ---- ---- | ---- ---- ---- --x-"), t.bars(16, 19, "---- ---- ---- --x-")],
        )
        .choked(0.45)
        .pad("Crash", 0.26, 0.15, &[], &[vec![(bar(2), 0.7), (bar(10), 0.7), (bar(16), 0.8), (bar(20), 0.9)]]);

    Track {
        name: "funk",
        about: "scratches and a wah on the foot, a double bass full of ghosts, a second guitar one note at a time; a bridge, a \
                breakdown with the pedal rocking slowly",
        bpm: BPM,
        loud: -16.0,
        from: 0.0,
        to: bar(20),
        tail: 2.0,
        sections: vec![
            (0.0, "wah alone"), (bar(2), "bass and drums"), (bar(6), "second guitar"), (bar(10), "bridge"),
            (bar(14), "breakdown"), (bar(16), "all"), (bar(20), "end"),
        ],
        chords: vec![(0.0, "E9"), (bar(10), "A9"), (bar(14), "E9")],
        kit,
        parts: vec![wah, bass, duck, clean],
    }
}
