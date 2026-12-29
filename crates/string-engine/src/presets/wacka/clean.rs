//! Clean rhythm guitars: no pedal, no tape, no hum, and an amp that is hardly driven or none at all.

use crate::kind::Kind;
use crate::patch::{Grid, Patch};

fn clean(take: usize, name: &str) -> Patch {
    Patch::recorded(Kind::Wacka, take, name, "Clean Rhythm")
        .all(&[("wah_on", 0.0), ("tape_on", 0.0), ("pickup_hum", 0.0), ("play_noise", 0.2), ("master_clip", 0.5), ("strings_drift", 0.03)])
        .all(&[("play_human", 0.35), ("play_velocity", 0.5), ("groove_ghosts", 0.45), ("groove_vary", 0.08), ("groove_feel", 0.0), ("strings_action", 0.12)])
        .pick("play_wheel", "Mute")
        .pick("play_press", "Vibrato")
        .pick("strings_kind", "Nickel")
        // The other guitar is on a longer cable.
        .with("pickup_cable", 0.75)
        .only("worn", |p| p.with("pickup_cable", 0.5))
}
/// A black panel amp far from its limit, two open speakers, the microphone half way to the edge.
fn amp(p: Patch) -> Patch {
    p.pick("amp_model", "Black panel")
        .pick("amp_cab", "2x12 open")
        .all(&[("amp_drive", 0.12), ("amp_bass", 0.4), ("amp_mid", 0.55), ("amp_treble", 0.68), ("amp_mic", 0.4), ("amp_age", 0.0)])
        .all(&[("amp_sag", 0.15), ("amp_direct", 0.0)])
}
/// Straight into the desk.
fn direct(p: Patch) -> Patch {
    p.all(&[("amp_on", 0.0), ("amp_cab", 0.0), ("amp_direct", 0.0)])
        .unit("desk", &[("voice", 0.0), ("drive", 0.0), ("low", -2.5), ("mid_hz", 2600.0), ("mid", 5.0), ("high", 2.5)])
}

