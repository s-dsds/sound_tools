//! 72 bpm, G minor: the song, and its version. The drum has nothing on the one: kick and stick drop
//! on the two and the four (count it at 144 and it is the three). In the version bass and drums are
//! alone, and the guitar is mostly what the tape and the springs made of it.

use super::Track;
use crate::band::Part;
use crate::drums::{Drummer, Feel, Time, CLOSED, CRASH, FLOOR, HIGH, KICK, LOW, OPEN, SNARE_2, STICK};
use string_engine::Kind;

const BPM: f64 = 72.0;

fn bar(n: usize) -> f64 {
    4.0 * n as f64
}

/// One finger plays the chords of G minor.
fn in_g_minor(part: Part) -> Part {
    part.set("chord_keys", 2.0).set("chord_key", 7.0).set("chord_scale", 1.0)
}

pub fn track() -> Track {
    // The song starts at bar 2; before that there are two beats of the drummer.
    let bass = Part::new("roots: Roots Rock", Kind::Roots, "Roots Rock", BPM)
        .mix(-16.5, 0.0)
        .pattern(0.0, "Roots rock")
        .pattern(bar(6), "Reasoning")
        .holds(bar(2), "G1:4 C2:4 G1:4 C2:4 Eb2+G2+Bb2+D3:4 F1+A1+C2+Eb2:3.9");
    let version = Part::new("roots: Version Side", Kind::Roots, "Version Side", BPM)
        .mix(-16.5, 0.0)
        .pattern(0.0, "Version")
        .pattern(bar(10), "Mute the drums")
        .holds(bar(8), "G1:15.9")
        // A little of everything on the tape, more of it where a line ends.
        .turn("wheel", &[(bar(8), 0.0), (bar(9) + 2.0, 0.0), (bar(9) + 3.0, 0.5), (bar(10), 0.0)]);
    // Four on the floor, and the bass with it.
    let march = Part::new("roots: Steppers March", Kind::Roots, "Steppers March", BPM)
        .mix(-16.5, 0.0)
        .pattern(0.0, "Trample")
        .holds(bar(12), "G1:7.9")
        .pattern(bar(14) - 0.05, "")
        .plays(bar(14), "drop:G1*88=10");

    let skank = in_g_minor(Part::new("offbeat: Roots Skank", Kind::Offbeat, "Roots Skank", BPM))
        .mix(-20.5, -0.3)
        .pattern(0.0, "Skank")
        .pattern(bar(4), "Restless hand")
        .pattern(bar(6), "Skank")
        .holds(bar(2), "G3:4 C4:4 G3:4 C4:4 Eb4:4 F3:4 G3:1.9")
        // The last chord of the song goes round and round into the version.
        .click("echo_throw", &[(bar(7) + 3.4, 1.0), (bar(8) + 1.0, 0.0)])
        .turn("echo_feedback", &[(bar(7) + 3.0, 0.35), (bar(7) + 3.4, 0.72), (bar(9), 0.72), (bar(9) + 2.0, 0.35)]);

    // The other guitar: the bass line an octave up, under the palm.
    let under = Part::new("offbeat: Under the Bass", Kind::Offbeat, "Under the Bass", BPM)
        .mix(-24.5, 0.35)
        .plays(
            bar(4),
            "G2*84=1.8 . . G2*66 Bb2*78=1.8 . D3*82=1.8 . . . . . F2*76=1.8 . G2*82=1.8 . |
             . . . . G3*78=1.8 . F3*76=1.8 . Eb3*80=1.8 . C3*84=2.6 . . . . . |
             . . Bb2*76=1.8 . D3*78=1.8 . Eb3*82=1.8 . Eb3*84=2.6 . . . . . . . |
             . . C3*78=1.8 . C3*76 Bb2*76 A2*80=1.8 . F2*84=2.6 . . . . . . .",
        );

    let station = in_g_minor(Part::new("offbeat: Dub Station", Kind::Offbeat, "Dub Station", BPM))
        .mix(-22.5, 0.2)
        .pattern(0.0, "Come and go")
        .pattern(bar(12), "Kick the tank")
        // The patterns come and go by themselves, and the tape fills what is between.
        .holds(bar(9), "G3:19.9")
        .pattern(bar(14) - 0.05, "")
        .plays(bar(14), ". . splash:G3*88=1")
        .click("echo_throw", &[(bar(14), 1.0), (bar(14) + 1.0, 0.0)]);

    let t = Time { steps: 4, swing: 0.1, accents: &[0.72, 0.2, 0.46, 0.26] };
    let drop = "---- X--- ---- X---";
    let kit = Drummer::new("One Drop", Feel::LAID_BACK, -16.0)
        .on(KICK, &[t.bars(2, 10, drop), t.bars(12, 14, "x--- x--- x--- x---")])
        .hits(KICK, &[(bar(2), 0.8), (bar(14), 1.0)])
        .on(
            STICK,
            &[
                t.bars(2, 5, "---- X--- ---- X--- | ---- X--- ---. X--."),
                t.bars(5, 6, "---- X--- ---- ----"),
                t.bars(6, 7, "---- X--- --.- X---"),
                t.bars(7, 8, "---- X--. ---- ----"),
                t.bars(8, 10, "---- X--- --.- X--- | ---- X--. ---- X-.x"),
                t.bars(10, 12, "---- X--- ---- ---- | ---- ---- ---- X---"),
                t.bars(12, 13, "---- X--- --.- X--."),
                t.bars(13, 14, "---- X--- ---- ----"),
            ],
        )
        .throw(STICK, &[(bar(8) + 2.0, bar(9)), (bar(10), bar(12)), (bar(13), bar(13) + 2.0)], 0.75, BPM)
        // High and tight, as the timbales of the time, and down the drums from there.
        .on(
            SNARE_2,
            &[
                t.bars(1, 2, "---- ---- x-ox x---"),
                t.bars(5, 6, "---- ---- ---- F-xx"),
                t.bars(7, 8, "---- ---- --xx x-o-"),
                t.bars(13, 14, "---- ---- x-ox --xx"),
            ],
        )
        .on(HIGH, &[t.bars(1, 2, "---- ---- ---- -x--"), t.bars(7, 8, "---- ---- ---- -x--"), t.bars(13, 14, "---- ---- ---- x---")])
        .on(LOW, &[t.bars(1, 2, "---- ---- ---- --x-")])
        .on(
            FLOOR,
            &[
                t.bars(1, 2, "---- ---- ---- ---x"),
                t.bars(7, 8, "---- ---- ---- ---X"),
                t.bars(11, 12, "---- ---- ---- --xX"),
                t.bars(13, 14, "---- ---- ---- ---X"),
            ],
        )
        .fills(&[
            (bar(1) + 2.0, bar(2)),
            (bar(5) + 3.0, bar(6)),
            (bar(7) + 2.5, bar(8)),
            (bar(11) + 3.4, bar(12)),
            (bar(13) + 2.0, bar(14)),
        ])
        // It opens before the one of every other bar, and the next stroke closes it.
        .on(
            CLOSED,
            &[
                t.bars(2, 8, "h-h- h-hh h-h- h-h- | h-h- h-hh h-h- h---"),
                t.bars(8, 10, "h-h. h-h- h-h. h-h- | h-h. h-h- h-h. h---"),
                t.bars(10, 14, "h-h. h-h- h-h. h-hh"),
            ],
        )
        .on(OPEN, &[t.bars(2, 10, "---- ---- ---- ---- | ---- ---- ---- --x-")])
        .hits(CRASH, &[(bar(2), 0.7), (bar(8), 0.55), (bar(12), 0.6), (bar(14), 0.85)]);

    Track {
        name: "roots-dub",
        about: "a song and its version: deep bass, skank with the chk-a, a muted guitar doubling the bass; then bass and drums \
                alone, with a guitar dropping in through tape and springs",
        bpm: BPM,
        loud: -15.0,
        from: bar(1) + 2.0,
        to: bar(14),
        tail: 5.0,
        sections: vec![
            (bar(1) + 2.0, "fill"), (bar(2), "song"), (bar(4), "two guitars"), (bar(8), "version"),
            (bar(10), "drums out"), (bar(12), "steppers"), (bar(14), "end"),
        ],
        chords: vec![
            (0.0, ""), (bar(2), "Gm"), (bar(3), "Cm"), (bar(4), "Gm"), (bar(5), "Cm"),
            (bar(6), "Eb"), (bar(7), "F"), (bar(8), "Gm"),
        ],
        kit,
        parts: vec![bass, version, march, skank, under, station],
    }
}
