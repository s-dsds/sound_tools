//! 74 bpm, A minor: here the bass is the tune. First it is alone with it, then a drummer comes in who keeps
//! off its toes, then a guitar that is mostly echo; in the middle they all leave it alone again.

use super::{Shared, Track};
use crate::band::Part;
use crate::desk::Effect;
use crate::drums::{Drummer, Feel, Time, CLOSED, CRASH, FLOOR, HIGH, KICK, OPEN, SNARE_2, STICK};
use string_engine::Kind;

const BPM: f64 = 74.0;

fn bar(n: usize) -> f64 {
    4.0 * n as f64
}

/// Around one stroke on that beat of a bar, counted from 1.
fn one(n: usize, beat: f64) -> (f64, f64) {
    (bar(n) + beat - 1.06, bar(n) + beat - 0.83)
}

pub fn track() -> Track {
    // One hand holds the chords; all the lines are the preset's own.
    let bass = Part::new("roots: Thumb and Tape", Kind::Roots, "Thumb and Tape", BPM).take("round")
        .mix(-15.5, 0.0)
        .pattern(0.0, "Answers itself")
        .pattern(bar(6), "Hole on the one")
        .pattern(bar(8), "Long way down")
        .pattern(bar(12), "Nearly nothing")
        .pattern(bar(14), "Turn and come home")
        .pattern(bar(16), "Answers itself")
        .holds(0.0, "A1:24 D2:4 A1:12 D2:4 A1:28")
        .pattern(bar(18) - 0.05, "")
        .plays(bar(18), "thumb:A1*92=14");

    let skank = Part::new("offbeat: Chk-a Rockers", Kind::Offbeat, "Chk-a Rockers", BPM).take("bright")
        .mix(-22.0, -0.25)
        .pattern(0.0, "Rockers")
        .pattern(bar(10), "Two and four")
        .pattern(bar(11), "Rockers")
        .holds(bar(8), "A3:8 D4:4 A3:4 A3:1.9")
        .pattern(bar(14), "Rolling")
        .holds(bar(14), "A3:15.9")
        .pattern(bar(18) - 0.05, "")
        .plays(bar(18), "strum:A3*84=1.5")
        .through(
            Effect::new("Dub Station", BPM)
                .throw(&[one(9, 4.5), one(12, 1.5), one(15, 4.5), one(18, 1.0)])
                // One chord into the hole, and it goes round until the drum is back.
                .drop(&[(bar(12) + 0.7, bar(14) - 0.1)])
                .turn("echo_feedback", &[(bar(12), 0.62), (bar(12) + 0.4, 0.82), (bar(13) + 3.0, 0.82), (bar(14), 0.5), (bar(17), 0.6)])
                .kick(&[bar(13) + 3.0]),
        );

    let t = Time { steps: 4, swing: 0.1, accents: &[0.7, 0.2, 0.46, 0.26] };
    let kit = Drummer::new("One Drop", Feel::LAID_BACK, -16.5)
        .on(KICK, &[t.bars(4, 12, "---- X--- ---- X---"), t.bars(14, 18, "---- X--- ---- X---")])
        .hits(KICK, &[(bar(4), 0.8), (bar(12), 0.95), (bar(18), 0.95)])
        .on(
            STICK,
            &[
                t.bars(4, 7, "---- X--- ---- X--- | ---- X--- --.- X---"),
                t.bars(7, 8, "---- X--- ---- ----"),
                t.bars(8, 11, "---- X--- ---- X--. | ---- X--. ---- X---"),
                t.bars(11, 12, "---- X--- --.- ----"),
                t.bars(14, 17, "---- X--- ---- X--. | ---- X--- --.- X---"),
                t.bars(17, 18, "---- X--. ---- ----"),
            ],
        )
        .hits(STICK, &[(bar(12), 0.95)])
        .on(
            SNARE_2,
            &[
                t.bars(3, 4, "---- ---- ---- x-ox"),
                t.bars(7, 8, "---- ---- ---- F-xx"),
                t.bars(11, 12, "---- ---- ---- xox-"),
                t.bars(13, 14, "---- ---- ---x -xx-"),
                t.bars(17, 18, "---- ---- ---- x-xx"),
            ],
        )
        .on(HIGH, &[t.bars(13, 14, "---- ---- ---- ---x")])
        .on(FLOOR, &[t.bars(11, 12, "---- ---- ---- ---x"), t.bars(17, 18, "---- ---- ---- -x--")])
        .fills(&[
            (bar(4) - 1.0, bar(4)), (bar(8) - 1.0, bar(8)), (bar(12) - 1.0, bar(12)), (bar(14) - 1.3, bar(14)), (bar(18) - 1.0, bar(18)),
        ])
        .on(
            CLOSED,
            &[t.bars(4, 12, "h-h- h-hh h-h- h-h- | h-h- h-hh h-h- h---"), t.bars(14, 18, "h-h- h-h- h-h- h-hh | h-h- h-hh h-h- h---")],
        )
        .on(OPEN, &[t.bars(4, 12, "---- ---- ---- ---- | ---- ---- ---- --x-"), t.bars(14, 18, "---- ---- ---- ---- | ---- ---- ---- --x-")])
        .hits(CRASH, &[(bar(4), 0.55), (bar(8), 0.5), (bar(14), 0.65), (bar(18), 0.75)])
        .through(
            Effect::new("Version Side", BPM)
                .throw(&[one(7, 2.0), one(9, 4.0), one(12, 1.0), one(15, 2.0), (bar(18) - 0.3, bar(18) - 0.03)])
                .turn("echo_feedback", &[(bar(4), 0.55), (bar(12), 0.72), (bar(13) + 2.0, 0.72), (bar(14), 0.5)]),
        );

    Track {
        name: "roots-version",
        about: "the bass is the tune: alone, then with a one drop, then with a skank that is mostly tape and springs; two bars where \
                only echoes are left with it",
        bpm: BPM,
        loud: -15.0,
        from: 0.0,
        to: bar(18),
        tail: 6.0,
        sections: vec![
            (0.0, "bass alone"), (bar(4), "drums"), (bar(8), "skank"), (bar(12), "echoes"), (bar(14), "all"), (bar(18), "end"),
        ],
        chords: vec![(0.0, "Am"), (bar(6), "Dm"), (bar(7), "Am"), (bar(10), "Dm"), (bar(11), "Am")],
        kit,
        parts: vec![bass, skank],
        // The desk and the machine it was all printed on: they round what the kick has on top of the bass.
        shared: Shared::Mix(Effect::new("Print to Tape", BPM).set("desk_input", -6.0)),
    }
}