pub fn all(take: usize) -> Vec<Patch> {
    let clean = |name: &str| clean(take, name);
    vec![
        // Two coils over the end of the neck and the middle, sixteenths, short.
        amp(clean("Sixteenth Clean"))
            .pick("pickup_select", "Neck + Middle")
            .pick("chord_strings", "Top 4")
            .all(&[("strings_bright", 0.85), ("pickup_tone", 1.0), ("hand_place", 0.42), ("hand_hard", 0.6), ("hand_dig", 0.35)])
            .all(&[("amp_bass", 0.3), ("amp_treble", 0.76), ("master_clip", 0.7), ("hand_length", 75.0), ("chord_strum", 7.0), ("chord_accent", 0.35)])
            .unit("comp", &[("amount", 0.15), ("speed", 0.7)])
            .loud([-14.8, -14.7])
            .plays(
                0,
                "Tight",
                Grid::Sixteenth,
                "stab>*90 scratch<*50 scratch>*56 stab<*78 | scratch>*54 scratch<*48 stab>*86 scratch<*50 |
                 scratch>*56 stab<*80 scratch>*52 scratch<*48 | stab>*86 scratch<*50 scratch>*54 stab<*76",
            )
            .plays(
                1,
                "Two and four",
                Grid::Sixteenth,
                ". scratch<*46 scratch>*52 scratch<*48 | stab>*92 scratch<*48 scratch>*52 scratch<*46 |
                 . scratch<*46 scratch>*52 stab<*78 | stab>*90 . scratch>*50 scratch<*46",
            )
            .plays(2, "Up only", Grid::Sixteenth, "scratch>*52 stab<*82 scratch>*52 stab<*78 | . stab<*82 scratch>*50 . | scratch>*52 stab<*82 scratch>*52 stab<*80 | stab>*88 . . stab<*78"),
        // One string under the palm, right through the bar.
        amp(clean("Single Note Funk"))
            .pick("pickup_select", "Middle + Bridge")
            .pick("chord_keys", "Single notes")
            .pick("play_style", "Line")
            .all(&[("strings_bright", 0.9), ("pickup_tone", 1.0), ("hand_place", 0.4), ("hand_hard", 0.45), ("hand_mute", 0.22)])
            .all(&[("hand_dig", 0.35), ("hand_release", 60.0), ("amp_treble", 0.75), ("master_clip", 1.0)])
            .unit("comp", &[("amount", 0.15), ("speed", 0.65)])
            .loud([-14.2, -14.1])
            .plays(
                0,
                "Popcorn",
                Grid::Sixteenth,
                "line:root*88=0.6 . line:octave*78=0.6 scratch<*46 | line:seventh*80=0.6 . line:octave*82=0.6 . |
                 line:root*86=0.6 scratch<*46 line:fifth*78=0.6 . | line:seventh*82=0.6 line:octave*80=0.6 . scratch<*46",
            )
            .plays(1, "Bubble", Grid::Sixteenth, "line:root*88=0.6 line:root*74=0.6 . line:octave*82=0.6 | . line:seventh*80=0.6 . line:fifth*78=0.6")
            .plays(2, "Answer", Grid::Sixteenth, ". . . . | line:octave*88=0.6 . line:seventh*80=0.6 line:octave*82=0.6 | . . line:fifth*80=0.6 . | line:seventh*84=0.8 . . ."),
        // Four strings, a squeeze and nothing else.
        direct(clean("Evening Chops"))
            .pick("pickup_select", "Middle + Bridge")
            .pick("chord_strings", "Top 4")
            .pick("chord_quality", "maj7")
            .all(&[("strings_bright", 0.85), ("pickup_tone", 0.95), ("hand_place", 0.38), ("hand_hard", 0.6), ("hand_dig", 0.35)])
            .all(&[("hand_length", 110.0), ("chord_strum", 11.0), ("chord_accent", 0.3)])
            .unit("comp", &[("amount", 0.15), ("speed", 0.6)])
            .loud([-14.9, -14.9])
            .plays(
                0,
                "Off the beat",
                Grid::Sixteenth,
                ". . stab>*86 . | scratch>*50 stab<*80 . scratch<*46 | . . stab>*84 stab<*76 | . scratch<*46 stab>*82 .",
            )
            .plays(1, "Backbeat", Grid::Sixteenth, ". . . . | stab>*90 . . stab<*78 | . . stab>*80 . | stab>*88 . scratch>*48 .")
            .plays(2, "Long and short", Grid::Eighth, "strum>*84=1.8 . stab<*78 . | . stab<*80 stab>*84 ."),
        // Every string picked by itself, and left to ring into the next.
        direct(clean("Evening Arpeggio"))
            .pick("pickup_select", "Neck + Middle")
            .pick("chord_strings", "Top 4")
            .pick("chord_quality", "maj7")
            .pick("play_style", "Strum")
            .all(&[("strings_bright", 0.85), ("pickup_tone", 0.95), ("hand_place", 0.6), ("hand_hard", 0.55), ("hand_dig", 0.35)])
            .all(&[("strings_sustain", 0.8), ("hand_release", 900.0), ("chord_strum", 60.0), ("chord_accent", 0.15)])
            .unit("desk", &[("low", -9.0), ("mid_hz", 1900.0), ("mid", 10.0)])
            .unit("comp", &[("amount", 0.15), ("speed", 0.35)])
            .loud([-18.0, -18.0])
            .plays(0, "One by one", Grid::Eighth, "line:root*84=3 line:fifth*76=3 line:octave*80=3 line:third*76=3 | line:seventh*82=3 line:third*74=3 line:octave*78=3 line:fifth*74=3")
            .plays(1, "Slow roll", Grid::Eighth, "strum>*82=7.5 . . . | . . . .")
            .plays(2, "Down again", Grid::Eighth, "line:octave*84=3 line:seventh*78=3 line:fifth*78=3 line:third*76=3 | line:root*82=4 . line:fifth*76=3 .")
    ]
}
