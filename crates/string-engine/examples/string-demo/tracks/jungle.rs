//! 170 bpm, A minor: a double bass under a chopped break. It leads all the way; the drums leave it
//! the bottom octave (their kick is tuned up and short) and the guitar only answers now and then.

use super::{Shared, Track};
use crate::band::Part;
use crate::desk::Effect;
use crate::drums::{Break, Drummer, Feel, Time, CLOSED, CRASH, KICK, OPEN, SNARE};
use string_engine::Kind;

const BPM: f64 = 170.0;

fn bar(n: usize) -> f64 {
    4.0 * n as f64
}

pub fn track() -> Track {
    // Four bars that sing. The line of the preset, then one by hand into the drop.
    let intro = Part::new("upright: Silk Roller", Kind::Upright, "Silk Roller", BPM).take("deep")
        .mix(-17.5, 0.0)
        .pattern(0.0, "Silk")
        .holds(0.0, "A1:7.9")
        .pattern(bar(2) - 0.05, "")
        .plays(bar(2), "E1*84=5.6 . . . . . B1*74=1.8 . slide:E2*82=3.6 . . . D2*78=3.6 . . .")
        .plays(bar(3), ". . slide:G2*84=3.6 . . . E2*78=1.8 . D2*78=1.8 . C2*76=1.8 . B1*78=1.8 . G#1*82=1.8 .");

    // The drop: long and low first, so that there is somewhere to go.
    let cellar = Part::new("upright: Basement Jungle", Kind::Upright, "Basement Jungle", BPM).take("deep")
        .mix(-16.5, 0.0)
        .pattern(0.0, "Cellar door")
        .holds(bar(4), "A1:15.9");

    let bass = Part::new("upright: Break Runner", Kind::Upright, "Break Runner", BPM).take("deep")
        .mix(-16.5, 0.0)
        .pattern(0.0, "Runner")
        .pattern(bar(10), "Answer")
        .pattern(bar(11), "Fill")
        .holds(bar(8), "D2:8 G1:4 A1:3.9")
        // Back from half-time with a line of its own: digs, hammered runs, a slide up to the octave.
        .pattern(bar(12), "")
        .plays(
            bar(20),
            "dig:A1*88=2.8 . . ghost:A1*60 . A1*70 C2*80 D2*82~ Eb2*70~ E2*86=1.9 . ghost:E2*55 G2*84=1.6 . E2*76 . |
             slide:A2*88=2.8 . . ghost:A2*55 . G2*80 . E2*84=1.8 . D2*78 . C2*80=1.6 . A1*82 ghost:A1*60 G#1*76 |
             dig:A1*90=1.8 . . A1*72 . ghost:A1*55 E2*82 . G2*80~ A2*84=1.9 . . ghost:A2*55 . E2*78 . |
             . . . . dig:D2*88=1.8 . C2*80 . A1*84=1.8 . . ghost:A1*60 G1*80=1.7 . G#1*78=1.5 .",
        )
        .pattern(bar(24), "Half step dread")
        .pattern(bar(26), "Runner")
        .pattern(bar(27), "Fill")
        .holds(bar(24), "A1:15.9")
        .pattern(bar(28) - 0.05, "")
        .plays(bar(28), "fall:A1*92=5");

    // Half the tempo, twice the weight.
    let crawl = Part::new("upright: Half-Time Crawl", Kind::Upright, "Half-Time Crawl", BPM).take("deep")
        .mix(-16.5, 0.0)
        .pattern(0.0, "Crawl")
        .pattern(bar(16), "Undertow")
        .pattern(bar(18), "Crawl")
        .holds(bar(12), "F1+A1+C2+E2:8 A1:8 F1+A1+C2+E2:8 E1:7.4");

    // One stab, and the tape does the rest.
    let stab = Part::new("wacka: Stakeout", Kind::Wacka, "Stakeout", BPM).take("bright")
        .mix(-25.0, 0.35)
        .pattern(0.0, "")
        .plays(bar(6), ". . . . . . A3*84=1 . . . . . . . . . | . . . . . . . . . . A3*78=1 . . . . .")
        .plays(bar(9), ". . . . . . D3*84=1 . . . . . . . . . | . . . . . . G3*80=1 . . . . . . . . .")
        .plays(bar(15), ". . . . . . . . . . . . A3*74=1 . . .")
        .plays(bar(21), ". . . . . . A3*86=1 . . . . . . . . .")
        .plays(bar(23), ". . A3*84=1 . . . . . . . . . . . . . | . . . . . . . . . . A3*80=1 . . . . .")
        .plays(bar(26), ". . . . . . A3*84=1 . . . . . . . . .")
        .through(Effect::new("Echo Chamber", BPM));

    let t = Time { steps: 4, swing: 0.12, accents: &[0.7, 0.19, 0.48, 0.26] };
    // Two bars, played a good deal slower than they are heard.
    let loop_ = Break::new(vec![
        (KICK, t.bars(0, 2, "X--x ---- --x- ---- | X--- --x- --xx ----")),
        (SNARE, t.bars(0, 2, "---- X--. -.-- X--. | ---- X-.- .--. X-.x")),
        (CLOSED, t.bars(0, 2, "h-h- h-h- h-h- h-h- | h-h- h-h- h-h- h---")),
        (OPEN, t.bars(0, 2, "---- ---- ---- ---- | ---- ---- ---- --x-")),
    ]);
    let chopped = loop_
        // First as it was played, then in pieces.
        .chop(4, "1 . . . . . . . | 9 . . . . . . .")
        .and_then(|b| b.chop(6, "1 2 3 1 2 3 7 8 | 9 . 11 . 6 3 3/3 16"))
        .and_then(|b| b.chop(8, "1 . . . . . 7 3/3 | 1 2 3 4 1 2 15 16 | 9 . 11 12 13 14 11 12 | 1 . 7 3/3 7 3 3/3/3 3/3"))
        .and_then(|b| b.chop(20, "1 . . . . 6 7 . | 9 . 11 . 14 . 15 16 | 1 2 3 1/1 2 3 7 8 | 9 . 11 12 3/3 14 15 -"))
        .and_then(|b| b.chop(24, "1 2 3 4 1 6 7 . | 9 . 11 6 3 . 15 16 | 1 2 3 1 2 3 1 3 | 7 3/3 7 3/3 7/7 3/3 3/3/3 3/3/3"))
        .and_then(|b| b.chop(28, "- . . . . . . ."));
    let kit = Drummer::new("Break Room", Feel::EAGER, -16.0)
        .chopped(chopped)
        .on(
            KICK,
            &[t.bars(12, 19, "X--- ---- ---- --x- | X--- --x- ---- ----"), t.bars(19, 20, "X--- ---- ---- ----")],
        )
        .hits(KICK, &[(bar(28), 1.0)])
        .on(
            SNARE,
            &[
                t.bars(2, 3, "---- ---- ---. ----"),
                t.bars(3, 4, "---- ---. ---. o.xX"),
                t.bars(12, 19, "---- ---- X--- -.-- | ---. ---- X--- ---."),
                // The roll that stops short: a beat of nothing before the break comes back.
                t.bars(19, 20, "---- .... ooxX ----"),
            ],
        )
        .hits(SNARE, &[(bar(28), 1.0)])
        .on(CLOSED, &[t.bars(0, 4, "h-hh h-h- h-hh h-h."), t.bars(12, 19, "h-hh h-h- h-hh h-h."), t.bars(19, 20, "h-h. h--- ---- ----")])
        .hits(CRASH, &[(bar(4), 0.8), (bar(12), 0.7), (bar(20), 0.85), (bar(28), 0.9)])
        // Now and then one snare is thrown at the plate: before the next four bars, in the hole after the roll, at the end.
        .throws(
            &[
                (bar(7) + 2.46, bar(7) + 2.75), (bar(11) + 3.46, bar(12) - 0.02), (bar(15) + 1.96, bar(15) + 2.3),
                (bar(19) + 2.7, bar(19) + 3.0), (bar(23) + 2.96, bar(23) + 3.4), (bar(28) - 0.04, bar(28) + 0.4),
            ],
            0.0,
        );

    Track {
        name: "jungle-upright",
        about: "a double bass under a chopped break: long singing notes, the break, eight bars of half-time, and back with digs, \
                hammered runs and slides",
        bpm: BPM,
        loud: -15.0,
        from: 0.0,
        to: bar(28),
        tail: 3.0,
        sections: vec![
            (0.0, "intro"), (bar(4), "drop"), (bar(8), "break"), (bar(12), "half-time"), (bar(20), "back, by hand"),
            (bar(24), "patterns"), (bar(28), "end"),
        ],
        chords: vec![
            (0.0, "Am9"), (bar(2), "Em7"), (bar(3), "E7"), (bar(4), "Am7"), (bar(8), "Dm7"), (bar(10), "Gm7"), (bar(11), "Am7"),
            (bar(12), "Fmaj7"), (bar(14), "Am7"), (bar(16), "Fmaj7"), (bar(18), "Em7"), (bar(20), "Am7"),
        ],
        kit,
        parts: vec![intro, cellar, bass, crawl, stab],
        shared: Shared::Send(Effect::new("Bright Plate", BPM).hand(1, &[(0.0, 0.9)])),
    }
}
