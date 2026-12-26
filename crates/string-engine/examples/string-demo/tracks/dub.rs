//! 72 bpm, G minor: the song, and the other side of the record. The drum has nothing on the one: kick and
//! stick drop on the two and the four (count it at 144 and it is the three). In the version the band is taken
//! apart: the guitar goes and leaves its echoes, the bass goes and comes back, the drums are thrown at the
//! tape and gone for two bars, somebody kicks the springs, and then all of it marches home.

use super::{Shared, Track};
use crate::band::Part;
use crate::desk::Effect;
use crate::drums::{Drummer, Feel, Time, CLOSED, CRASH, FLOOR, HIGH, KICK, LOW, OPEN, SNARE, SNARE_2, STICK};
use string_engine::Kind;

const BPM: f64 = 72.0;

fn bar(n: usize) -> f64 {
    4.0 * n as f64
}

/// A beat of a bar, both from 1, as people count.
fn at(n: usize, beat: f64) -> f64 {
    bar(n) + beat - 1.0
}

/// Around one stroke on that beat, so that nothing else gets on the tape.
fn one(n: usize, beat: f64) -> (f64, f64) {
    (at(n, beat) - 0.06, at(n, beat) + 0.17)
}

/// One finger plays the chords of G minor.
fn in_g_minor(part: Part) -> Part {
    part.set("chord_keys", 2.0).set("chord_key", 7.0).set("chord_scale", 1.0)
}

/// Shuts a fader without a click and opens it again.
fn out(from: f64, to: f64) -> [(f64, f32); 4] {
    [(from - 0.02, 0.0), (from, -70.0), (to - 0.03, -70.0), (to - 0.01, 0.0)]
}

