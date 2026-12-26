//! A bass, an amp, and the years between ska and dub.

use super::roots;
use crate::patch::{Grid, Patch};

pub fn all(take: usize) -> Vec<Patch> {
    let roots = |name: &str, category: &str, volumes: [f32; 2]| roots(take, name, category, volumes);
    vec![
        // The one to play first: strings that were never changed, a fifteen inch speaker, a warm room.
        roots("Old Flats", "Roots", [-1.5, -1.5])
            .all(&[("groove_feel", 9.0)])
            .all(&[("groove_vary", 0.05), ("groove_ghosts", 0.4)])
            .pick("play_wheel", "Vibrato")
            .only("round", |p| p.all(&[("hand_mute", 0.15), ("strings_bright", 0.35), ("strings_sustain", 0.55)]))
            .only("wood", |p| {
                p.all(&[("hand_hard", 0.6)])
                    .all(&[("hand_place", 0.4), ("hand_dig", 0.55), ("hand_mute", 0.2), ("strings_bright", 0.25)])
                    .all(&[("pickup_tone", 0.5)])
                    .unit("amp", &[("cab", 6.0), ("drive", 0.62), ("bass", 0.62), ("mid", 0.65), ("treble", 0.35)])
                    .unit("amp", &[("sag", 0.45)])
                    .all(&[("strings_sustain", 0.25), ("master_weight", 0.45)])
            })
            .plays(
                0,
                "Zinc fence",
                Grid::Sixteenth,
                "finger:root*88=3.4 . . . . . finger:low_seventh*78=0.9 . finger:root*86=1.7 .
                 finger:third*80=1.7 . finger:fourth*82=1.7 . finger:third*78=1.6 . |
                 finger:root*88=3.4 . . . . . . . . . finger:fifth*82=1.7 .
                 finger:fifth*76=0.9 finger:fourth*78=0.9 finger:low_seventh*80=1.6 .",
            )
            .plays(
                1,
                "Kerosene",
                Grid::Sixteenth,
                ". . finger:root*84=1.7 . finger:root*80=0.9 . finger:third*84=1.7 . finger:fifth*88=3.4 . . . . . . . |
                 . . finger:fifth*82=1.7 . finger:fourth*80=0.9 .
                 finger:third*82=1.7 . finger:root*88=3.4 . . . ghost*45 . . .",
            )
            .plays(
                2,
                "Bend in the road",
                Grid::Sixteenth,
                "finger:fifth*86=1.7 . finger:fourth*78=0.9 finger:fifth*80=0.9 finger:seventh*84=1.7 .
                 finger:fifth*78=1.7 . hammer:fourth*82=1.7 . finger:third*78=1.7 . finger:root*88=2.6 . . .",
            )
            .plays(
                3,
                "Long shadow",
                Grid::Sixteenth,
                "finger:root*88=7 . . . . . . . . . . . . . . . |
                 . . . . . . . . finger:low_fifth*82=3.4 . . . finger:low_seventh*82=3.4 . . .",
            ),
        // A strip of foam at the bridge and the thumb over it: a thud with a note inside.
        roots("Foam and Thumb", "Roots", [-1.2, -1.2])
            .pick("play_style", "Mute")
            .pick("play_press", "Mute")
            .all(&[("groove_feel", 12.0), ("groove_vary", 0.04), ("groove_swing", 0.15)])
            .only("round", |p| {
                p.all(&[("hand_place", 0.75), ("hand_hard", 0.4), ("hand_mute", 0.04), ("hand_dig", 0.9)])
                    .all(&[("strings_bright", 0.55), ("strings_sustain", 0.2), ("desk_mid_hz", 200.0)])
            })
            .only("wood", |p| {
                p.pick("pickup_select", "Split")
                    .all(&[("hand_mute", 0.3), ("hand_dig", 1.0), ("hand_hard", 0.5)])
                    .all(&[("hand_place", 0.42), ("strings_bright", 0.2), ("strings_sustain", 0.1)])
                    .all(&[("pickup_tone", 0.65), ("comp_amount", 0.45), ("comp_speed", 0.1)])
                    .unit("amp", &[("model", 3.0), ("cab", 5.0), ("drive", 0.72), ("bass", 0.7), ("mid", 0.6)])
                    .unit("amp", &[("direct", 0.25)])
                    .all(&[("master_weight", 0.55)])
            })
            .plays(
                0,
                "Yam hill",
                Grid::Sixteenth,
                ". . . . mute:low_seventh*84=1.6 . mute:root*84=1.6 .
                 mute:root*92=2.6 . . . mute:third*82=0.9 . mute:root*80=0.9 . |
                 . . . . mute:fifth*84=1.6 . mute:fourth*84=1.6 .
                 mute:third*90=1.6 . mute:root*86=1.6 . . . mute:low_fifth*80=0.9 .",
            )
            .plays(
                1,
                "Goat track",
                Grid::Sixteenth,
                "mute:root*88=0.9 . . mute:root*78=0.9 . . mute:third*84=0.9 .
                 mute:root*92=2.6 . . . mute:low_seventh*82=0.9 . mute:low_fifth*80=0.9 .",
            )
            .plays(
                2,
                "Stone steps",
                Grid::Sixteenth,
                "mute:octave*88=0.8 mute:octave*74=0.8 . mute:fifth*84=0.8 mute:fifth*74=0.8 .
                 mute:fourth*82=0.8 mute:third*80=0.8 mute:root*92=2.6 . . . . . . .",
            )
            .plays(3, "Just the drop", Grid::Sixteenth, ". . . . . . . . mute:root*92=2.6 . . . . . mute:root*78=0.9 ."),
        // A felt pick on a hollow bass: a knock, a hum, and gone.
        roots("Felt and Hollow", "Roots", [2.5, 2.5])
            .pick("play_style", "Pick")
            .pick("bass_chord", "Major")
            .all(&[("master_width", 0.5), ("groove_swing", 0.14), ("groove_vary", 0.1)])
            .only("round", |p| {
                p.pick("pickup_select", "Hollow body")
                    .all(&[("hand_place", 0.7), ("hand_hard", 0.4), ("strings_sustain", 0.1), ("pickup_tone", 0.7)])
                    .all(&[("desk_mid_hz", 350.0)])
            })
            .only("wood", |p| {
                p.pick("pickup_select", "Hollow body")
                    .all(&[("hand_place", 0.72), ("hand_hard", 0.7), ("hand_dig", 0.8)])
                    .all(&[("hand_mute", 0.1), ("strings_bright", 0.35), ("strings_sustain", 0.0)])
                    .all(&[("pickup_tone", 0.9), ("pickup_height", 0.2), ("comp_on", 0.0)])
                    .unit("amp", &[("model", 0.0), ("cab", 3.0), ("drive", 0.4), ("bass", 0.6)])
                    .unit("amp", &[("mid", 0.7), ("treble", 0.5), ("direct", 0.35), ("mic", 0.2)])
                    .all(&[("master_weight", 0.0)])
                    .all(&[("master_clip", 0.5)])
            })
            .plays(
                0,
                "Penny ferry",
                Grid::Sixteenth,
                "pick:root*88=1.5 . pick:third*80=0.8 . pick:fifth*86=1.5 . . pick:fifth*76=0.8
                 pick:sixth*84=1.5 . pick:fifth*80=0.8 . pick:third*82=1.5 . . . |
                 pick:fourth*86=1.5 . pick:sixth*80=0.8 . pick:octave*86=1.5 . .
                 pick:sixth*76=0.8 pick:fifth*84=1.5 . pick:third*78=0.8 . pick:second*80=1.5 . . .",
            )
            .plays(
                1,
                "Walk by",
                Grid::Sixteenth,
                "pick:root*86=1.6 . . . pick:third*82=1.6 . . . pick:fifth*84=1.6 . . . pick:sixth*82=1.6 . pick:fifth*76=0.8 .",
            )
            .plays(
                2,
                "Curtsy",
                Grid::Sixteenth,
                "pick:octave*88=0.8 . pick:octave*78=0.8 pick:sixth*82=0.8 . pick:fifth*82=0.8 .
                 pick:third*80=0.8 pick:root*88=1.5 . . . pick:low_fifth*84=1.5 . . .",
            )
            .plays(
                3,
                "Porch",
                Grid::Sixteenth,
                "pick:root*86=2.6 . . . . . . . pick:low_fifth*82=2.6 . . . . . pick:sixth-12*76=0.9 .",
            ),
        // Softer, higher, in love: slides everywhere, a little shake, a little room.
        roots("Velvet Rope", "Roots", [-0.1, -0.1])
            .pick("bass_chord", "maj7")
            .all(&[("play_neck", 5.0), ("play_slide", 150.0), ("play_vibrato", 0.14)])
            .all(&[("play_vib_rate", 4.6), ("play_legato", 2.0)])
            .all(&[("hand_release", 180.0)])
            .unit("phaser", &[("rate", 0.14), ("depth", 0.35), ("feedback", 0.0), ("mix", 0.22)])
            .all(&[("master_width", 0.6), ("groove_feel", 10.0), ("groove_vary", 0.06)])
            .only("round", |p| {
                p.pick("pickup_select", "Neck + Bridge")
                    .all(&[("hand_place", 0.5), ("hand_hard", 0.35), ("strings_sustain", 0.9), ("pickup_tone", 0.7)])
                    .all(&[("desk_mid_hz", 320.0), ("desk_mid", 5.0)])
            })
            .only("wood", |p| {
                p.pick("strings_kind", "Nickel")
                    .pick("pickup_select", "Neck + Bridge")
                    .all(&[("hand_place", 0.3)])
                    .all(&[("hand_hard", 0.55), ("hand_dig", 0.45)])
                    .all(&[("strings_sustain", 0.6), ("pickup_tone", 0.6), ("comp_amount", 0.55)])
                    .unit("amp", &[("model", 3.0), ("cab", 3.0), ("drive", 0.5), ("bass", 0.6)])
                    .unit("amp", &[("mid", 0.6), ("treble", 0.65), ("direct", 0.3)])
                    .all(&[("master_weight", 0.3)])
            })
            .plays(
                0,
                "Slow wine",
                Grid::Sixteenth,
                "finger:root*84=2.6 . . . finger:fifth*76=0.9 .
                 slide:octave*84=3.4 . . . . . finger:seventh*76=0.9 . finger:fifth*76=1.6 . |
                 slide:fourth*84=3.4 . . . . . finger:third*78=1.6 . finger:second*80=2.6 . . .
                 finger:low_fifth*78=1.7 . finger:low_seventh*72=1.6 .",
            )
            .plays(
                1,
                "Telephone",
                Grid::Sixteenth,
                "slide:third*84=2.6 . . . finger:fifth*78=1.6 . finger:sixth*78=0.9
                 finger:fifth*74=0.9 finger:third*80=2.6 . . . . . . . |
                 slide:sixth*84=2.6 . . . finger:fifth*78=1.6 . finger:third*76=0.9
                 finger:second*74=0.9 finger:root*82=4.5 . . . . . . .",
            )
            .plays(
                2,
                "Blush",
                Grid::Sixteenth,
                "slide:tenth*84=1.7 . finger:octave*78=1.7 . finger:seventh*80=0.9 finger:octave*76=0.9
                 finger:fifth*78=1.7 . hammer:sixth*80=1.7 . finger:fifth*76=1.7 . slide:third*82=3 . . .",
            )
            .plays(
                3,
                "Hold me",
                Grid::Sixteenth,
                "slide:root*84=7.5 . . . . . . . finger:fifth*76=3.5 . . . slide:sixth*78=3.5 . . .",
            ),
        // Every note cut off with the side of the hand, all middle, for a rolling snare.
        roots("Rockers Cut", "Roots", [-7.4, -7.4])
            .pick("play_style", "Stop")
            .pick("play_wheel", "Mute")
            .all(&[("hand_length", 60.0), ("hand_release", 15.0)])
            .all(&[("play_noise", 0.8), ("play_neck", 5.0)])
            .all(&[("groove_feel", -3.0), ("groove_vary", 0.08), ("groove_ghosts", 0.7)])
            .only("round", |p| {
                p.all(&[("hand_place", 0.55), ("hand_hard", 0.5), ("hand_dig", 1.0), ("pickup_tone", 0.8)])
                    .all(&[("comp_speed", 0.6), ("desk_mid_hz", 500.0), ("desk_mid", 5.0)])
            })
            .only("wood", |p| {
                p.pick("strings_kind", "Nickel")
                    .pick("pickup_select", "Split")
                    .all(&[("hand_place", 0.7)])
                    .all(&[("hand_hard", 0.75), ("hand_dig", 1.0), ("strings_bright", 0.4)])
                    .all(&[("pickup_tone", 1.0), ("pickup_height", 0.7), ("comp_amount", 0.5), ("comp_speed", 0.0)])
                    .all(&[("master_clip", 1.0)])
                    .unit("amp", &[("model", 2.0), ("cab", 6.0), ("drive", 0.45), ("bass", 0.75)])
                    .unit("amp", &[("mid", 0.7), ("treble", 0.55), ("direct", 0.3)])
                    .all(&[("master_weight", 0.2)])
            })
            .plays(
                0,
                "Barbed",
                Grid::Sixteenth,
                "stop:root*90 . stop:root*78 . stop:third*86 . . stop:root*82 . .
                 stop:fifth*88 . stop:fourth*82 . stop:third*82 . |
                 . . stop:root*88 . stop:root*78 . stop:low_seventh*86 . .
                 stop:low_seventh*78 stop:root*88 . . ghost*60 . ghost*50",
            )
            .plays(
                1,
                "Knees up",
                Grid::Sixteenth,
                "stop:root*90 . stop:octave*84 . . . stop:root*86 .
                 stop:octave*82 . . . stop:seventh*84 stop:octave*80 stop:fifth*84 .",
            )
            .plays(
                2,
                "Scatter",
                Grid::Sixteenth,
                "stop:octave*88 stop:seventh*80 stop:fifth*84 . stop:seventh*86 stop:fifth*80
                 stop:fourth*84 . stop:fifth*86 stop:fourth*80 stop:third*84 . stop:root*90 . . .",
            )
            .plays(3, "Two stabs", Grid::Sixteenth, "stop:root*90 . . . . . . . . . stop:root*82 . stop:low_seventh*86 . . ."),
        // Up the neck where the horns should be: long notes that sing, a melody to hum on the way home.
        roots("High Neck Song", "Roots", [0.6, 0.6])
            .pick("play_wheel", "Vibrato")
            .all(&[("play_neck", 12.0), ("play_vibrato", 0.18), ("play_vib_rate", 5.0)])
            .all(&[("play_slide", 110.0)])
            .all(&[("hand_release", 260.0)])
            .all(&[("groove_feel", 8.0), ("groove_vary", 0.05)])
            .only("round", |p| {
                p.all(&[("hand_place", 0.8), ("hand_hard", 0.35), ("strings_sustain", 1.0), ("pickup_tone", 0.6)])
                    .all(&[("comp_amount", 0.7)])
            })
            .only("wood", |p| {
                p.pick("pickup_select", "Neck")
                    .all(&[("hand_place", 0.6), ("hand_hard", 0.5)])
                    .all(&[("hand_dig", 0.7), ("hand_mute", 0.0)])
                    .all(&[("strings_sustain", 1.0), ("strings_bright", 0.35), ("pickup_tone", 0.75)])
                    .unit("comp", &[("amount", 0.75), ("speed", 0.4)])
                    .unit("amp", &[("model", 1.0), ("cab", 5.0), ("drive", 0.5), ("bass", 0.7)])
                    .unit("amp", &[("mid", 0.6), ("treble", 0.4), ("direct", 0.35)])
                    .all(&[("master_weight", 0.0)])
            })
            .plays(
                0,
                "Hum it home",
                Grid::Sixteenth,
                "slide:octave*86=2.7 . . finger:seventh*76=0.9 finger:octave*80=1.8 . slide:tenth*86=3.6 . . .
                 finger:octave*78=1.8 . finger:seventh*80=1.8 . finger:fifth*78=1.8 . |
                 slide:fourth+12*84=2.7 . . finger:tenth*78=0.9 finger:octave*82=1.8 .
                 finger:seventh*78=1.8 . finger:fifth*84=5.5 . . . . . . .",
            )
            .plays(
                1,
                "Reply",
                Grid::Sixteenth,
                ". . finger:fifth*80=0.9 finger:seventh*80=0.9 finger:octave*86=3.6 . . .
                 hammer:second+12*82=1.8 . finger:octave*78=1.8 . finger:fifth*80=3.4 . . .",
            )
            .plays(
                2,
                "Up and over",
                Grid::Sixteenth,
                "finger:fifth*82=0.9 finger:seventh*78=0.9 finger:octave*84=0.9 finger:second+12*80=0.9
                 slide:tenth*88=3.6 . . . hammer:fourth+12*84=1.8 . finger:tenth*78=1.8 . finger:octave*84=3.4 . . .",
            )
            .plays(
                3,
                "One long note",
                Grid::Sixteenth,
                "slide:octave*86=11 . . . . . . . . . . . finger:seventh*76=1.8 . finger:fifth*76=1.8 .",
            ),
    ]
}