pub fn track() -> Track {
    // The song starts at bar 2; before that there are two beats of the drummer.
    let bass = Part::new("roots: Hold the One", Kind::Roots, "Hold the One", BPM).take("round")
        .mix(-16.0, 0.0)
        .pattern(0.0, "On the three")
        .pattern(bar(6), "Up the hill and wait")
        .pattern(bar(8), "On the three")
        .holds(bar(2), "G1:4 C2:4 G1:4 C2:4 Eb2+G2+Bb2+D3:4 F1+A1+C2+Eb2:4 G1:4 C2:4")
        .pattern(bar(10), "Ask twice")
        .pattern(bar(14), "On the three")
        .holds(bar(10), "G1:24")
        // Home on every beat with the drum.
        .pattern(bar(16) - 0.05, "")
        .plays(
            bar(16),
            "G1*92=3.4 . . . G1*84=3.4 . . . Bb1*90=3.4 . . . C2*84=1.7 . Bb1*82=1.7 . |
             G1*92=3.4 . . . G1*84=3.4 . . . F1*90=3.4 . . . D1*84=1.7 . F1*84=1.7 . |
             G1*92=3.4 . . . G1*84=3.4 . . . Bb1*90=3.4 . . . C2*84=1.7 . Bb1*82=1.7 . |
             C2*92=3.4 . . . Bb1*84=3.4 . . . G1*90=1.7 . F1*84=1.7 . D1*86=1.7 . F1*84=1.7 .",
        )
        .plays(bar(20), "drop:G1*88=12")
        // A bar without it, and one is glad when it is there again.
        .fade(&out(at(13, 1.0), at(14, 1.0)));

    // The dry instrument, and behind it the springs and the breath of echo it once had inside.
    let desk = Effect::new("Roots Skank", BPM)
        // The last chord of a line goes on the tape, the last of the song goes round into the version.
        .throw(&[one(5, 4.5), (at(9, 4.44), at(9, 4.8))])
        .turn("echo_feedback", &[(bar(5), 0.35), (at(5, 4.5), 0.55), (at(7, 1.0), 0.35), (at(9, 4.4), 0.72), (at(11, 1.0), 0.72), (at(12, 1.0), 0.35)])
        // From there on there is only what the springs and the tape make of it, and both hands pull that up.
        .drop(&[(at(10, 1.0) - 0.1, bar(12)), (at(18, 1.0) - 0.1, bar(19) - 0.1)])
        .hand(1, &[(at(9, 4.8), 0.0), (at(10, 2.0), 0.9), (at(11, 4.0), 0.9), (at(12, 4.0), 0.0), (at(17, 4.8), 0.0), (at(18, 1.0), 0.9), (bar(19), 0.0)])
        .hand(2, &[(at(9, 4.8), 0.0), (at(10, 2.0), 0.55), (at(11, 4.0), 0.55), (at(12, 2.0), 0.0), (at(17, 4.8), 0.0), (at(18, 1.0), 0.5), (bar(19), 0.0)]);
    let skank = in_g_minor(Part::new("offbeat: Roots Skank", Kind::Offbeat, "Roots Skank", BPM).take("bright"))
        .mix(-21.0, -0.3)
        .pattern(0.0, "Skank")
        .pattern(bar(4), "Restless hand")
        .pattern(bar(6), "Skank")
        .holds(bar(2), "G3:4 C4:4 G3:4 C4:4 Eb4:4 F3:4 G3:4 C4:4 G3:7.9")
        .pattern(bar(16), "Skank")
        .holds(bar(16), "G3:15.9")
        .through(desk);

    // The other guitar: the bass line an octave up, under the palm.
    let under = Part::new("offbeat: Under the Bass", Kind::Offbeat, "Under the Bass", BPM).take("worn")
        .mix(-25.0, 0.35)
        .plays(
            bar(4),
            ". . . . . . F2*78=1.8 . G2*84=2.6 . . . . . . . |
             . . . . Eb3*80=1.8 . F3*78=1.8 . C3*84=2.6 . . . G2*76=1.8 . Bb2*78=1.8 . |
             . . G2*78=1.8 . . . Bb2*82=1.8 . . . . . G2*78=1.8 . Eb2*82=1.8 . |
             . . . . . . C3*78=1.8 . F2*84=2.6 . . . . . . . |
             . . . . . . F2*78=1.8 . G2*84=2.6 . . . . . . . |
             . . . . Eb3*80=1.8 . F3*78=1.8 . C3*84=2.6 . . . . . . .",
        );

    // The version has a guitar of its own: a chord now and then, and what the desk does with it.
    let station = in_g_minor(Part::new("offbeat: Dub Station", Kind::Offbeat, "Dub Station", BPM).take("bright"))
        .mix(-21.5, 0.2)
        .pattern(0.0, "")
        .plays(at(12, 1.0), ". . . . . . chop:G3*86=0.9 . . . . . . . . .")
        .plays(at(13, 1.0), ". . chop:G3*88=0.9 . . . chop:G3*82=0.9 . . . . . . . . .")
        .plays(at(15, 1.0), ". . . . . . . . . . . . . . chop:C4*86=0.9 .")
        .plays(at(18, 1.0), ". . . . . . . . . . . . . . chop:G3*84=0.9 .")
        .plays(at(20, 1.0), "splash:G3*90=1.5")
        .through(
            Effect::new("Dub Station", BPM)
                .throw(&[one(13, 2.5), one(15, 4.5), one(20, 1.0)])
                // What is on the tape stays there until the bass is back, and is wiped by the next chord.
                .hold(&[(at(13, 3.4), at(14, 1.0))])
                .kick(&[at(13, 3.0), at(20, 3.0)]),
        );

    let t = Time { steps: 4, swing: 0.1, accents: &[0.72, 0.2, 0.46, 0.26] };
    let drop = "---- X--- ---- X---";
    let kit = Drummer::new("One Drop", Feel::LAID_BACK, -15.8)
        .on(KICK, &[t.bars(2, 14, drop), t.bars(16, 20, "x--- x--- x--- x---")])
        .hits(KICK, &[(bar(2), 0.8), (bar(14), 0.95), (bar(20), 1.0)])
        // One crack, and then two bars of nothing but what the tape kept of it.
        .hits(SNARE, &[(bar(14), 0.95), (bar(20), 0.9)])
        .fade(&[(bar(2) - 0.1, -2.5), (bar(2) - 0.05, 0.0)])
        .on(
            STICK,
            &[
                t.bars(2, 5, "---- X--- ---- X--- | ---- X--- ---. X--."),
                t.bars(5, 6, "---- X--- ---- ----"),
                t.bars(6, 9, "---- X--- --.- X--- | ---- X--. ---- X---"),
                t.bars(9, 10, "---- X--. ---- ----"),
                t.bars(10, 13, "---- X--- ---- X--- | ---- X--. --.- X---"),
                t.bars(13, 14, "---- X--- ---- X---"),
                t.bars(16, 19, "---- X--- --.- X--."),
                t.bars(19, 20, "---- X--- ---- ----"),
            ],
        )
        // High and tight, as the timbales of the time, and down the drums from there.
        .on(
            SNARE_2,
            &[
                t.bars(1, 2, "---- ---- x-ox x---"),
                t.bars(5, 6, "---- ---- ---- F-xx"),
                t.bars(9, 10, "---- ---- --xx x-o-"),
                t.bars(15, 16, "---- ---- ---- x-xX"),
                t.bars(19, 20, "---- ---- x-ox --xx"),
            ],
        )
        .on(HIGH, &[t.bars(1, 2, "---- ---- ---- -x--"), t.bars(9, 10, "---- ---- ---- -x--"), t.bars(19, 20, "---- ---- ---- x---")])
        .on(LOW, &[t.bars(1, 2, "---- ---- ---- --x-")])
        .on(
            FLOOR,
            &[
                t.bars(1, 2, "---- ---- ---- ---x"),
                t.bars(9, 10, "---- ---- ---- ---X"),
                t.bars(19, 20, "---- ---- ---- ---X"),
            ],
        )
        .fills(&[
            (at(1, 3.0), bar(2)),
            (at(5, 4.0), bar(6)),
            (at(9, 3.5), bar(10)),
            (at(15, 4.0), bar(16)),
            (at(19, 3.0), bar(20)),
        ])
        // It opens before the one of every other bar, and the next stroke closes it.
        .on(
            CLOSED,
            &[
                t.bars(2, 10, "h-h- h-hh h-h- h-h- | h-h- h-hh h-h- h---"),
                t.bars(10, 14, "h-h. h-h- h-h. h-h- | h-h. h-h- h-h. h---"),
                t.bars(16, 20, "h-h. h-h- h-h. h-hh"),
            ],
        )
        .on(OPEN, &[t.bars(2, 14, "---- ---- ---- ---- | ---- ---- ---- --x-")])
        .hits(CRASH, &[(bar(2), 0.7), (bar(10), 0.55), (bar(16), 0.6), (bar(20), 0.85)])
        .through(
            Effect::new("Version Side", BPM)
                // The stick at the end of a line; the last of a fill; and the one that has two bars to itself.
                .throw(&[one(7, 4.0), one(9, 4.5), one(11, 2.0), one(12, 4.0), one(14, 1.0), (at(15, 4.7), bar(16) - 0.03), one(17, 4.0)])
                .turn("echo_feedback", &[(bar(7), 0.55), (bar(13), 0.55), (bar(14), 0.74), (at(15, 3.0), 0.74), (bar(16), 0.5)])
                .kick(&[at(15, 1.0)]),
        );

    Track {
        name: "roots-dub",
        about: "a song and its version: a round bass that leaves the one alone, a skank with springs behind it; then the desk \
                takes it apart: echoes without their guitar, a bar without bass, drums thrown away for two bars, a kick at the \
                springs",
        bpm: BPM,
        loud: -15.0,
        from: at(1, 3.0),
        to: bar(20),
        tail: 6.5,
        sections: vec![
            (at(1, 3.0), "fill"), (bar(2), "song"), (bar(4), "two guitars"), (bar(8), "last verse"), (bar(10), "version"),
            (bar(13), "no bass"), (bar(14), "no drums"), (bar(16), "steppers"), (bar(20), "end"),
        ],
        chords: vec![
            (0.0, ""), (bar(2), "Gm"), (bar(3), "Cm"), (bar(4), "Gm"), (bar(5), "Cm"), (bar(6), "Eb"), (bar(7), "F"),
            (bar(8), "Gm"), (bar(9), "Cm"), (bar(10), "Gm"),
        ],
        kit,
        parts: vec![bass, skank, under, station],
        // The desk and the machine it was all printed on: they round what the kick has on top of the bass.
        shared: Shared::Mix(Effect::new("Print to Tape", BPM).set("desk_input", -6.0)),
    }
}
